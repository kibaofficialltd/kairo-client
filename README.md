<p align="center">
  <img src="assets/icon/kairo_logo_512.png" width="160" alt="Kairo Client Logo" />
</p>

<h1 align="center">Kairo Client</h1>

<p align="center">
  <strong>Clean-room Minecraft: Bedrock Edition client written from scratch in Rust.</strong><br/>
  Pure Bedrock • Zero Java Edition • Vulkan &amp; GLES3 • Built for smooth FPS on low-end Android devices
</p>

## Architecture

| Crate | Purpose |
| :--- | :--- |
| `kairo-core` | Block IDs, low-end quality presets (`UltraLow` / `LowEndSmooth` / `Balanced` / `High`), telemetry |
| `kairo-raknet` | Clean-room RakNet UDP layer (Unconnected Ping/Pong MOTD parser, Open Connection 1/2) |
| `kairo-bedrock` | Bedrock wire framing (VarUInt32, ZigZag, zlib batch compression, `RequestNetworkSettings`) |
| `kairo-world` | Compact 64 KB/chunk storage, procedural Bedrock-style terrain, culled mesher + AO, DDA raycast |
| `kairo-render` | `wgpu` (Vulkan / GLES3 fallback) voxel renderer, WGSL fog shader, zero-copyright pixel-art atlas |
| `kairo-android` | Pure Rust `NativeActivity` entry point (`winit` 0.30 + touch controls + chunk streaming) |

## Controls (M1 Preview)

- **Left half drag**: Move (camera-relative)
- **Right half drag**: Look around
- **Quick tap (lower-right)**: Break block
- **Quick tap (upper-right)**: Place block

## Build via GitHub Actions

This repo builds the `arm64-v8a` APK automatically in `.github/workflows/android-apk.yml`:
1. Runs unit tests for `kairo-core`, `kairo-raknet`, `kairo-bedrock`, and `kairo-world`.
2. Compiles `libkairo_android.so` with `cargo-ndk` (`--release`, LTO thin, stripped symbols).
3. Packages `Kairo-Client-arm64-v8a.apk` with Gradle and uploads it as a build artifact.

## Roadmap

- [x] **M1**: Pure Rust workspace, Vulkan/GLES3 voxel engine, low-end presets, touch controls, Kairo logo & icons, GitHub Actions APK pipeline
- [ ] **M2**: Full RakNet reliable session state machine + Bedrock server login (`StartGame`, `LevelChunk`, movement, chat, block sync)
- [ ] **M3**: On-screen Bedrock HUD overlay (buttons, hotbar, crosshair, FPS/RAM pill, settings menu) + `.mcpack` texture importer
- [ ] **M4**: LevelDB `.mcworld` local world saving/loading + Xbox Live authentication for online servers
