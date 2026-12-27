//! Compact 16x128x16 chunk storage tuned for low-end mobile RAM.

use kairo_core::BlockId;

pub const CHUNK_SIZE: usize = 16;
pub const CHUNK_HEIGHT: usize = 128;
pub const SEA_LEVEL: i32 = 34;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ChunkPos {
    pub x: i32,
    pub z: i32,
}

impl ChunkPos {
    #[inline]
    pub const fn new(x: i32, z: i32) -> Self {
        Self { x, z }
    }
}

/// Dense chunk column (16 × 128 × 16 × 2 bytes = 64 KB per chunk).
pub struct Chunk {
    pub pos: ChunkPos,
    blocks: Box<[BlockId]>,
    pub dirty: bool,
}

impl Chunk {
    pub fn new_empty(pos: ChunkPos) -> Self {
        Self {
            pos,
            blocks: vec![BlockId::Air; CHUNK_SIZE * CHUNK_HEIGHT * CHUNK_SIZE].into_boxed_slice(),
            dirty: true,
        }
    }

    #[inline]
    fn idx(x: usize, y: usize, z: usize) -> usize {
        (y * CHUNK_SIZE + z) * CHUNK_SIZE + x
    }

    #[inline]
    pub fn get(&self, x: usize, y: usize, z: usize) -> BlockId {
        if x >= CHUNK_SIZE || y >= CHUNK_HEIGHT || z >= CHUNK_SIZE {
            return BlockId::Air;
        }
        self.blocks[Self::idx(x, y, z)]
    }

    #[inline]
    pub fn set(&mut self, x: usize, y: usize, z: usize, block: BlockId) {
        if x >= CHUNK_SIZE || y >= CHUNK_HEIGHT || z >= CHUNK_SIZE {
            return;
        }
        self.blocks[Self::idx(x, y, z)] = block;
        self.dirty = true;
    }

    /// Generates clean, fast, deterministic Bedrock-like rolling hills, beaches, water, and trees.
    pub fn generate(pos: ChunkPos, seed: u32) -> Self {
        let mut chunk = Self::new_empty(pos);
        let wx0 = pos.x * CHUNK_SIZE as i32;
        let wz0 = pos.z * CHUNK_SIZE as i32;

        for lz in 0..CHUNK_SIZE {
            for lx in 0..CHUNK_SIZE {
                let wx = wx0 + lx as i32;
                let wz = wz0 + lz as i32;
                let h = terrain_height(wx, wz, seed).clamp(4, (CHUNK_HEIGHT - 12) as i32) as usize;

                chunk.set(lx, 0, lz, BlockId::Bedrock);
                for y in 1..h {
                    let b = if y < 10 {
                        BlockId::Deepslate
                    } else if y + 3 < h {
                        BlockId::Stone
                    } else if h <= SEA_LEVEL as usize + 1 {
                        BlockId::Sand
                    } else {
                        BlockId::Dirt
                    };
                    chunk.set(lx, y, lz, b);
                }

                let top = if h <= SEA_LEVEL as usize + 1 {
                    BlockId::Sand
                } else if h > 56 {
                    BlockId::Snow
                } else {
                    BlockId::Grass
                };
                chunk.set(lx, h, lz, top);

                if h < SEA_LEVEL as usize {
                    for y in (h + 1)..=SEA_LEVEL as usize {
                        chunk.set(lx, y, lz, BlockId::Water);
                    }
                }
            }
        }

        // Sprinkle simple oak trees safely away from chunk borders (zero cross-chunk locks).
        for lz in 2..(CHUNK_SIZE - 2) {
            for lx in 2..(CHUNK_SIZE - 2) {
                let wx = wx0 + lx as i32;
                let wz = wz0 + lz as i32;
                let rng = hash2(wx, wz, seed.wrapping_add(7919));
                if rng % 97 != 0 {
                    continue;
                }
                let h = terrain_height(wx, wz, seed).clamp(4, (CHUNK_HEIGHT - 14) as i32) as usize;
                if h <= SEA_LEVEL as usize + 2 || h > 54 {
                    continue;
                }
                let trunk_h = 4 + (rng % 2) as usize;
                for dy in 1..=trunk_h {
                    chunk.set(lx, h + dy, lz, BlockId::OakLog);
                }
                for dy in (trunk_h - 1)..=(trunk_h + 1) {
                    let r: i32 = if dy == trunk_h + 1 { 1 } else { 2 };
                    for dz in -r..=r {
                        for dx in -r..=r {
                            if dx.abs() == r && dz.abs() == r && dy == trunk_h + 1 {
                                continue;
                            }
                            let tx = (lx as i32 + dx) as usize;
                            let tz = (lz as i32 + dz) as usize;
                            let ty = h + dy;
                            if chunk.get(tx, ty, tz).is_air() {
                                chunk.set(tx, ty, tz, BlockId::OakLeaves);
                            }
                        }
                    }
                }
                chunk.set(lx, h + trunk_h + 2, lz, BlockId::OakLeaves);
            }
        }

        chunk.dirty = true;
        chunk
    }
}

#[inline]
fn hash2(x: i32, z: i32, seed: u32) -> u32 {
    let mut h = (x as u32).wrapping_mul(374_761_393)
        ^ (z as u32).wrapping_mul(668_265_263)
        ^ seed.wrapping_mul(1_442_695_041);
    h = (h ^ (h >> 13)).wrapping_mul(1_274_126_177);
    h ^ (h >> 16)
}

#[inline]
fn value_noise(x: f32, z: f32, seed: u32) -> f32 {
    let xi = x.floor() as i32;
    let zi = z.floor() as i32;
    let xf = x - x.floor();
    let zf = z - z.floor();
    let u = xf * xf * (3.0 - 2.0 * xf);
    let v = zf * zf * (3.0 - 2.0 * zf);

    let n00 = (hash2(xi, zi, seed) & 0xffff) as f32 / 65535.0;
    let n10 = (hash2(xi + 1, zi, seed) & 0xffff) as f32 / 65535.0;
    let n01 = (hash2(xi, zi + 1, seed) & 0xffff) as f32 / 65535.0;
    let n11 = (hash2(xi + 1, zi + 1, seed) & 0xffff) as f32 / 65535.0;

    let nx0 = n00 + (n10 - n00) * u;
    let nx1 = n01 + (n11 - n01) * u;
    nx0 + (nx1 - nx0) * v
}

pub fn terrain_height(wx: i32, wz: i32, seed: u32) -> i32 {
    let x = wx as f32;
    let z = wz as f32;
    let n1 = value_noise(x * 0.018, z * 0.018, seed);
    let n2 = value_noise(x * 0.045, z * 0.045, seed.wrapping_add(17));
    let n3 = value_noise(x * 0.11, z * 0.11, seed.wrapping_add(53));
    let h = n1 * 24.0 + n2 * 10.0 + n3 * 3.0;
    22 + h.round() as i32
}
