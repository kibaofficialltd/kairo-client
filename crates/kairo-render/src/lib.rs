//! Pure Rust `wgpu` (Vulkan / GLES3) renderer tailored for smooth low-end Bedrock play.

pub mod atlas;
pub mod camera;
pub mod font;
pub mod hud;
pub mod renderer;

pub use camera::Camera;
pub use font::measure_text;
pub use hud::{HudBatch, HudVertex};
pub use renderer::VoxelRenderer;
