//! Kairo Client Android entry point (`NativeActivity` + `winit` + `wgpu`).
//!
//! Pure Rust Minecraft: Bedrock Edition client engineered for smooth FPS on low-end devices.

use std::collections::HashMap;
use std::sync::Arc;
use std::time::Instant;

use glam::Vec3;
use kairo_core::{BlockId, FrameTelemetry, KairoConfig};
use kairo_render::{Camera, VoxelRenderer};
use kairo_world::{build_chunk_mesh, raycast_block, ChunkPos, World};
use winit::application::ApplicationHandler;
use winit::event::{ElementState, Touch, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

#[cfg(target_os = "android")]
use android_activity::AndroidApp;
#[cfg(target_os = "android")]
use winit::platform::android::EventLoopBuilderExtAndroid;

#[derive(Default)]
struct TouchState {
    move_finger: Option<(u64, Vec3)>, // (id, anchor_xy)
    move_vec: Vec3,                    // x = strafe, y = forward
    look_finger: Option<(u64, (f64, f64))>,
    tap_start: HashMap<u64, (Instant, (f64, f64))>,
}

struct KairoApp {
    config: KairoConfig,
    world: World,
    camera: Camera,
    renderer: Option<VoxelRenderer>,
    window: Option<Arc<Window>>,
    window_size: (u32, u32),
    touch: TouchState,
    telemetry: FrameTelemetry,
    last_frame: Instant,
    last_chunk: Option<ChunkPos>,
    selected_block: BlockId,
}

impl KairoApp {
    fn new() -> Self {
        let config = KairoConfig::default();
        let mut world = World::new(2026_12_27);
        let spawn_chunk = ChunkPos::new(0, 0);
        world.ensure_loaded(spawn_chunk, config.render_distance);
        let spawn = world.spawn_point();

        Self {
            camera: Camera::new(Vec3::from_array(spawn), config.fov_degrees, 16.0 / 9.0),
            config,
            world,
            renderer: None,
            window: None,
            window_size: (1280, 720),
            touch: TouchState::default(),
            telemetry: FrameTelemetry::default(),
            last_frame: Instant::now(),
            last_chunk: None,
            selected_block: BlockId::OakPlanks,
        }
    }

    fn sync_chunks(&mut self) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let (center, _, _) = World::world_to_chunk(
            self.camera.position.x.floor() as i32,
            self.camera.position.z.floor() as i32,
        );
        if self.last_chunk != Some(center) {
            self.world.ensure_loaded(center, self.config.render_distance);
            renderer.prune_chunks(center, self.config.render_distance + 2);
            self.last_chunk = Some(center);
        }

        // Upload at most 2 dirty chunks per frame to prevent frame drops on low-end CPUs.
        let dirty_positions: Vec<ChunkPos> = self
            .world
            .chunks
            .iter()
            .filter(|(_, c)| c.dirty)
            .map(|(p, _)| *p)
            .take(2)
            .collect();

        for pos in dirty_positions {
            if let Some(chunk) = self.world.chunks.get(&pos) {
                let mesh = build_chunk_mesh(&self.world, chunk, self.config.smooth_lighting);
                renderer.upload_chunk(pos, &mesh);
            }
            if let Some(chunk) = self.world.chunks.get_mut(&pos) {
                chunk.dirty = false;
            }
        }
    }

    fn handle_touch(&mut self, touch: Touch) {
        let half_w = (self.window_size.0 as f64) * 0.5;
        let pos = (touch.location.x, touch.location.y);

        match touch.phase {
            TouchPhase::Started => {
                self.touch.tap_start.insert(touch.id, (Instant::now(), pos));
                if pos.0 < half_w && self.touch.move_finger.is_none() {
                    self.touch.move_finger = Some((touch.id, Vec3::new(pos.0 as f32, pos.1 as f32, 0.0)));
                } else if self.touch.look_finger.is_none() {
                    self.touch.look_finger = Some((touch.id, pos));
                }
            }
            TouchPhase::Moved => {
                if let Some((id, anchor)) = self.touch.move_finger {
                    if id == touch.id {
                        let dx = (pos.0 as f32 - anchor.x) / 90.0;
                        let dy = (anchor.y - pos.1 as f32) / 90.0;
                        let v = Vec3::new(dx, dy, 0.0);
                        self.touch.move_vec = if v.length() > 1.0 { v.normalize() } else { v };
                    }
                }
                if let Some((id, prev)) = self.touch.look_finger {
                    if id == touch.id {
                        let dx = (pos.0 - prev.0) as f32;
                        let dy = (pos.1 - prev.1) as f32;
                        self.camera.rotate(
                            dx * self.config.touch_sensitivity,
                            -dy * self.config.touch_sensitivity,
                        );
                        self.touch.look_finger = Some((id, pos));
                    }
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                if let Some((start_time, start_pos)) = self.touch.tap_start.remove(&touch.id) {
                    let dist = ((pos.0 - start_pos.0).powi(2) + (pos.1 - start_pos.1).powi(2)).sqrt();
                    if start_time.elapsed().as_millis() < 220 && dist < 24.0 {
                        // Quick tap on right half breaks block; quick tap on upper-right places block.
                        if let Some(hit) = raycast_block(&self.world, self.camera.position, self.camera.forward(), 6.0) {
                            let h = self.window_size.1 as f64;
                            if pos.0 >= half_w && pos.1 < h * 0.45 {
                                self.world.set_block(
                                    hit.place_pos.x,
                                    hit.place_pos.y,
                                    hit.place_pos.z,
                                    self.selected_block,
                                );
                            } else if pos.0 >= half_w {
                                self.world.set_block(hit.block.x, hit.block.y, hit.block.z, BlockId::Air);
                            }
                        }
                    }
                }
                if self.touch.move_finger.map(|(id, _)| id) == Some(touch.id) {
                    self.touch.move_finger = None;
                    self.touch.move_vec = Vec3::ZERO;
                }
                if self.touch.look_finger.map(|(id, _)| id) == Some(touch.id) {
                    self.touch.look_finger = None;
                }
            }
        }
    }

    fn update_and_render(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.001, 0.1);
        self.last_frame = now;

        // Smooth camera-relative movement (free-fly starter mode for instant smooth exploration).
        let speed = 9.0 * dt;
        let forward = self.camera.forward();
        let right = self.camera.right_flat();
        self.camera.position += forward * (self.touch.move_vec.y * speed);
        self.camera.position += right * (self.touch.move_vec.x * speed);

        self.sync_chunks();

        if let Some(renderer) = self.renderer.as_mut() {
            match renderer.render(&self.camera, &self.config) {
                Ok(()) => {}
                Err(wgpu::SurfaceError::Lost | wgpu::SurfaceError::Outdated) => {
                    renderer.resize(self.window_size.0, self.window_size.1);
                }
                Err(wgpu::SurfaceError::OutOfMemory) => {
                    log::error!("GPU out of memory — lowering chunk radius");
                    self.config.render_distance = (self.config.render_distance - 1).max(2);
                }
                Err(e) => log::warn!("Surface error: {e:?}"),
            }
            if self.telemetry.record(dt) {
                log::info!(
                    "Kairo Client | {:.1} FPS ({:.2} ms) | chunks={} | backend={}",
                    self.telemetry.fps,
                    self.telemetry.frame_ms,
                    renderer.chunk_count(),
                    renderer.backend_name
                );
            }
        }
    }
}

