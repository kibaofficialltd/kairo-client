//! Runtime Bedrock resource-pack loader (`.mcpack` / `.zip` / folder).
//!
//! Just like Horizon, Kairo Client never bundles Mojang's copyrighted assets.
//! Players import their own legal Bedrock `.mcpack` or extracted resource pack
//! on-device, and this crate builds the GPU block atlas dynamically.

use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};

use image::imageops::FilterType;
use image::GenericImageView;
use thiserror::Error;
use zip::ZipArchive;

pub const TILE_SIZE: u32 = 16;
pub const TILES_PER_ROW: u32 = 8;
pub const ATLAS_SIZE: u32 = TILE_SIZE * TILES_PER_ROW;

#[derive(Debug, Error)]
pub enum AssetError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("ZIP archive error: {0}")]
    Zip(#[from] zip::result::ZipError),
    #[error("Image decode error: {0}")]
    Image(#[from] image::ImageError),
}

/// Result of importing a user resource pack into the `8x8` GPU atlas.
pub struct LoadedPack {
    pub name: String,
    pub atlas_rgba: Vec<u8>,
    pub tiles_replaced: usize,
}

/// Mapping from Kairo atlas tile index -> candidate Bedrock resource-pack texture stems.
const TILE_MAPPINGS: &[(u8, &[&str])] = &[
    (1, &["textures/blocks/grass_carried", "textures/blocks/grass_top"]),
    (2, &["textures/blocks/dirt"]),
    (3, &["textures/blocks/grass_side_carried", "textures/blocks/grass_side"]),
    (4, &["textures/blocks/stone"]),
    (5, &["textures/blocks/cobblestone"]),
    (6, &["textures/blocks/sand"]),
    (7, &["textures/blocks/water_still", "textures/blocks/water_still_grey"]),
    (8, &["textures/blocks/log_oak"]),
    (9, &["textures/blocks/log_oak_top"]),
    (10, &["textures/blocks/leaves_oak_opaque", "textures/blocks/leaves_oak_carried", "textures/blocks/leaves_oak"]),
    (11, &["textures/blocks/planks_oak"]),
    (12, &["textures/blocks/glass"]),
    (13, &["textures/blocks/bedrock"]),
    (14, &["textures/blocks/snow"]),
    (15, &["textures/blocks/gravel"]),
    (16, &["textures/blocks/deepslate/deepslate", "textures/blocks/deepslate"]),
];

/// Overlays any matching `.png`/`.tga` block textures from a Bedrock `.mcpack` or `.zip`
/// onto `base_atlas_rgba` (must be `ATLAS_SIZE * ATLAS_SIZE * 4` bytes).
pub fn load_pack_from_zip(path: &Path, mut base_atlas_rgba: Vec<u8>) -> Result<LoadedPack, AssetError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;

    // Index all archive entries once for fast lookup regardless of nesting folder.
    let mut entries: Vec<(usize, String)> = Vec::with_capacity(archive.len());
    for i in 0..archive.len() {
        if let Ok(entry) = archive.by_index(i) {
            if !entry.is_dir() {
                entries.push((i, entry.name().replace('\\', "/").to_ascii_lowercase()));
            }
        }
    }

    let mut tiles_replaced = 0usize;
    for &(tile_idx, stems) in TILE_MAPPINGS {
        let found = find_matching_entry(&entries, stems);
        let Some(entry_idx) = found else {
            continue;
        };
        let mut entry = archive.by_index(entry_idx)?;
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes)?;

        if let Ok(img) = image::load_from_memory(&bytes) {
            let rgba = if img.dimensions() == (TILE_SIZE, TILE_SIZE) {
                img.to_rgba8()
            } else {
                // Animated strips (e.g. water_still) are tall; crop top square first.
                let (w, h) = img.dimensions();
                let cropped = if h > w {
                    img.crop_imm(0, 0, w, w)
                } else {
                    img
                };
                cropped
                    .resize_exact(TILE_SIZE, TILE_SIZE, FilterType::Nearest)
                    .to_rgba8()
            };
            blit_tile(&mut base_atlas_rgba, tile_idx, rgba.as_raw());
            tiles_replaced += 1;
        }
    }

    let name = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("pack")
        .to_string();

    log::info!("Kairo Assets: loaded '{name}' ({tiles_replaced} block tiles replaced)");
    Ok(LoadedPack {
        name,
        atlas_rgba: base_atlas_rgba,
        tiles_replaced,
    })
}

