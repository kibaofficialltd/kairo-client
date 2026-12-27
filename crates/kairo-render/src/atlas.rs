//! Zero-copyright procedural pixel-art atlas generator (8x8 tiles × 16x16 px = 128x128 RGBA).
//!
//! Can be swapped at runtime when the user imports a legal Bedrock `.mcpack` resource pack.

pub const TILE_SIZE: u32 = 16;
pub const TILES_PER_ROW: u32 = 8;
pub const ATLAS_SIZE: u32 = TILE_SIZE * TILES_PER_ROW;

pub fn generate_default_atlas() -> Vec<u8> {
    let mut pixels = vec![0u8; (ATLAS_SIZE * ATLAS_SIZE * 4) as usize];

    for tile in 0u32..17 {
        let tx = (tile % TILES_PER_ROW) * TILE_SIZE;
        let ty = (tile / TILES_PER_ROW) * TILE_SIZE;

        for py in 0..TILE_SIZE {
            for px in 0..TILE_SIZE {
                let n = noise(px, py, tile);
                let rgba = match tile {
                    // 1: grass top
                    1 => tint([89, 159, 64, 255], n, 14),
                    // 2: dirt
                    2 => tint([126, 90, 59, 255], n, 16),
                    // 3: grass side
                    3 => {
                        if py < 4 || (py == 4 && n % 3 == 0) {
                            tint([89, 159, 64, 255], n, 12)
                        } else {
                            tint([126, 90, 59, 255], n, 16)
                        }
                    }
                    // 4: stone
                    4 => tint([128, 128, 132, 255], n, 18),
                    // 5: cobblestone
                    5 => {
                        let mortar = (px % 5 == 0 || py % 5 == 0) && n % 2 == 0;
                        if mortar {
                            tint([82, 82, 86, 255], n, 10)
                        } else {
                            tint([134, 134, 138, 255], n, 22)
                        }
                    }
                    // 6: sand
                    6 => tint([218, 206, 152, 255], n, 12),
                    // 7: water
                    7 => tint([48, 122, 208, 215], n, 14),
                    // 8: oak log side
                    8 => {
                        let stripe = (px % 4 == 0) as i32 * -16;
                        tint_bias([104, 78, 48, 255], n, 10, stripe)
                    }
                    // 9: oak log top
                    9 => {
                        let dx = (px as i32 - 8).abs();
                        let dy = (py as i32 - 8).abs();
                        let d = dx.max(dy);
                        if d >= 6 {
                            tint([98, 72, 44, 255], n, 8)
                        } else if d % 2 == 0 {
                            tint([166, 132, 84, 255], n, 8)
                        } else {
                            tint([146, 114, 70, 255], n, 8)
                        }
                    }
                    // 10: oak leaves
                    10 => {
                        if n % 6 == 0 {
                            tint([42, 92, 32, 255], n, 10)
                        } else {
                            tint([66, 132, 44, 255], n, 20)
                        }
                    }
                    // 11: oak planks
                    11 => {
                        let seam = py % 4 == 0;
                        if seam {
                            tint([118, 86, 52, 255], n, 8)
                        } else {
                            tint([166, 128, 78, 255], n, 14)
                        }
                    }
                    // 12: glass
                    12 => {
                        let border = px == 0 || py == 0 || px == 15 || py == 15;
                        let glint = (px == 3 && py == 3) || (px == 4 && py == 4) || (px == 12 && py == 11);
                        if border {
                            [208, 232, 240, 220]
                        } else if glint {
                            [245, 252, 255, 220]
                        } else {
                            [185, 220, 235, 110]
                        }
                    }
                    // 13: bedrock
                    13 => tint([54, 54, 58, 255], n, 28),
                    // 14: snow
                    14 => tint([240, 244, 248, 255], n, 8),
                    // 15: gravel
                    15 => tint([126, 122, 120, 255], n, 28),
                    // 16: deepslate
                    16 => tint([74, 74, 82, 255], n, 16),
                    _ => [0, 0, 0, 0],
                };

                let dst_x = tx + px;
                let dst_y = ty + py;
                let idx = ((dst_y * ATLAS_SIZE + dst_x) * 4) as usize;
                pixels[idx..idx + 4].copy_from_slice(&rgba);
            }
        }
    }

    pixels
}

#[inline]
fn noise(x: u32, y: u32, seed: u32) -> u32 {
    let mut h = x
        .wrapping_mul(374_761_393)
        .wrapping_add(y.wrapping_mul(668_265_263))
        .wrapping_add(seed.wrapping_mul(1_442_695_041));
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

#[inline]
fn tint(base: [u8; 4], n: u32, amp: i32) -> [u8; 4] {
    tint_bias(base, n, amp, 0)
}

#[inline]
fn tint_bias(base: [u8; 4], n: u32, amp: i32, bias: i32) -> [u8; 4] {
    let delta = ((n % (amp as u32 * 2 + 1)) as i32) - amp + bias;
    [
        (base[0] as i32 + delta).clamp(0, 255) as u8,
        (base[1] as i32 + delta).clamp(0, 255) as u8,
        (base[2] as i32 + delta).clamp(0, 255) as u8,
        base[3],
    ]
}
