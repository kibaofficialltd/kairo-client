//! Lightweight zero-allocation FPS and frame-time tracker.

#[derive(Debug, Clone)]
pub struct FrameTelemetry {
    accum_secs: f32,
    frames: u32,
    pub fps: f32,
    pub frame_ms: f32,
    pub drawn_chunks: usize,
    pub total_vertices: usize,
}

impl Default for FrameTelemetry {
    fn default() -> Self {
        Self {
            accum_secs: 0.0,
            frames: 0,
            fps: 0.0,
            frame_ms: 0.0,
            drawn_chunks: 0,
            total_vertices: 0,
        }
    }
}

impl FrameTelemetry {
    /// Records one rendered frame delta time in seconds. Returns `true` when FPS updates (~2 Hz).
    pub fn record(&mut self, dt_secs: f32) -> bool {
        self.accum_secs += dt_secs;
        self.frames += 1;
        if self.accum_secs >= 0.5 {
            self.fps = self.frames as f32 / self.accum_secs;
            self.frame_ms = (self.accum_secs / self.frames as f32) * 1000.0;
            self.accum_secs = 0.0;
            self.frames = 0;
            true
        } else {
            false
        }
    }
}
