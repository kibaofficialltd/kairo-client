//! Fast neighbor-culled voxel mesher with optional cheap per-vertex ambient occlusion.

use bytemuck::{Pod, Zeroable};
use kairo_core::{BlockId, Face};

use crate::chunk::{Chunk, CHUNK_HEIGHT, CHUNK_SIZE};
use crate::world::World;

pub const ATLAS_TILES_PER_ROW: f32 = 8.0;

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ChunkVertex {
    pub pos: [f32; 3],
    pub uv: [f32; 2],
    /// Pre-multiplied directional face shade × ambient occlusion.
    pub shade: f32,
}

#[derive(Debug, Default)]
pub struct ChunkMesh {
    pub vertices: Vec<ChunkVertex>,
    pub indices: Vec<u32>,
}

impl ChunkMesh {
    pub fn is_empty(&self) -> bool {
        self.indices.is_empty()
    }
}

/// Quad corners in CCW winding for each face direction.
const FACE_QUADS: [[([f32; 3], [f32; 2]); 4]; 6] = [
    // PosX (+X)
    [
        ([1.0, 0.0, 1.0], [0.0, 1.0]),
        ([1.0, 0.0, 0.0], [1.0, 1.0]),
        ([1.0, 1.0, 0.0], [1.0, 0.0]),
        ([1.0, 1.0, 1.0], [0.0, 0.0]),
    ],
    // NegX (-X)
    [
        ([0.0, 0.0, 0.0], [0.0, 1.0]),
        ([0.0, 0.0, 1.0], [1.0, 1.0]),
        ([0.0, 1.0, 1.0], [1.0, 0.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.0]),
    ],
    // PosY (+Y)
    [
        ([0.0, 1.0, 1.0], [0.0, 1.0]),
        ([1.0, 1.0, 1.0], [1.0, 1.0]),
        ([1.0, 1.0, 0.0], [1.0, 0.0]),
        ([0.0, 1.0, 0.0], [0.0, 0.0]),
    ],
    // NegY (-Y)
    [
        ([0.0, 0.0, 0.0], [0.0, 1.0]),
        ([1.0, 0.0, 0.0], [1.0, 1.0]),
        ([1.0, 0.0, 1.0], [1.0, 0.0]),
        ([0.0, 0.0, 1.0], [0.0, 0.0]),
    ],
    // PosZ (+Z)
    [
        ([0.0, 0.0, 1.0], [0.0, 1.0]),
        ([1.0, 0.0, 1.0], [1.0, 1.0]),
        ([1.0, 1.0, 1.0], [1.0, 0.0]),
        ([0.0, 1.0, 1.0], [0.0, 0.0]),
    ],
    // NegZ (-Z)
    [
        ([1.0, 0.0, 0.0], [0.0, 1.0]),
        ([0.0, 0.0, 0.0], [1.0, 1.0]),
        ([0.0, 1.0, 0.0], [1.0, 0.0]),
        ([1.0, 1.0, 0.0], [0.0, 0.0]),
    ],
];

/// Builds a culled triangle mesh for `chunk`.
pub fn build_chunk_mesh(world: &World, chunk: &Chunk, smooth_lighting: bool) -> ChunkMesh {
    let mut mesh = ChunkMesh::default();
    let wx0 = chunk.pos.x * CHUNK_SIZE as i32;
    let wz0 = chunk.pos.z * CHUNK_SIZE as i32;
    let tile_step = 1.0 / ATLAS_TILES_PER_ROW;
    // Slight inset prevents texture atlas bleeding on low-precision mobile GPUs.
    let pad = 0.0015;

    for y in 0..CHUNK_HEIGHT {
        for z in 0..CHUNK_SIZE {
            for x in 0..CHUNK_SIZE {
                let block = chunk.get(x, y, z);
                if block.is_air() {
                    continue;
                }
                let wx = wx0 + x as i32;
                let wy = y as i32;
                let wz = wz0 + z as i32;

                for face in Face::ALL {
                    let [nx, ny, nz] = face.normal();
                    let neighbor = world.get_block(wx + nx, wy + ny, wz + nz);
                    let emit = if block == BlockId::Water {
                        neighbor.is_air()
                    } else if block.is_opaque() {
                        !neighbor.is_opaque()
                    } else {
                        neighbor != block && !neighbor.is_opaque()
                    };
                    if !emit {
                        continue;
                    }

                    let tile = block.atlas_tile(face) as f32;
                    let u0 = (tile % ATLAS_TILES_PER_ROW) * tile_step + pad;
                    let v0 = (tile / ATLAS_TILES_PER_ROW).floor() * tile_step + pad;
                    let span = tile_step - pad * 2.0;

                    let base_shade = face.shade();
                    let base_idx = mesh.vertices.len() as u32;
                    let water_drop = if block == BlockId::Water && face == Face::PosY {
                        -0.12
                    } else {
                        0.0
                    };

                    for (corner, uv_local) in FACE_QUADS[face as usize] {
                        let ao = if smooth_lighting && face == Face::PosY {
                            let ox = if corner[0] > 0.5 { 1 } else { -1 };
                            let oz = if corner[2] > 0.5 { 1 } else { -1 };
                            let side1 = world.get_block(wx + ox, wy + 1, wz).is_opaque() as u8;
                            let side2 = world.get_block(wx, wy + 1, wz + oz).is_opaque() as u8;
                            let diag = world.get_block(wx + ox, wy + 1, wz + oz).is_opaque() as u8;
                            let occ = side1 + side2 + diag;
                            1.0 - (occ as f32) * 0.14
                        } else {
                            1.0
                        };

                        mesh.vertices.push(ChunkVertex {
                            pos: [
                                wx as f32 + corner[0],
                                wy as f32 + corner[1] + water_drop,
                                wz as f32 + corner[2],
                            ],
                            uv: [u0 + uv_local[0] * span, v0 + uv_local[1] * span],
                            shade: base_shade * ao,
                        });
                    }

                    mesh.indices.extend_from_slice(&[
                        base_idx,
                        base_idx + 1,
                        base_idx + 2,
                        base_idx,
                        base_idx + 2,
                        base_idx + 3,
                    ]);
                }
            }
        }
    }

    mesh
}
