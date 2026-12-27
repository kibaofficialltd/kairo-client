//! Bedrock-oriented block IDs and material metadata.
//!
//! Runtime IDs can be remapped at login from Bedrock's `StartGame` block palette.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[repr(u16)]
pub enum BlockId {
    #[default]
    Air = 0,
    Grass = 1,
    Dirt = 2,
    Stone = 3,
    Cobblestone = 4,
    Sand = 5,
    Water = 6,
    OakLog = 7,
    OakLeaves = 8,
    OakPlanks = 9,
    Glass = 10,
    Bedrock = 11,
    Snow = 12,
    Gravel = 13,
    Deepslate = 14,
}

impl BlockId {
    #[inline]
    pub fn from_raw(id: u16) -> Self {
        match id {
            1 => Self::Grass,
            2 => Self::Dirt,
            3 => Self::Stone,
            4 => Self::Cobblestone,
            5 => Self::Sand,
            6 => Self::Water,
            7 => Self::OakLog,
            8 => Self::OakLeaves,
            9 => Self::OakPlanks,
            10 => Self::Glass,
            11 => Self::Bedrock,
            12 => Self::Snow,
            13 => Self::Gravel,
            14 => Self::Deepslate,
            _ => Self::Air,
        }
    }

    #[inline]
    pub fn is_air(self) -> bool {
        self == Self::Air
    }

    #[inline]
    pub fn is_opaque(self) -> bool {
        !matches!(self, Self::Air | Self::Water | Self::Glass | Self::OakLeaves)
    }

    #[inline]
    pub fn is_solid(self) -> bool {
        !matches!(self, Self::Air | Self::Water)
    }

    #[inline]
    pub fn is_transparent(self) -> bool {
        matches!(self, Self::Water | Self::Glass | Self::OakLeaves)
    }

    /// Texture atlas tile index (row-major 8x8 atlas) for a given face.
    #[inline]
    pub fn atlas_tile(self, face: Face) -> u8 {
        match self {
            Self::Air => 0,
            Self::Grass => match face {
                Face::PosY => 1,
                Face::NegY => 2,
                _ => 3,
            },
            Self::Dirt => 2,
            Self::Stone => 4,
            Self::Cobblestone => 5,
            Self::Sand => 6,
            Self::Water => 7,
            Self::OakLog => match face {
                Face::PosY | Face::NegY => 9,
                _ => 8,
            },
            Self::OakLeaves => 10,
            Self::OakPlanks => 11,
            Self::Glass => 12,
            Self::Bedrock => 13,
            Self::Snow => 14,
            Self::Gravel => 15,
            Self::Deepslate => 16,
        }
    }

    #[inline]
    pub fn props(self) -> BlockProps {
        BlockProps {
            opaque: self.is_opaque(),
            solid: self.is_solid(),
            transparent: self.is_transparent(),
        }
    }

    /// Simple fallback tint multiplier for crisp, vivid Bedrock-style lighting.
    #[inline]
    pub fn name(self) -> &'static str {
        match self {
            Self::Air => "minecraft:air",
            Self::Grass => "minecraft:grass_block",
            Self::Dirt => "minecraft:dirt",
            Self::Stone => "minecraft:stone",
            Self::Cobblestone => "minecraft:cobblestone",
            Self::Sand => "minecraft:sand",
            Self::Water => "minecraft:water",
            Self::OakLog => "minecraft:oak_log",
            Self::OakLeaves => "minecraft:oak_leaves",
            Self::OakPlanks => "minecraft:oak_planks",
            Self::Glass => "minecraft:glass",
            Self::Bedrock => "minecraft:bedrock",
            Self::Snow => "minecraft:snow",
            Self::Gravel => "minecraft:gravel",
            Self::Deepslate => "minecraft:deepslate",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BlockProps {
    pub opaque: bool,
    pub solid: bool,
    pub transparent: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Face {
    PosX = 0,
    NegX = 1,
    PosY = 2,
    NegY = 3,
    PosZ = 4,
    NegZ = 5,
}

impl Face {
    pub const ALL: [Face; 6] = [
        Face::PosX,
        Face::NegX,
        Face::PosY,
        Face::NegY,
        Face::PosZ,
        Face::NegZ,
    ];

    #[inline]
    pub fn normal(self) -> [i32; 3] {
        match self {
            Face::PosX => [1, 0, 0],
            Face::NegX => [-1, 0, 0],
            Face::PosY => [0, 1, 0],
            Face::NegY => [0, -1, 0],
            Face::PosZ => [0, 0, 1],
            Face::NegZ => [0, 0, -1],
        }
    }

    #[inline]
    pub fn shade(self) -> f32 {
        match self {
            Face::PosY => 1.0,
            Face::PosZ | Face::NegZ => 0.86,
            Face::PosX | Face::NegX => 0.74,
            Face::NegY => 0.56,
        }
    }
}
