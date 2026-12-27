//! In-memory chunk manager with dynamic loading/unloading around the player.

use std::collections::HashMap;

use kairo_core::BlockId;

use crate::chunk::{terrain_height, Chunk, ChunkPos, CHUNK_HEIGHT, CHUNK_SIZE};

pub struct World {
    pub seed: u32,
    pub chunks: HashMap<ChunkPos, Chunk>,
}

impl World {
    pub fn new(seed: u32) -> Self {
        Self {
            seed,
            chunks: HashMap::new(),
        }
    }

    #[inline]
    pub fn world_to_chunk(wx: i32, wz: i32) -> (ChunkPos, usize, usize) {
        let cx = wx.div_euclid(CHUNK_SIZE as i32);
        let cz = wz.div_euclid(CHUNK_SIZE as i32);
        let lx = wx.rem_euclid(CHUNK_SIZE as i32) as usize;
        let lz = wz.rem_euclid(CHUNK_SIZE as i32) as usize;
        (ChunkPos::new(cx, cz), lx, lz)
    }

    pub fn spawn_point(&self) -> [f32; 3] {
        let h = terrain_height(0, 0, self.seed).max(36);
        [0.5, h as f32 + 2.5, 0.5]
    }

    pub fn ensure_loaded(&mut self, center: ChunkPos, radius: i32) -> Vec<ChunkPos> {
        let mut newly_loaded = Vec::new();
        for dz in -radius..=radius {
            for dx in -radius..=radius {
                let pos = ChunkPos::new(center.x + dx, center.z + dz);
                if let std::collections::hash_map::Entry::Vacant(e) = self.chunks.entry(pos) {
                    e.insert(Chunk::generate(pos, self.seed));
                    newly_loaded.push(pos);
                }
            }
        }
        // Keep RAM bounded on low-end devices by unloading chunks beyond radius + 2.
        let keep = radius + 2;
        self.chunks
            .retain(|p, _| (p.x - center.x).abs() <= keep && (p.z - center.z).abs() <= keep);
        newly_loaded
    }

    #[inline]
    pub fn get_block(&self, wx: i32, wy: i32, wz: i32) -> BlockId {
        if wy < 0 || wy >= CHUNK_HEIGHT as i32 {
            return BlockId::Air;
        }
        let (pos, lx, lz) = Self::world_to_chunk(wx, wz);
        self.chunks
            .get(&pos)
            .map(|c| c.get(lx, wy as usize, lz))
            .unwrap_or(BlockId::Air)
    }

    pub fn set_block(&mut self, wx: i32, wy: i32, wz: i32, block: BlockId) -> Vec<ChunkPos> {
        let mut dirty = Vec::new();
        if wy < 0 || wy >= CHUNK_HEIGHT as i32 {
            return dirty;
        }
        let (pos, lx, lz) = Self::world_to_chunk(wx, wz);
        if let Some(chunk) = self.chunks.get_mut(&pos) {
            chunk.set(lx, wy as usize, lz, block);
            dirty.push(pos);
        }
        // Mark neighbor chunks dirty when editing on a border.
        if lx == 0 {
            let n = ChunkPos::new(pos.x - 1, pos.z);
            if let Some(c) = self.chunks.get_mut(&n) {
                c.dirty = true;
                dirty.push(n);
            }
        } else if lx == CHUNK_SIZE - 1 {
            let n = ChunkPos::new(pos.x + 1, pos.z);
            if let Some(c) = self.chunks.get_mut(&n) {
                c.dirty = true;
                dirty.push(n);
            }
        }
        if lz == 0 {
            let n = ChunkPos::new(pos.x, pos.z - 1);
            if let Some(c) = self.chunks.get_mut(&n) {
                c.dirty = true;
                dirty.push(n);
            }
        } else if lz == CHUNK_SIZE - 1 {
            let n = ChunkPos::new(pos.x, pos.z + 1);
            if let Some(c) = self.chunks.get_mut(&n) {
                c.dirty = true;
                dirty.push(n);
            }
        }
        dirty
    }
}
