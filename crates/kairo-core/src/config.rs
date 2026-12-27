//! Low-end device optimization presets and client configuration.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum GraphicsPreset {
    /// Aggressive optimizations for 2-3 GB RAM / older Mali & Adreno GPUs.
    UltraLow,
    /// Default balanced mode for smooth 60 FPS on mid/low-end phones.
    LowEndSmooth,
    /// Higher render distance and sharper resolution scale.
    Balanced,
    /// Full resolution and extended fog/chunks.
    High,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct KairoConfig {
    pub preset: GraphicsPreset,
    /// Chunk radius around the player (horizontal).
    pub render_distance: i32,
    /// Target frame rate cap (0 = uncapped).
    pub target_fps: u32,
    /// Resolution scale multiplier (0.5 - 1.0). Lower dramatically boosts mobile GPU FPS.
    pub resolution_scale: f32,
    /// Enables cheap baked per-vertex ambient occlusion.
    pub smooth_lighting: bool,
    /// Enables fog culling matching render distance.
    pub fog_enabled: bool,
    /// Vertical field of view in degrees.
    pub fov_degrees: f32,
    /// Touch look sensitivity.
    pub touch_sensitivity: f32,
    /// Optional Bedrock server address (host:port) for multiplayer mode.
    pub default_server: String,
    /// Offline player name shown on LAN/offline Bedrock servers.
    pub player_name: String,
}

impl Default for KairoConfig {
    fn default() -> Self {
        Self::from_preset(GraphicsPreset::LowEndSmooth)
    }
}

impl KairoConfig {
    pub fn from_preset(preset: GraphicsPreset) -> Self {
        let (render_distance, target_fps, resolution_scale, smooth_lighting) = match preset {
            GraphicsPreset::UltraLow => (3, 60, 0.65, false),
            GraphicsPreset::LowEndSmooth => (4, 60, 0.80, true),
            GraphicsPreset::Balanced => (6, 60, 0.90, true),
            GraphicsPreset::High => (8, 90, 1.0, true),
        };
        Self {
            preset,
            render_distance,
            target_fps,
            resolution_scale,
            smooth_lighting,
            fog_enabled: true,
            fov_degrees: 72.0,
            touch_sensitivity: 0.0045,
            default_server: "127.0.0.1:19132".to_string(),
            player_name: "KairoPlayer".to_string(),
        }
    }

    /// Approximate fog end distance in blocks matching the loaded chunk radius.
    #[inline]
    pub fn fog_end(&self) -> f32 {
        (self.render_distance as f32) * 16.0
    }

    #[inline]
    pub fn fog_start(&self) -> f32 {
        self.fog_end() * 0.55
    }
}