impl ApplicationHandler for KairoApp {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        let attrs = Window::default_attributes().with_title("Kairo Client");
        let window = Arc::new(
            event_loop
                .create_window(attrs)
                .expect("Failed to create Kairo Client window"),
        );
        let size = window.inner_size();
        self.window_size = (size.width.max(1), size.height.max(1));
        self.camera.aspect = self.window_size.0 as f32 / self.window_size.1 as f32;
        self.renderer = Some(VoxelRenderer::new(
            window.clone(),
            self.window_size.0,
            self.window_size.1,
        ));
        self.window = Some(window);
        self.last_chunk = None;
        self.sync_chunks();
        log::info!("Kairo Client resumed ({}x{})", self.window_size.0, self.window_size.1);
    }

    fn suspended(&mut self, _event_loop: &ActiveEventLoop) {
        self.renderer = None;
        self.window = None;
        log::info!("Kairo Client suspended");
    }

    fn window_event(&mut self, event_loop: &ActiveEventLoop, _id: WindowId, event: WindowEvent) {
        match event {
            WindowEvent::CloseRequested => event_loop.exit(),
            WindowEvent::Resized(size) => {
                self.window_size = (size.width.max(1), size.height.max(1));
                self.camera.aspect = self.window_size.0 as f32 / self.window_size.1 as f32;
                if let Some(renderer) = self.renderer.as_mut() {
                    renderer.resize(self.window_size.0, self.window_size.1);
                }
            }
            WindowEvent::Touch(touch) => self.handle_touch(touch),
            WindowEvent::KeyboardInput { event, .. } => {
                if event.state == ElementState::Pressed {
                    self.selected_block = BlockId::Cobblestone;
                }
            }
            WindowEvent::RedrawRequested => {
                self.update_and_render();
            }
            _ => {}
        }
    }

    fn about_to_wait(&mut self, _event_loop: &ActiveEventLoop) {
        if let Some(window) = self.window.as_ref() {
            window.request_redraw();
        }
    }
}

#[cfg(target_os = "android")]
#[no_mangle]
fn android_main(app: AndroidApp) {
    android_logger::init_once(
        android_logger::Config::default()
            .with_max_level(log::LevelFilter::Info)
            .with_tag("KairoClient"),
    );
    log::info!("Starting Kairo Client (Rust Bedrock Engine)...");

    let event_loop = EventLoop::builder()
        .with_android_app(app)
        .build()
        .expect("Failed to create Android event loop");
    event_loop.set_control_flow(ControlFlow::Poll);

    let mut kairo = KairoApp::new();
    event_loop
        .run_app(&mut kairo)
        .expect("Kairo Client event loop failed");
}

#[cfg(not(target_os = "android"))]
#[allow(dead_code)]
fn main_stub() {
    let _ = ControlFlow::Poll;
}
