//! Pure Rust `wgpu` (Vulkan / GLES3) renderer tailored for smooth low-end Bedrock play.

pub mod atlas;
pub mod camera;
pub mod renderer;

pub use camera::Camera;
pub use renderer::VoxelRenderer;
