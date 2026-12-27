//! Kairo Client Android entry point (`NativeActivity` + `winit` + `wgpu`).
//!
//! Pure Rust Minecraft: Bedrock Edition client engineered for smooth FPS on low-end devices.
//! M2: Title screen, real physics (gravity/AABB/jump/sneak), Bedrock D-pad & 9-slot hotbar,
//! live FPS counter, drifting clouds/sun, block selection outline, and RakNet server pinger.

use std::collections::HashMap;
use std::net::ToSocketAddrs;
use std::sync::{mpsc, Arc};
use std::time::{Duration, Instant};

use glam::Vec3;
use kairo_assets::{find_user_pack, load_pack_from_zip};
use kairo_core::{BlockId, Face, FrameTelemetry, GraphicsPreset, KairoConfig};
use kairo_raknet::ping_server;
use kairo_render::atlas::generate_default_atlas;
use kairo_render::{Camera, HudBatch, VoxelRenderer};
use kairo_world::{build_chunk_mesh, raycast_block, ChunkPos, World};
use winit::application::ApplicationHandler;
use winit::event::{Touch, TouchPhase, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::window::{Window, WindowId};

#[cfg(target_os = "android")]
use android_activity::AndroidApp;
#[cfg(target_os = "android")]
use winit::platform::android::EventLoopBuilderExtAndroid;

const HOTBAR_BLOCKS: [BlockId; 9] = [
    BlockId::Grass,
    BlockId::Dirt,
    BlockId::Stone,
    BlockId::Cobblestone,
    BlockId::OakPlanks,
    BlockId::OakLog,
    BlockId::OakLeaves,
    BlockId::Glass,
    BlockId::Sand,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Title,
    Playing,
    Paused,
    Settings,
    Servers,
}

#[derive(Debug, Clone)]
struct ServerEntry {
    name: &'static str,
    addr: &'static str,
    status: String,
    pinging: bool,
}

#[derive(Debug, Clone, Copy)]
struct Rect {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Rect {
    #[inline]
    fn contains(self, px: f32, py: f32) -> bool {
        px >= self.x && px <= self.x + self.w && py >= self.y && py <= self.y + self.h
    }
}

#[derive(Default)]
struct ButtonHits {
    // Title
    title_play: Option<Rect>,
    title_servers: Option<Rect>,
    title_settings: Option<Rect>,
    // Pause
    pause_resume: Option<Rect>,
    pause_settings: Option<Rect>,
    pause_respawn: Option<Rect>,
    pause_menu: Option<Rect>,
    // Settings
    set_preset: Option<Rect>,
    set_dist: Option<Rect>,
    set_lighting: Option<Rect>,
    set_fog: Option<Rect>,
    set_fly: Option<Rect>,
    set_pack: Option<Rect>,
    set_back: Option<Rect>,
    // Servers
    srv_ping_all: Option<Rect>,
    srv_back: Option<Rect>,
    // In-game HUD
    hud_pause: Option<Rect>,
    hud_fly: Option<Rect>,
    dpad_up: Option<Rect>,
    dpad_down: Option<Rect>,
    dpad_left: Option<Rect>,
    dpad_right: Option<Rect>,
    dpad_sneak: Option<Rect>,
    btn_jump: Option<Rect>,
    btn_break: Option<Rect>,
    btn_place: Option<Rect>,
    hotbar: [Option<Rect>; 9],
}

#[derive(Default)]
struct ControlState {
    forward: bool,
    back: bool,
    left: bool,
    right: bool,
    jump_held: bool,
    sneak: bool,
}

struct KairoApp {
    config: KairoConfig,
    screen: Screen,
    return_screen: Screen,
    world: World,
    camera: Camera,
    player_pos: Vec3, // feet position
    velocity: Vec3,
    on_ground: bool,
    fly_mode: bool,
    renderer: Option<VoxelRenderer>,
    window: Option<Arc<Window>>,
    window_size: (u32, u32),
    hud: HudBatch,
    hits: ButtonHits,
    active_touches: HashMap<u64, (f32, f32)>,
    look_finger: Option<(u64, (f32, f32))>,
    controls: ControlState,
    selected_slot: usize,
    telemetry: FrameTelemetry,
    last_frame: Instant,
    elapsed_secs: f32,
    last_chunk: Option<ChunkPos>,
    servers: Vec<ServerEntry>,
    ping_tx: mpsc::Sender<(usize, String)>,
    ping_rx: mpsc::Receiver<(usize, String)>,
    pack_status: String,
}

impl KairoApp {
    fn new() -> Self {
        let config = KairoConfig::default();
        let mut world = World::new(2026_12_27);
        world.ensure_loaded(ChunkPos::new(0, 0), config.render_distance);
        let spawn = Vec3::from_array(world.spawn_point());
        let (ping_tx, ping_rx) = mpsc::channel();

        let servers = vec![
            ServerEntry {
                name: "Local Bedrock / LAN",
                addr: "127.0.0.1:19132",
                status: "TAP PING TO CHECK".to_string(),
                pinging: false,
            },
            ServerEntry {
                name: "The Hive (Bedrock)",
                addr: "geo.hivebedrock.network:19132",
                status: "RAKNET READY".to_string(),
                pinging: false,
            },
            ServerEntry {
                name: "CubeCraft (Bedrock)",
                addr: "mco.cubecraft.net:19132",
                status: "RAKNET READY".to_string(),
                pinging: false,
            },
            ServerEntry {
                name: "Lifeboat (Bedrock)",
                addr: "play.lbsg.net:19132",
                status: "RAKNET READY".to_string(),
                pinging: false,
            },
        ];

        Self {
            camera: Camera::new(spawn + Vec3::new(0.0, 1.62, 0.0), config.fov_degrees, 16.0 / 9.0),
            config,
            screen: Screen::Title,
            return_screen: Screen::Title,
            world,
            player_pos: spawn,
            velocity: Vec3::ZERO,
            on_ground: false,
            fly_mode: false,
            renderer: None,
            window: None,
            window_size: (1280, 720),
            hud: HudBatch::new(1280.0, 720.0),
            hits: ButtonHits::default(),
            active_touches: HashMap::new(),
            look_finger: None,
            controls: ControlState::default(),
            selected_slot: 4, // Oak Planks default
            telemetry: FrameTelemetry::default(),
            last_frame: Instant::now(),
            elapsed_secs: 0.0,
            last_chunk: None,
            servers,
            ping_tx,
            ping_rx,
            pack_status: "DEFAULT (TAP TO LOAD .MCPACK)".to_string(),
        }
    }

    fn reload_user_pack(&mut self) {
        let dirs = vec![
            std::path::PathBuf::from("/sdcard/Android/data/com.kibaofficial.kairoclient/files/packs"),
            std::path::PathBuf::from("/sdcard/KairoClient/packs"),
            std::path::PathBuf::from("/sdcard/Download"),
        ];
        if let Some(pack_path) = find_user_pack(&dirs) {
            let base = generate_default_atlas();
            match load_pack_from_zip(&pack_path, base) {
                Ok(loaded) => {
                    if let Some(renderer) = self.renderer.as_ref() {
                        renderer.reload_atlas(&loaded.atlas_rgba);
                    }
                    self.pack_status = format!("{} ({} TILES)", loaded.name.to_uppercase(), loaded.tiles_replaced);
                }
                Err(e) => {
                    log::warn!("Kairo Pack load failed: {e}");
                    self.pack_status = "LOAD FAILED (CHECK .MCPACK)".to_string();
                }
            }
        } else {
            self.pack_status = "NO .MCPACK FOUND IN DOWNLOAD".to_string();
        }
    }

    fn respawn(&mut self) {
        let sp = Vec3::from_array(self.world.spawn_point());
        self.player_pos = sp;
        self.velocity = Vec3::ZERO;
        self.on_ground = false;
    }

    fn trigger_server_pings(&mut self) {
        for (idx, srv) in self.servers.iter_mut().enumerate() {
            if srv.pinging {
                continue;
            }
            srv.pinging = true;
            srv.status = "PINGING...".to_string();
            let addr_str = srv.addr.to_string();
            let tx = self.ping_tx.clone();
            std::thread::spawn(move || {
                let msg = match addr_str.to_socket_addrs() {
                    Ok(mut iter) => match iter.next() {
                        Some(sock) => {
                            let t0 = Instant::now();
                            match ping_server(sock, 0x4B41_4952_4F00_0001, Duration::from_secs(2)) {
                                Ok(info) => {
                                    let ms = t0.elapsed().as_millis();
                                    format!(
                                        "ONLINE {}MS | {}/{} | {}",
                                        ms, info.online_players, info.max_players, info.version
                                    )
                                }
                                Err(_) => "OFFLINE / TIMEOUT".to_string(),
                            }
                        }
                        None => "DNS NOT FOUND".to_string(),
                    },
                    Err(_) => "DNS ERROR".to_string(),
                };
                let _ = tx.send((idx, msg));
            });
        }
    }

    fn poll_server_pings(&mut self) {
        while let Ok((idx, status)) = self.ping_rx.try_recv() {
            if let Some(srv) = self.servers.get_mut(idx) {
                srv.status = status;
                srv.pinging = false;
            }
        }
    }

    fn sync_chunks(&mut self) {
        let Some(renderer) = self.renderer.as_mut() else {
            return;
        };
        let (center, _, _) = World::world_to_chunk(
            self.player_pos.x.floor() as i32,
            self.player_pos.z.floor() as i32,
        );
        if self.last_chunk != Some(center) {
            self.world.ensure_loaded(center, self.config.render_distance);
            renderer.prune_chunks(center, self.config.render_distance + 2);
            self.last_chunk = Some(center);
        }

        // Upload up to 2 dirty chunks per frame to keep frame pacing smooth on low-end CPUs.
        let dirty: Vec<ChunkPos> = self
            .world
            .chunks
            .iter()
            .filter(|(_, c)| c.dirty)
            .map(|(p, _)| *p)
            .take(2)
            .collect();

        for pos in dirty {
            if let Some(chunk) = self.world.chunks.get(&pos) {
                let mesh = build_chunk_mesh(&self.world, chunk, self.config.smooth_lighting);
                renderer.upload_chunk(pos, &mesh);
            }
            if let Some(chunk) = self.world.chunks.get_mut(&pos) {
                chunk.dirty = false;
            }
        }
    }

    fn collides_at(&self, pos: Vec3) -> bool {
        let r = 0.30;
        let h = if self.controls.sneak { 1.45 } else { 1.80 };
        let min_x = (pos.x - r).floor() as i32;
        let max_x = (pos.x + r).floor() as i32;
        let min_y = pos.y.floor() as i32;
        let max_y = (pos.y + h - 0.01).floor() as i32;
        let min_z = (pos.z - r).floor() as i32;
        let max_z = (pos.z + r).floor() as i32;
        for y in min_y..=max_y {
            for z in min_z..=max_z {
                for x in min_x..=max_x {
                    if self.world.get_block(x, y, z).is_solid() {
                        return true;
                    }
                }
            }
        }
        false
    }

    fn update_player_physics(&mut self, dt: f32) {
        let forward = self.camera.forward_flat();
        let right = self.camera.right_flat();
        let mut wish = Vec3::ZERO;
        if self.controls.forward {
            wish += forward;
        }
        if self.controls.back {
            wish -= forward;
        }
        if self.controls.right {
            wish += right;
        }
        if self.controls.left {
            wish -= right;
        }
        if wish.length_squared() > 0.0 {
            wish = wish.normalize();
        }

        if self.fly_mode {
            let speed = 10.5 * dt;
            self.player_pos += wish * speed;
            if self.controls.jump_held {
                self.player_pos.y += 8.0 * dt;
            }
            if self.controls.sneak {
                self.player_pos.y -= 8.0 * dt;
            }
            self.velocity = Vec3::ZERO;
            self.on_ground = false;
        } else {
            let move_speed = if self.controls.sneak { 2.6 } else { 5.2 };
            let step_x = wish.x * move_speed * dt;
            let try_x = self.player_pos + Vec3::new(step_x, 0.0, 0.0);
            if !self.collides_at(try_x) {
                self.player_pos.x = try_x.x;
            }

            let step_z = wish.z * move_speed * dt;
            let try_z = self.player_pos + Vec3::new(0.0, 0.0, step_z);
            if !self.collides_at(try_z) {
                self.player_pos.z = try_z.z;
            }

            if self.controls.jump_held && self.on_ground {
                self.velocity.y = 9.2;
                self.on_ground = false;
            }

            self.velocity.y = (self.velocity.y - 28.0 * dt).max(-36.0);
            let try_y = self.player_pos + Vec3::new(0.0, self.velocity.y * dt, 0.0);
            if !self.collides_at(try_y) {
                self.player_pos.y = try_y.y;
                self.on_ground = false;
            } else {
                if self.velocity.y < 0.0 {
                    self.on_ground = true;
                }
                self.velocity.y = 0.0;
            }
        }

        if self.player_pos.y < -16.0 {
            self.respawn();
        }

        let eye_h = if self.controls.sneak && !self.fly_mode {
            1.28
        } else {
            1.62
        };
        self.camera.position = self.player_pos + Vec3::new(0.0, eye_h, 0.0);
    }

    fn action_break(&mut self) {
        if let Some(hit) = raycast_block(&self.world, self.camera.position, self.camera.forward(), 6.0) {
            self.world.set_block(hit.block.x, hit.block.y, hit.block.z, BlockId::Air);
        }
    }

    fn action_place(&mut self) {
        if let Some(hit) = raycast_block(&self.world, self.camera.position, self.camera.forward(), 6.0) {
            let p = hit.place_pos;
            let block = HOTBAR_BLOCKS[self.selected_slot];
            let feet = self.player_pos;
            let overlaps_player = p.x >= (feet.x - 0.35).floor() as i32
                && p.x <= (feet.x + 0.35).floor() as i32
                && p.z >= (feet.z - 0.35).floor() as i32
                && p.z <= (feet.z + 0.35).floor() as i32
                && p.y >= feet.y.floor() as i32
                && p.y <= (feet.y + 1.75).floor() as i32;
            if !overlaps_player {
                self.world.set_block(p.x, p.y, p.z, block);
            }
        }
    }

    fn refresh_dpad_from_touches(&mut self) {
        self.controls.forward = false;
        self.controls.back = false;
        self.controls.left = false;
        self.controls.right = false;
        self.controls.jump_held = false;
        for &(tx, ty) in self.active_touches.values() {
            if self.hits.dpad_up.is_some_and(|r| r.contains(tx, ty)) {
                self.controls.forward = true;
            }
            if self.hits.dpad_down.is_some_and(|r| r.contains(tx, ty)) {
                self.controls.back = true;
            }
            if self.hits.dpad_left.is_some_and(|r| r.contains(tx, ty)) {
                self.controls.left = true;
            }
            if self.hits.dpad_right.is_some_and(|r| r.contains(tx, ty)) {
                self.controls.right = true;
            }
            if self.hits.btn_jump.is_some_and(|r| r.contains(tx, ty)) {
                self.controls.jump_held = true;
            }
        }
    }

    fn handle_tap_down(&mut self, x: f32, y: f32) -> bool {
        match self.screen {
            Screen::Title => {
                if self.hits.title_play.is_some_and(|r| r.contains(x, y)) {
                    self.screen = Screen::Playing;
                    return true;
                }
                if self.hits.title_servers.is_some_and(|r| r.contains(x, y)) {
                    self.screen = Screen::Servers;
                    self.trigger_server_pings();
                    return true;
                }
                if self.hits.title_settings.is_some_and(|r| r.contains(x, y)) {
                    self.return_screen = Screen::Title;
                    self.screen = Screen::Settings;
                    return true;
                }
                true
            }
            Screen::Paused => {
                if self.hits.pause_resume.is_some_and(|r| r.contains(x, y)) {
                    self.screen = Screen::Playing;
                    return true;
                }
                if self.hits.pause_settings.is_some_and(|r| r.contains(x, y)) {
                    self.return_screen = Screen::Paused;
                    self.screen = Screen::Settings;
                    return true;
                }
                if self.hits.pause_respawn.is_some_and(|r| r.contains(x, y)) {
                    self.respawn();
                    self.screen = Screen::Playing;
                    return true;
                }
                if self.hits.pause_menu.is_some_and(|r| r.contains(x, y)) {
                    self.screen = Screen::Title;
                    return true;
                }
                true
            }
            Screen::Settings => {
                if self.hits.set_preset.is_some_and(|r| r.contains(x, y)) {
                    let next = match self.config.preset {
                        GraphicsPreset::UltraLow => GraphicsPreset::LowEndSmooth,
                        GraphicsPreset::LowEndSmooth => GraphicsPreset::Balanced,
                        GraphicsPreset::Balanced => GraphicsPreset::High,
                        GraphicsPreset::High => GraphicsPreset::UltraLow,
                    };
                    self.config = KairoConfig::from_preset(next);
                    self.last_chunk = None;
                    return true;
                }
                if self.hits.set_dist.is_some_and(|r| r.contains(x, y)) {
                    self.config.render_distance = if self.config.render_distance >= 8 {
                        2
                    } else {
                        self.config.render_distance + 1
                    };
                    self.last_chunk = None;
                    return true;
                }
                if self.hits.set_lighting.is_some_and(|r| r.contains(x, y)) {
                    self.config.smooth_lighting = !self.config.smooth_lighting;
                    for c in self.world.chunks.values_mut() {
                        c.dirty = true;
                    }
                    return true;
                }
                if self.hits.set_fog.is_some_and(|r| r.contains(x, y)) {
                    self.config.fog_enabled = !self.config.fog_enabled;
                    return true;
                }
                if self.hits.set_fly.is_some_and(|r| r.contains(x, y)) {
                    self.fly_mode = !self.fly_mode;
                    return true;
                }
                if self.hits.set_pack.is_some_and(|r| r.contains(x, y)) {
                    self.reload_user_pack();
                    return true;
                }
                if self.hits.set_back.is_some_and(|r| r.contains(x, y)) {
                    self.screen = self.return_screen;
                    return true;
                }
                true
            }
            Screen::Servers => {
                if self.hits.srv_ping_all.is_some_and(|r| r.contains(x, y)) {
                    self.trigger_server_pings();
                    return true;
                }
                if self.hits.srv_back.is_some_and(|r| r.contains(x, y)) {
                    self.screen = Screen::Title;
                    return true;
                }
                true
            }
            Screen::Playing => {
                if self.hits.hud_pause.is_some_and(|r| r.contains(x, y)) {
                    self.screen = Screen::Paused;
                    self.active_touches.clear();
                    self.refresh_dpad_from_touches();
                    return true;
                }
                if self.hits.hud_fly.is_some_and(|r| r.contains(x, y)) {
                    self.fly_mode = !self.fly_mode;
                    return true;
                }
                if self.hits.dpad_sneak.is_some_and(|r| r.contains(x, y)) {
                    self.controls.sneak = !self.controls.sneak;
                    return true;
                }
                if self.hits.btn_break.is_some_and(|r| r.contains(x, y)) {
                    self.action_break();
                    return true;
                }
                if self.hits.btn_place.is_some_and(|r| r.contains(x, y)) {
                    self.action_place();
                    return true;
                }
                for (i, slot) in self.hits.hotbar.iter().enumerate() {
                    if slot.is_some_and(|r| r.contains(x, y)) {
                        self.selected_slot = i;
                        return true;
                    }
                }
                let on_dpad = self.hits.dpad_up.is_some_and(|r| r.contains(x, y))
                    || self.hits.dpad_down.is_some_and(|r| r.contains(x, y))
                    || self.hits.dpad_left.is_some_and(|r| r.contains(x, y))
                    || self.hits.dpad_right.is_some_and(|r| r.contains(x, y))
                    || self.hits.btn_jump.is_some_and(|r| r.contains(x, y));
                on_dpad
            }
        }
    }

    fn handle_touch(&mut self, touch: Touch) {
        let px = touch.location.x as f32;
        let py = touch.location.y as f32;
        match touch.phase {
            TouchPhase::Started => {
                self.active_touches.insert(touch.id, (px, py));
                let consumed = self.handle_tap_down(px, py);
                if self.screen == Screen::Playing {
                    self.refresh_dpad_from_touches();
                    if !consumed && self.look_finger.is_none() {
                        self.look_finger = Some((touch.id, (px, py)));
                    }
                }
            }
            TouchPhase::Moved => {
                self.active_touches.insert(touch.id, (px, py));
                if self.screen == Screen::Playing {
                    self.refresh_dpad_from_touches();
                    if let Some((id, prev)) = self.look_finger {
                        if id == touch.id {
                            let dx = px - prev.0;
                            let dy = py - prev.1;
                            self.camera.rotate(
                                dx * self.config.touch_sensitivity,
                                -dy * self.config.touch_sensitivity,
                            );
                            self.look_finger = Some((id, (px, py)));
                        }
                    }
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.active_touches.remove(&touch.id);
                if self.look_finger.map(|(id, _)| id) == Some(touch.id) {
                    self.look_finger = None;
                }
                if self.screen == Screen::Playing {
                    self.refresh_dpad_from_touches();
                }
            }
        }
    }

    fn build_ui(&mut self) {
        let w = self.window_size.0 as f32;
        let h = self.window_size.1 as f32;
        let s = (h / 240.0).clamp(1.6, 3.8);
        self.hud.clear(w, h);
        self.hits = ButtonHits::default();

        match self.screen {
            Screen::Title => {
                self.hud.rect(0.0, 0.0, w, h, [0.0, 0.0, 0.0, 0.35]);
                let cx = w * 0.5;
                self.hud.kairo_emblem(cx, h * 0.22, h * 0.24);
                self.hud.text_centered(cx, h * 0.38, "KAIRO CLIENT", s * 1.45, [1.0, 1.0, 1.0, 1.0]);
                self.hud.text_centered(
                    cx,
                    h * 0.38 + s * 13.0,
                    "BEDROCK EDITION  |  RUST ENGINE",
                    s * 0.72,
                    [0.82, 0.86, 0.92, 0.95],
                );

                let bw = (w * 0.36).clamp(220.0, 420.0);
                let bh = (h * 0.11).clamp(44.0, 76.0);
                let gap = bh * 0.26;
                let y0 = h * 0.54;

                let r_play = Rect { x: cx - bw * 0.5, y: y0, w: bw, h: bh };
                self.hud.button(r_play.x, r_play.y, r_play.w, r_play.h, "PLAY", s * 1.05, true);
                self.hits.title_play = Some(r_play);

                let r_srv = Rect { x: cx - bw * 0.5, y: y0 + bh + gap, w: bw, h: bh };
                self.hud.button(r_srv.x, r_srv.y, r_srv.w, r_srv.h, "SERVERS (RAKNET)", s * 0.88, false);
                self.hits.title_servers = Some(r_srv);

                let r_set = Rect { x: cx - bw * 0.5, y: y0 + (bh + gap) * 2.0, w: bw, h: bh };
                self.hud.button(r_set.x, r_set.y, r_set.w, r_set.h, "SETTINGS", s * 0.92, false);
                self.hits.title_settings = Some(r_set);

                self.hud.text(18.0, h - s * 10.0, "V0.3.0 M3  |  PURE RUST", s * 0.65, [0.9, 0.9, 0.9, 0.8]);
            }
            Screen::Paused => {
                self.hud.rect(0.0, 0.0, w, h, [0.0, 0.0, 0.0, 0.58]);
                let cx = w * 0.5;
                self.hud.text_centered(cx, h * 0.16, "GAME PAUSED", s * 1.25, [1.0, 1.0, 1.0, 1.0]);
                let bw = (w * 0.34).clamp(220.0, 400.0);
                let bh = (h * 0.105).clamp(42.0, 72.0);
                let gap = bh * 0.25;
                let y0 = h * 0.30;

                let items = [
                    ("RESUME", true),
                    ("SETTINGS", false),
                    ("RESPAWN", false),
                    ("MAIN MENU", false),
                ];
                for (i, (label, active)) in items.iter().enumerate() {
                    let r = Rect { x: cx - bw * 0.5, y: y0 + (bh + gap) * i as f32, w: bw, h: bh };
                    self.hud.button(r.x, r.y, r.w, r.h, label, s * 0.92, *active);
                    match i {
                        0 => self.hits.pause_resume = Some(r),
                        1 => self.hits.pause_settings = Some(r),
                        2 => self.hits.pause_respawn = Some(r),
                        _ => self.hits.pause_menu = Some(r),
                    }
                }
            }
            Screen::Settings => {
                self.hud.rect(0.0, 0.0, w, h, [0.04, 0.04, 0.06, 0.82]);
                let cx = w * 0.5;
                self.hud.text_centered(cx, h * 0.10, "SETTINGS", s * 1.2, [1.0, 1.0, 1.0, 1.0]);
                let bw = (w * 0.52).clamp(300.0, 620.0);
                let bh = (h * 0.088).clamp(34.0, 56.0);
                let gap = bh * 0.19;
                let y0 = h * 0.19;

                let preset_name = format!("PRESET: {:?}", self.config.preset).to_uppercase();
                let dist_name = format!("RENDER DISTANCE: {} CHUNKS", self.config.render_distance);
                let light_name = format!("SMOOTH LIGHTING: {}", if self.config.smooth_lighting { "ON" } else { "OFF" });
                let fog_name = format!("FOG: {}", if self.config.fog_enabled { "ON" } else { "OFF" });
                let fly_name = format!("FLY MODE: {}", if self.fly_mode { "ON" } else { "OFF" });
                let pack_name = format!("PACK: {}", self.pack_status);

                let rows = [preset_name, dist_name, light_name, fog_name, fly_name, pack_name, "BACK".to_string()];
                for (i, label) in rows.iter().enumerate() {
                    let r = Rect { x: cx - bw * 0.5, y: y0 + (bh + gap) * i as f32, w: bw, h: bh };
                    self.hud.button(r.x, r.y, r.w, r.h, label, s * 0.72, i == 6);
                    match i {
                        0 => self.hits.set_preset = Some(r),
                        1 => self.hits.set_dist = Some(r),
                        2 => self.hits.set_lighting = Some(r),
                        3 => self.hits.set_fog = Some(r),
                        4 => self.hits.set_fly = Some(r),
                        5 => self.hits.set_pack = Some(r),
                        _ => self.hits.set_back = Some(r),
                    }
                }
            }
            Screen::Servers => {
                self.hud.rect(0.0, 0.0, w, h, [0.04, 0.04, 0.06, 0.85]);
                let cx = w * 0.5;
                self.hud.text_centered(cx, h * 0.09, "BEDROCK SERVERS (RAKNET)", s * 1.05, [1.0, 1.0, 1.0, 1.0]);

                let panel_w = (w * 0.72).clamp(320.0, 820.0);
                let row_h = (h * 0.12).clamp(50.0, 84.0);
                let gap = row_h * 0.18;
                let y0 = h * 0.21;
                for (i, srv) in self.servers.iter().enumerate() {
                    let rx = cx - panel_w * 0.5;
                    let ry = y0 + (row_h + gap) * i as f32;
                    self.hud.rect(rx, ry, panel_w, row_h, [0.12, 0.12, 0.15, 0.92]);
                    self.hud.rect_outline(rx, ry, panel_w, row_h, 2.0, [0.45, 0.45, 0.52, 0.9]);
                    self.hud.text(rx + 16.0, ry + row_h * 0.18, srv.name, s * 0.78, [1.0, 1.0, 1.0, 1.0]);
                    self.hud.text(rx + 16.0, ry + row_h * 0.58, srv.addr, s * 0.58, [0.7, 0.78, 0.9, 1.0]);
                    let status_col = if srv.status.starts_with("ONLINE") {
                        [0.35, 0.95, 0.45, 1.0]
                    } else if srv.pinging {
                        [0.98, 0.88, 0.35, 1.0]
                    } else {
                        [0.85, 0.65, 0.65, 1.0]
                    };
                    let st_x = rx + panel_w - kairo_render::measure_text(&srv.status, s * 0.58) - 16.0;
                    self.hud.text(st_x, ry + row_h * 0.38, &srv.status, s * 0.58, status_col);
                }

                let bw = (w * 0.22).clamp(150.0, 260.0);
                let bh = (h * 0.095).clamp(40.0, 62.0);
                let by = h - bh - 24.0;
                let r_ping = Rect { x: cx - bw - 12.0, y: by, w: bw, h: bh };
                let r_back = Rect { x: cx + 12.0, y: by, w: bw, h: bh };
                self.hud.button(r_ping.x, r_ping.y, r_ping.w, r_ping.h, "PING ALL", s * 0.8, true);
                self.hud.button(r_back.x, r_back.y, r_back.w, r_back.h, "BACK", s * 0.8, false);
                self.hits.srv_ping_all = Some(r_ping);
                self.hits.srv_back = Some(r_back);
            }
            Screen::Playing => {
                // Center crosshair
                let cx = w * 0.5;
                let cy = h * 0.5;
                let arm = (h * 0.018).clamp(8.0, 16.0);
                let th = 2.0;
                self.hud.rect(cx - arm, cy - th * 0.5, arm * 2.0, th, [1.0, 1.0, 1.0, 0.88]);
                self.hud.rect(cx - th * 0.5, cy - arm, th, arm * 2.0, [1.0, 1.0, 1.0, 0.88]);

                // Top-left live telemetry pill
                let chunks = self.renderer.as_ref().map(|r| r.chunk_count()).unwrap_or(0);
                let fps_txt = format!("{} FPS | {:.0}MS | {} CHK", self.telemetry.fps.round() as i32, self.telemetry.frame_ms, chunks);
                let pos_txt = format!(
                    "XYZ {} {} {}",
                    self.player_pos.x.floor() as i32,
                    self.player_pos.y.floor() as i32,
                    self.player_pos.z.floor() as i32
                );
                let pill_w = (kairo_render::measure_text(&fps_txt, s * 0.62) + 20.0).max(160.0);
                self.hud.rect(14.0, 14.0, pill_w, s * 19.0, [0.0, 0.0, 0.0, 0.48]);
                self.hud.text(22.0, 20.0, &fps_txt, s * 0.62, [0.98, 0.98, 0.98, 1.0]);
                self.hud.text(22.0, 20.0 + s * 8.0, &pos_txt, s * 0.55, [0.80, 0.90, 1.0, 0.95]);

                // Top-right pause & fly toggle
                let top_btn = (h * 0.095).clamp(44.0, 70.0);
                let r_pause = Rect { x: w - top_btn - 14.0, y: 14.0, w: top_btn, h: top_btn };
                self.hud.button(r_pause.x, r_pause.y, r_pause.w, r_pause.h, "||", s * 0.85, false);
                self.hits.hud_pause = Some(r_pause);

                let r_fly = Rect { x: r_pause.x - top_btn * 1.45 - 10.0, y: 14.0, w: top_btn * 1.45, h: top_btn };
                self.hud.button(r_fly.x, r_fly.y, r_fly.w, r_fly.h, if self.fly_mode { "FLY:ON" } else { "FLY" }, s * 0.62, self.fly_mode);
                self.hits.hud_fly = Some(r_fly);

                // Bottom-left Bedrock D-pad
                let dsize = (h * 0.13).clamp(52.0, 92.0);
                let ox = 22.0;
                let oy = h - dsize * 3.0 - 22.0;
                let r_up = Rect { x: ox + dsize, y: oy, w: dsize, h: dsize };
                let r_down = Rect { x: ox + dsize, y: oy + dsize * 2.0, w: dsize, h: dsize };
                let r_left = Rect { x: ox, y: oy + dsize, w: dsize, h: dsize };
                let r_right = Rect { x: ox + dsize * 2.0, y: oy + dsize, w: dsize, h: dsize };
                let r_sneak = Rect { x: ox + dsize, y: oy + dsize, w: dsize, h: dsize };

                self.hud.button(r_up.x, r_up.y, r_up.w, r_up.h, "^", s * 0.9, self.controls.forward);
                self.hud.button(r_down.x, r_down.y, r_down.w, r_down.h, "V", s * 0.85, self.controls.back);
                self.hud.button(r_left.x, r_left.y, r_left.w, r_left.h, "<", s * 0.9, self.controls.left);
                self.hud.button(r_right.x, r_right.y, r_right.w, r_right.h, ">", s * 0.9, self.controls.right);
                self.hud.button(r_sneak.x, r_sneak.y, r_sneak.w, r_sneak.h, "SNK", s * 0.55, self.controls.sneak);
                self.hits.dpad_up = Some(r_up);
                self.hits.dpad_down = Some(r_down);
                self.hits.dpad_left = Some(r_left);
                self.hits.dpad_right = Some(r_right);
                self.hits.dpad_sneak = Some(r_sneak);

                // Bottom-right Action Buttons: Jump / Break / Place
                let asize = (h * 0.13).clamp(56.0, 96.0);
                let r_jmp = Rect { x: w - asize - 22.0, y: h - asize - 22.0, w: asize, h: asize };
                let r_brk = Rect { x: w - asize * 2.15 - 22.0, y: h - asize - 22.0, w: asize, h: asize };
                let r_plc = Rect { x: w - asize - 22.0, y: h - asize * 2.15 - 22.0, w: asize, h: asize };
                self.hud.button(r_jmp.x, r_jmp.y, r_jmp.w, r_jmp.h, "JMP", s * 0.72, self.controls.jump_held);
                self.hud.button(r_brk.x, r_brk.y, r_brk.w, r_brk.h, "BRK", s * 0.72, false);
                self.hud.button(r_plc.x, r_plc.y, r_plc.w, r_plc.h, "PLC", s * 0.72, false);
                self.hits.btn_jump = Some(r_jmp);
                self.hits.btn_break = Some(r_brk);
                self.hits.btn_place = Some(r_plc);

                // Bottom-center 9-slot textured Hotbar
                let slot = (h * 0.105).clamp(40.0, 68.0);
                let hb_w = slot * 9.0;
                let hb_x = (w - hb_w) * 0.5;
                let hb_y = h - slot - 16.0;
                self.hud.rect(hb_x - 3.0, hb_y - 3.0, hb_w + 6.0, slot + 6.0, [0.06, 0.06, 0.08, 0.85]);
                for (i, block) in HOTBAR_BLOCKS.iter().enumerate() {
                    let sx = hb_x + i as f32 * slot;
                    let r = Rect { x: sx, y: hb_y, w: slot, h: slot };
                    self.hits.hotbar[i] = Some(r);
                    self.hud.rect(sx + 2.0, hb_y + 2.0, slot - 4.0, slot - 4.0, [0.16, 0.16, 0.18, 0.85]);
                    let pad = slot * 0.16;
                    self.hud.atlas_icon(sx + pad, hb_y + pad, slot - pad * 2.0, slot - pad * 2.0, block.atlas_tile(Face::PosZ));
                    if i == self.selected_slot {
                        self.hud.rect_outline(sx, hb_y, slot, slot, 3.0, [1.0, 1.0, 1.0, 1.0]);
                    }
                }
            }
        }
    }

    fn update_and_render(&mut self) {
        let now = Instant::now();
        let dt = (now - self.last_frame).as_secs_f32().clamp(0.001, 0.1);
        self.last_frame = now;
        self.elapsed_secs += dt;

        self.poll_server_pings();

        match self.screen {
            Screen::Playing => self.update_player_physics(dt),
            Screen::Title | Screen::Servers | Screen::Settings => {
                // Live gently orbiting background camera over the terrain.
                let angle = self.elapsed_secs * 0.18;
                let r = 20.0;
                self.camera.position = Vec3::new(angle.cos() * r, 58.0, angle.sin() * r);
                self.camera.yaw = angle + std::f32::consts::PI;
                self.camera.pitch = -0.32;
            }
            Screen::Paused => {}
        }

        self.sync_chunks();
        let target = if self.screen == Screen::Playing {
            raycast_block(&self.world, self.camera.position, self.camera.forward(), 6.0).map(|h| h.block)
        } else {
            None
        };

        self.build_ui();

        if let Some(renderer) = self.renderer.as_mut() {
            match renderer.render(&self.camera, &self.config, self.elapsed_secs, target, &self.hud) {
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
        self.reload_user_pack();
        self.sync_chunks();
        log::info!("Kairo Client M3 resumed ({}x{})", self.window_size.0, self.window_size.1);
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
            WindowEvent::RedrawRequested => self.update_and_render(),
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
    log::info!("Starting Kairo Client M2 (Rust Bedrock Engine)...");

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