/// Scans standard Android user directories for the first `.mcpack` or `.zip` resource pack.
pub fn find_user_pack(search_dirs: &[PathBuf]) -> Option<PathBuf> {
    for dir in search_dirs {
        let Ok(read) = std::fs::read_dir(dir) else {
            continue;
        };
        let mut candidates: Vec<PathBuf> = read
            .filter_map(|e| e.ok().map(|x| x.path()))
            .filter(|p| {
                p.is_file()
                    && p.extension()
                        .and_then(|e| e.to_str())
                        .map(|e| matches!(e.to_ascii_lowercase().as_str(), "mcpack" | "zip"))
                        .unwrap_or(false)
            })
            .collect();
        candidates.sort();
        if let Some(first) = candidates.into_iter().next() {
            return Some(first);
        }
    }
    None
}

fn find_matching_entry(entries: &[(usize, String)], stems: &[&str]) -> Option<usize> {
    for stem in stems {
        for ext in [".png", ".tga"] {
            let suffix = format!("{stem}{ext}");
            if let Some((idx, _)) = entries.iter().find(|(_, name)| name.ends_with(&suffix)) {
                return Some(*idx);
            }
        }
    }
    None
}

fn blit_tile(atlas: &mut [u8], tile_idx: u8, tile_rgba: &[u8]) {
    let tx = (tile_idx as u32 % TILES_PER_ROW) * TILE_SIZE;
    let ty = (tile_idx as u32 / TILES_PER_ROW) * TILE_SIZE;
    for py in 0..TILE_SIZE {
        let src_row = (py * TILE_SIZE * 4) as usize;
        let dst_row = (((ty + py) * ATLAS_SIZE + tx) * 4) as usize;
        let len = (TILE_SIZE * 4) as usize;
        if dst_row + len <= atlas.len() && src_row + len <= tile_rgba.len() {
            atlas[dst_row..dst_row + len].copy_from_slice(&tile_rgba[src_row..src_row + len]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;

    #[test]
    fn blit_tile_writes_expected_pixel() {
        let mut atlas = vec![0u8; (ATLAS_SIZE * ATLAS_SIZE * 4) as usize];
        let tile = vec![42u8; (TILE_SIZE * TILE_SIZE * 4) as usize];
        blit_tile(&mut atlas, 1, &tile);
        let idx = (TILE_SIZE * 4) as usize; // tile (1, 0) top-left pixel
        assert_eq!(atlas[idx], 42);
    }

    #[test]
    fn zip_loader_replaces_matching_png() {
        let tmp = std::env::temp_dir().join("kairo_test_pack.mcpack");
        {
            let file = File::create(&tmp).unwrap();
            let mut zip = zip::ZipWriter::new(file);
            zip.start_file("textures/blocks/dirt.png", SimpleFileOptions::default())
                .unwrap();
            let img = image::RgbaImage::from_pixel(16, 16, image::Rgba([11, 22, 33, 255]));
            let mut png_bytes = Vec::new();
            image::DynamicImage::ImageRgba8(img)
                .write_to(&mut std::io::Cursor::new(&mut png_bytes), image::ImageFormat::Png)
                .unwrap();
            zip.write_all(&png_bytes).unwrap();
            zip.finish().unwrap();
        }
        let base = vec![0u8; (ATLAS_SIZE * ATLAS_SIZE * 4) as usize];
        let loaded = load_pack_from_zip(&tmp, base).unwrap();
        let _ = std::fs::remove_file(&tmp);
        assert_eq!(loaded.tiles_replaced, 1);
        let dirt_idx = (2 * TILE_SIZE * 4) as usize;
        assert_eq!(&loaded.atlas_rgba[dirt_idx..dirt_idx + 4], &[11, 22, 33, 255]);
    }
}
