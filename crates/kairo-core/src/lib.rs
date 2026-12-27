//! Core types, low-end performance presets, block registry, and telemetry for Kairo Client.

pub mod block;
pub mod config;
pub mod telemetry;

pub use block::{BlockId, BlockProps, Face};
pub use config::{GraphicsPreset, KairoConfig};
pub use telemetry::FrameTelemetry;
