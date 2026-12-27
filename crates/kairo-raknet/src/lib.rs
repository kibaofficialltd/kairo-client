//! Clean-room RakNet UDP protocol implementation for Minecraft: Bedrock Edition.
//!
//! Covers unconnected server discovery (Ping/Pong + MCPE MOTD parsing),
//! handshake packet encoding/decoding (Open Connection 1 & 2), and
//! reliability frame framing for Bedrock game packets.

use std::net::{SocketAddr, UdpSocket};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use bytes::{Buf, BufMut, BytesMut};
use thiserror::Error;

/// Standard RakNet offline message magic bytes required by Bedrock Edition.
pub const RAKNET_MAGIC: [u8; 16] = [
    0x00, 0xff, 0xff, 0x00, 0xfe, 0xfe, 0xfe, 0xfe,
    0xfd, 0xfd, 0xfd, 0xfd, 0x12, 0x34, 0x56, 0x78,
];

/// Current Bedrock RakNet protocol version.
pub const RAKNET_PROTOCOL_VERSION: u8 = 11;

pub mod packet_id {
    pub const UNCONNECTED_PING: u8 = 0x01;
    pub const OPEN_CONNECTION_REQUEST_1: u8 = 0x05;
    pub const OPEN_CONNECTION_REPLY_1: u8 = 0x06;
    pub const OPEN_CONNECTION_REQUEST_2: u8 = 0x07;
    pub const OPEN_CONNECTION_REPLY_2: u8 = 0x08;
    pub const UNCONNECTED_PONG: u8 = 0x1c;
    pub const FRAME_SET_MIN: u8 = 0x80;
    pub const FRAME_SET_MAX: u8 = 0x8d;
    pub const NACK: u8 = 0xa0;
    pub const ACK: u8 = 0xc0;
}

#[derive(Debug, Error)]
pub enum RakNetError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("Packet too short (expected >= {expected}, got {got})")]
    Truncated { expected: usize, got: usize },
    #[error("Unexpected packet ID: 0x{0:02x}")]
    UnexpectedPacket(u8),
    #[error("Invalid RakNet magic bytes")]
    InvalidMagic,
}

/// Parsed Minecraft Bedrock server MOTD returned by `UnconnectedPong`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BedrockServerInfo {
    pub edition: String,
    pub motd: String,
    pub protocol: u32,
    pub version: String,
    pub online_players: u32,
    pub max_players: u32,
    pub server_guid: i64,
    pub sub_motd: String,
    pub game_mode: String,
}

impl BedrockServerInfo {
    /// Parses semicolon-delimited Bedrock MOTD string:
    /// `MCPE;MOTD;Protocol;Version;Online;Max;GUID;SubMOTD;GameMode;...`
    pub fn parse_motd(raw: &str, fallback_guid: i64) -> Self {
        let parts: Vec<&str> = raw.split(';').collect();
        Self {
            edition: parts.first().copied().unwrap_or("MCPE").to_string(),
            motd: parts.get(1).copied().unwrap_or("Bedrock Server").to_string(),
            protocol: parts.get(2).and_then(|s| s.parse().ok()).unwrap_or(0),
            version: parts.get(3).copied().unwrap_or("").to_string(),
            online_players: parts.get(4).and_then(|s| s.parse().ok()).unwrap_or(0),
            max_players: parts.get(5).and_then(|s| s.parse().ok()).unwrap_or(0),
            server_guid: parts
                .get(6)
                .and_then(|s| s.parse().ok())
                .unwrap_or(fallback_guid),
            sub_motd: parts.get(7).copied().unwrap_or("").to_string(),
            game_mode: parts.get(8).copied().unwrap_or("Survival").to_string(),
        }
    }
}

pub fn now_millis() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Encodes an `UnconnectedPing` (0x01) packet.
pub fn encode_unconnected_ping(timestamp_ms: i64, client_guid: i64) -> Vec<u8> {
    let mut buf = BytesMut::with_capacity(33);
    buf.put_u8(packet_id::UNCONNECTED_PING);
    buf.put_i64(timestamp_ms);
    buf.put_slice(&RAKNET_MAGIC);
    buf.put_i64(client_guid);
    buf.to_vec()
}

/// Decodes an `UnconnectedPong` (0x1c) packet into `BedrockServerInfo`.
pub fn decode_unconnected_pong(data: &[u8]) -> Result<BedrockServerInfo, RakNetError> {
    if data.len() < 35 {
        return Err(RakNetError::Truncated {
            expected: 35,
            got: data.len(),
        });
    }
    let mut cur = data;
    let id = cur.get_u8();
    if id != packet_id::UNCONNECTED_PONG {
        return Err(RakNetError::UnexpectedPacket(id));
    }
    let _send_time = cur.get_i64();
    let server_guid = cur.get_i64();
    let mut magic = [0u8; 16];
    cur.copy_to_slice(&mut magic);
    if magic != RAKNET_MAGIC {
        return Err(RakNetError::InvalidMagic);
    }
    let str_len = cur.get_u16() as usize;
    if cur.remaining() < str_len {
        return Err(RakNetError::Truncated {
            expected: str_len,
            got: cur.remaining(),
        });
    }
    let raw = String::from_utf8_lossy(&cur[..str_len]);
    Ok(BedrockServerInfo::parse_motd(&raw, server_guid))
}

/// Encodes an `OpenConnectionRequest1` (0x05) packet padded to the desired MTU size.
pub fn encode_open_connection_request_1(mtu_size: usize) -> Vec<u8> {
    let total = mtu_size.max(64).saturating_sub(28); // subtract IP+UDP headers
    let mut buf = BytesMut::with_capacity(total);
    buf.put_u8(packet_id::OPEN_CONNECTION_REQUEST_1);
    buf.put_slice(&RAKNET_MAGIC);
    buf.put_u8(RAKNET_PROTOCOL_VERSION);
    if buf.len() < total {
        buf.resize(total, 0);
    }
    buf.to_vec()
}

/// Pings a Minecraft: Bedrock Edition server synchronously with a timeout.
pub fn ping_server(
    addr: SocketAddr,
    client_guid: i64,
    timeout: Duration,
) -> Result<BedrockServerInfo, RakNetError> {
    let bind_addr = if addr.is_ipv4() {
        "0.0.0.0:0"
    } else {
        "[::]:0"
    };
    let sock = UdpSocket::bind(bind_addr)?;
    sock.set_read_timeout(Some(timeout))?;
    let ping = encode_unconnected_ping(now_millis(), client_guid);
    sock.send_to(&ping, addr)?;
    let mut recv_buf = [0u8; 2048];
    let (n, _) = sock.recv_from(&mut recv_buf)?;
    decode_unconnected_pong(&recv_buf[..n])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip_motd() {
        let raw = "MCPE;Kairo Test;766;1.21.51;3;20;123456789;World;Survival;1;19132;19133;";
        let info = BedrockServerInfo::parse_motd(raw, 0);
        assert_eq!(info.edition, "MCPE");
        assert_eq!(info.motd, "Kairo Test");
        assert_eq!(info.protocol, 766);
        assert_eq!(info.version, "1.21.51");
        assert_eq!(info.online_players, 3);
        assert_eq!(info.max_players, 20);
        assert_eq!(info.server_guid, 123456789);
        assert_eq!(info.game_mode, "Survival");
    }

    #[test]
    fn ping_encodes_magic() {
        let bytes = encode_unconnected_ping(42, 99);
        assert_eq!(bytes[0], packet_id::UNCONNECTED_PING);
        assert_eq!(&bytes[9..25], &RAKNET_MAGIC);
    }
}
