//! Design-token colour parsing for GPUI.

use gpui::{Rgba, rgb, rgba};

/// Parses `#rrggbb`, `rgb(r, g, b)` and `rgba(r, g, b, a)` into a GPUI colour. Unknown values fall back to
/// opaque black (matching the TS theme's invalid-colour behaviour closely enough for rendering).
pub fn color(value: &str) -> Rgba {
    let value = value.trim();
    if let Some(hex) = value.strip_prefix('#') {
        if hex.len() == 6
            && let (Ok(r), Ok(g), Ok(b)) = (
                u8::from_str_radix(&hex[0..2], 16),
                u8::from_str_radix(&hex[2..4], 16),
                u8::from_str_radix(&hex[4..6], 16),
            )
        {
            return rgb((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b));
        }
        return rgb(0);
    }
    if let Some(inner) = value.strip_prefix("rgba(").and_then(|v| v.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() == 4
            && let (Ok(r), Ok(g), Ok(b), Ok(a)) = (
                parts[0].parse::<u8>(),
                parts[1].parse::<u8>(),
                parts[2].parse::<u8>(),
                parts[3].parse::<f32>(),
            )
        {
            return rgba(color_with_alpha((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b), a));
        }
    }
    if let Some(inner) = value.strip_prefix("rgb(").and_then(|v| v.strip_suffix(')')) {
        let parts: Vec<&str> = inner.split(',').map(str::trim).collect();
        if parts.len() == 3
            && let (Ok(r), Ok(g), Ok(b)) = (parts[0].parse::<u8>(), parts[1].parse::<u8>(), parts[2].parse::<u8>())
        {
            return rgb((u32::from(r) << 16) | (u32::from(g) << 8) | u32::from(b));
        }
    }
    rgb(0)
}

fn color_with_alpha(rgb_value: u32, alpha: f32) -> u32 {
    let alpha = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    ((rgb_value & 0x00ff_ffff) << 8) | (alpha & 0xff)
}

/// Parses a hex colour and replaces its alpha.
pub fn alpha(value: &str, a: f32) -> Rgba {
    color(value).alpha(a)
}

/// Resolved palette used by the screens.
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg: Rgba,
    pub text: Rgba,
    pub subtle: Rgba,
    pub accent: Rgba,
    pub border: Rgba,
    pub surface: Rgba,
    pub surface_strong: Rgba,
    pub error: Rgba,
    pub muted_badge: Rgba,
}

impl Palette {
    pub fn from_colors(colors: beatseam_viewmodel::tokens::Colors) -> Self {
        Self {
            bg: color(colors.background),
            text: color(colors.text),
            subtle: color(colors.subtle_text),
            accent: color(colors.accent),
            border: alpha(colors.text, 0.16),
            surface: alpha(colors.text, 0.07),
            surface_strong: alpha(colors.text, 0.12),
            error: color(beatseam_viewmodel::tokens::ERROR),
            muted_badge: color(beatseam_viewmodel::tokens::MUTED_BADGE),
        }
    }

    pub fn accent_alpha(&self, a: f32) -> Rgba {
        self.accent.alpha(a)
    }

    pub fn text_alpha(&self, a: f32) -> Rgba {
        self.text.alpha(a)
    }
}
