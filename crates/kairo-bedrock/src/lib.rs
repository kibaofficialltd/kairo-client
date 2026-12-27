//! Minecraft: Bedrock Edition wire protocol helpers and packet framing.
//!
//! Pure Bedrock Edition — no Java Edition packets or legacy formats.

use std::io::{Read, Write};

use bytes::{Buf, BufMut, BytesMut};
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use flate2::Compression;
use thiserror::Error;

/// Bedrock Edition game-packet wrapper byte (0xfe) placed inside RakNet reliable frames.
pub const GAME_PACKET_ID: u8 = 0xfe;

/// Default target Bedrock protocol version (1.21.x series; updatable per release).
pub const BEDROCK_PROTOCOL_VERSION: i32 = 766;

pub mod packet_id {
    pub const LOGIN: u32 = 0x01;
    pub const PLAY_STATUS: u32 = 0x02;
    pub const START_GAME: u32 = 0x0b;
    pub const TEXT: u32 = 0x09;
    pub const MOVE_PLAYER: u32 = 0x13;
    pub const UPDATE_BLOCK: u32 = 0x15;
    pub const LEVEL_CHUNK: u32 = 0x3a;
    pub const NETWORK_SETTINGS: u32 = 0x8f;
    pub const REQUEST_NETWORK_SETTINGS: u32 = 0xc1;
}

#[derive(Debug, Error)]
pub enum BedrockError {
    #[error("Buffer underflow while reading Bedrock packet")]
    Underflow,
    #[error("VarInt exceeds 5 bytes")]
    VarIntTooLong,
    #[error("Compression error: {0}")]
    Compression(#[from] std::io::Error),
    #[error("Unexpected game packet wrapper byte: 0x{0:02x}")]
    BadWrapper(u8),
}

/// Writes an unsigned LEB128 VarUInt32 (standard Bedrock framing).
pub fn write_var_u32(buf: &mut BytesMut, mut value: u32) {
    loop {
        let mut byte = (value & 0x7f) as u8;
        value >>= 7;
        if value != 0 {
            byte |= 0x80;
        }
        buf.put_u8(byte);
        if value == 0 {
            break;
        }
    }
}

/// Reads an unsigned LEB128 VarUInt32.
pub fn read_var_u32(cur: &mut &[u8]) -> Result<u32, BedrockError> {
    let mut num = 0u32;
    for shift in (0..35).step_by(7) {
        if !cur.has_remaining() {
            return Err(BedrockError::Underflow);
        }
        let b = cur.get_u8();
        num |= ((b & 0x7f) as u32) << shift;
        if b & 0x80 == 0 {
            return Ok(num);
        }
    }
    Err(BedrockError::VarIntTooLong)
}

/// ZigZag-encodes a signed `i32` into a `u32` (used by Bedrock block coords, etc.).
#[inline]
pub fn zigzag_encode_i32(v: i32) -> u32 {
    ((v << 1) ^ (v >> 31)) as u32
}

#[inline]
pub fn zigzag_decode_i32(v: u32) -> i32 {
    ((v >> 1) as i32) ^ -((v & 1) as i32)
}

/// Builds a `RequestNetworkSettings` (0xc1) packet (first packet sent after RakNet connects).
pub fn encode_request_network_settings(protocol_version: i32) -> Vec<u8> {
    let mut inner = BytesMut::with_capacity(8);
    write_var_u32(&mut inner, packet_id::REQUEST_NETWORK_SETTINGS);
    inner.put_i32(protocol_version);

    let mut batch = BytesMut::with_capacity(inner.len() + 4);
    batch.put_u8(GAME_PACKET_ID);
    write_var_u32(&mut batch, inner.len() as u32);
    batch.put_slice(&inner);
    batch.to_vec()
}

/// Wraps one or more raw Bedrock packets into a zlib-deflated batch (`0xfe` + algorithm + payload).
pub fn compress_batch(packets: &[&[u8]], level: Compression) -> Result<Vec<u8>, BedrockError> {
    let mut raw = BytesMut::new();
    for pkt in packets {
        write_var_u32(&mut raw, pkt.len() as u32);
        raw.put_slice(pkt);
    }
    let mut encoder = DeflateEncoder::new(Vec::new(), level);
    encoder.write_all(&raw)?;
    let compressed = encoder.finish()?;

    let mut out = Vec::with_capacity(compressed.len() + 2);
    out.push(GAME_PACKET_ID);
    out.push(0x00); // 0x00 = zlib deflate compression in Bedrock 1.20.60+
    out.extend_from_slice(&compressed);
    Ok(out)
}

/// Decompresses a zlib-deflated Bedrock batch and splits it into individual packet slices.
pub fn decompress_batch(frame: &[u8]) -> Result<Vec<Vec<u8>>, BedrockError> {
    if frame.is_empty() {
        return Err(BedrockError::Underflow);
    }
    if frame[0] != GAME_PACKET_ID {
        return Err(BedrockError::BadWrapper(frame[0]));
    }
    if frame.len() < 2 {
        return Err(BedrockError::Underflow);
    }
    let mut decoder = DeflateDecoder::new(&frame[2..]);
    let mut raw = Vec::new();
    decoder.read_to_end(&mut raw)?;

    let mut cur = raw.as_slice();
    let mut out = Vec::new();
    while cur.has_remaining() {
        let len = read_var_u32(&mut cur)? as usize;
        if cur.remaining() < len {
            return Err(BedrockError::Underflow);
        }
        out.push(cur[..len].to_vec());
        cur.advance(len);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn varint_and_zigzag_roundtrip() {
        for v in [0u32, 1, 127, 128, 300, 16_384, u32::MAX] {
            let mut b = BytesMut::new();
            write_var_u32(&mut b, v);
            let mut slice = b.as_ref();
            assert_eq!(read_var_u32(&mut slice).unwrap(), v);
        }
        for v in [0i32, -1, 1, -128, 128, -99999, 99999] {
            assert_eq!(zigzag_decode_i32(zigzag_encode_i32(v)), v);
        }
    }

    #[test]
    fn batch_zlib_roundtrip() {
        let p1 = b"\x02\x00\x00\x00\x00";
        let p2 = b"\x09hello";
        let compressed = compress_batch(&[p1.as_slice(), p2.as_slice()], Compression::fast()).unwrap();
        let packets = decompress_batch(&compressed).unwrap();
        assert_eq!(packets.len(), 2);
        assert_eq!(packets[0].as_slice(), p1.as_slice());
        assert_eq!(packets[1].as_slice(), p2.as_slice());
    }
}
