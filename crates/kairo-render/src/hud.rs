//! Lightweight batched 2D UI builder for Kairo Client (menus, HUD, D-pad, hotbar, pixel text).

use bytemuck::{Pod, Zeroable};

use crate::atlas::TILES_PER_ROW;
use crate::font::{glyph, measure_text, GLYPH_H, GLYPH_W};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct HudVertex {
    pub ndc: [f32; 2],
    pub uv: [f32; 2],
    pub color: [f32; 4],
    pub mode: f32, // 0 = solid, 1 = atlas textured
}

/// Immediate-mode screen-space UI batch (top-left origin in pixels).
pub struct HudBatch {
    pub vertices: Vec<HudVertex>,
    pub indices: Vec<u32>,
    width: f32,
    height: f32,
}

impl HudBatch {
    pub fn new(width: f32, height: f32) -> Self {
        Self {
            vertices: Vec::with_capacity(2048),
            indices: Vec::with_capacity(3072),
            width: width.max(1.0),
            height: height.max(1.0),
        }
    }

    pub fn clear(&mut self, width: f32, height: f32) {
        self.vertices.clear();
        self.indices.clear();
        self.width = width.max(1.0);
        self.height = height.max(1.0);
    }

    #[inline]
    fn to_ndc(&self, x: f32, y: f32) -> [f32; 2] {
        [
            (x / self.width) * 2.0 - 1.0,
            1.0 - (y / self.height) * 2.0,
        ]
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, color: [f32; 4]) {
        let base = self.vertices.len() as u32;
        let p0 = self.to_ndc(x, y);
        let p1 = self.to_ndc(x + w, y);
        let p2 = self.to_ndc(x + w, y + h);
        let p3 = self.to_ndc(x, y + h);
        self.vertices.extend_from_slice(&[
            HudVertex { ndc: p0, uv: [0.0, 0.0], color, mode: 0.0 },
            HudVertex { ndc: p1, uv: [1.0, 0.0], color, mode: 0.0 },
            HudVertex { ndc: p2, uv: [1.0, 1.0], color, mode: 0.0 },
            HudVertex { ndc: p3, uv: [0.0, 1.0], color, mode: 0.0 },
        ]);
        self.indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
    }

    pub fn rect_outline(&mut self, x: f32, y: f32, w: f32, h: f32, t: f32, color: [f32; 4]) {
        self.rect(x, y, w, t, color);
        self.rect(x, y + h - t, w, t, color);
        self.rect(x, y + t, t, (h - t * 2.0).max(0.0), color);
        self.rect(x + w - t, y + t, t, (h - t * 2.0).max(0.0), color);
    }

    /// Draws a crisp Bedrock-style beveled button with centered label.
    pub fn button(&mut self, x: f32, y: f32, w: f32, h: f32, label: &str, scale: f32, active: bool) {
        let bg = if active {
            [0.24, 0.54, 0.24, 0.92]
        } else {
            [0.14, 0.14, 0.16, 0.88]
        };
        let border = if active {
            [0.52, 0.88, 0.52, 1.0]
        } else {
            [0.82, 0.82, 0.86, 0.88]
        };
        // Shadow strip
        self.rect(x, y + 3.0, w, h, [0.0, 0.0, 0.0, 0.45]);
        self.rect(x, y, w, h, bg);
        self.rect_outline(x, y, w, h, 2.0, border);
        self.text_centered(x + w * 0.5, y + (h - 7.0 * scale) * 0.5, label, scale, [1.0, 1.0, 1.0, 1.0]);
    }

    /// Draws a tile from the 8x8 procedural block atlas (used for hotbar icons!).
    pub fn atlas_icon(&mut self, x: f32, y: f32, w: f32, h: f32, tile: u8) {
        let step = 1.0 / TILES_PER_ROW as f32;
        let pad = 0.0015;
        let u0 = ((tile as u32) % TILES_PER_ROW) as f32 * step + pad;
        let v0 = ((tile as u32) / TILES_PER_ROW) as f32 * step + pad;
        let u1 = u0 + step - pad * 2.0;
        let v1 = v0 + step - pad * 2.0;

        let base = self.vertices.len() as u32;
        let p0 = self.to_ndc(x, y);
        let p1 = self.to_ndc(x + w, y);
        let p2 = self.to_ndc(x + w, y + h);
        let p3 = self.to_ndc(x, y + h);
        let white = [1.0, 1.0, 1.0, 1.0];
        self.vertices.extend_from_slice(&[
            HudVertex { ndc: p0, uv: [u0, v0], color: white, mode: 1.0 },
            HudVertex { ndc: p1, uv: [u1, v0], color: white, mode: 1.0 },
            HudVertex { ndc: p2, uv: [u1, v1], color: white, mode: 1.0 },
            HudVertex { ndc: p3, uv: [u0, v1], color: white, mode: 1.0 },
        ]);
        self.indices.extend_from_slice(&[base, base + 2, base + 1, base, base + 3, base + 2]);
    }

    pub fn text(&mut self, mut x: f32, y: f32, text: &str, scale: f32, color: [f32; 4]) {
        let shadow = [0.0, 0.0, 0.0, color[3] * 0.72];
        for ch in text.chars() {
            let rows = glyph(ch);
            for (ry, row) in rows.iter().enumerate().take(GLYPH_H) {
                for rx in 0..GLYPH_W {
                    if (row >> (GLYPH_W - 1 - rx)) & 1 == 1 {
                        let px = x + rx as f32 * scale;
                        let py = y + ry as f32 * scale;
                        self.rect(px + scale * 0.45, py + scale * 0.45, scale, scale, shadow);
                        self.rect(px, py, scale, scale, color);
                    }
                }
            }
            x += 6.0 * scale;
        }
    }

    pub fn text_centered(&mut self, cx: f32, y: f32, text: &str, scale: f32, color: [f32; 4]) {
        let w = measure_text(text, scale);
        self.text(cx - w * 0.5, y, text, scale, color);
    }

    /// Draws the bold geometric Kairo "K" emblem in pure vector quads on the title screen.
    pub fn kairo_emblem(&mut self, cx: f32, cy: f32, size: f32) {
        let x = cx - size * 0.5;
        let y = cy - size * 0.5;
        self.rect(x, y, size, size, [0.04, 0.04, 0.05, 0.92]);
        self.rect_outline(x, y, size, size, 3.0, [1.0, 1.0, 1.0, 0.92]);
        let pad = size * 0.22;
        let bar = size * 0.14;
        let inner = size - pad * 2.0;
        // Left vertical stem
        self.rect(x + pad, y + pad, bar, inner, [1.0, 1.0, 1.0, 1.0]);
        // Upper diagonal steps
        for i in 0..5 {
            let t = i as f32 / 4.0;
            self.rect(
                x + pad + bar + inner * 0.08 + t * inner * 0.34,
                y + pad + inner * 0.42 - t * inner * 0.40,
                bar * 1.15,
                bar * 0.95,
                [1.0, 1.0, 1.0, 1.0],
            );
        }
        // Lower diagonal steps (soft silver accent matching Kairo logo)
        for i in 0..5 {
            let t = i as f32 / 4.0;
            self.rect(
                x + pad + bar + inner * 0.12 + t * inner * 0.32,
                y + pad + inner * 0.50 + t * inner * 0.34,
                bar * 1.05,
                bar * 0.92,
                [0.78, 0.78, 0.82, 1.0],
            );
        }
    }
}
