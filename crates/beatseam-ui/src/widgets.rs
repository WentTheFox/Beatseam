//! Small GPUI helpers shared by the view modules: icon rendering, cover art from `data:` URIs,
//! buttons, sliders and text helpers.

use std::sync::Arc;

use beatseam_viewmodel::Icon;
use gpui::{AnyElement, Image, ImageFormat, IntoElement, ObjectFit, Rgba, SharedString, div, img, px, svg};
use gpui::prelude::*;

use crate::icons;
use crate::theme::Palette;

pub fn icon_element(icon: Icon, color: Rgba, size: f32) -> AnyElement {
    let hex = rgba_to_hex(color);
    let bytes = icons::svg_bytes(icon, &hex, size);
    div()
        .size(px(size))
        .flex_none()
        // GPUI draws an SVG as a mask in the element's own text colour (the fill inside it is ignored), and not at all
        // without one.
        .child(svg().data(&bytes).size_full().text_color(color))
        .into_any_element()
}

pub fn rgba_to_hex(color: Rgba) -> String {
    let r = (color.r.clamp(0.0, 1.0) * 255.0).round() as u8;
    let g = (color.g.clamp(0.0, 1.0) * 255.0).round() as u8;
    let b = (color.b.clamp(0.0, 1.0) * 255.0).round() as u8;
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Decodes a `data:<mime>;base64,<payload>` URI to GPUI image bytes.
fn decode_data_uri(uri: &str) -> Option<(ImageFormat, Vec<u8>)> {
    let rest = uri.strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    let mime = meta.split(';').next().unwrap_or("");
    let format = match mime {
        "image/svg+xml" => ImageFormat::Svg,
        "image/png" => ImageFormat::Png,
        "image/jpeg" | "image/jpg" => ImageFormat::Jpeg,
        "image/webp" => ImageFormat::Webp,
        "image/gif" => ImageFormat::Gif,
        "image/bmp" => ImageFormat::Bmp,
        _ => return None,
    };
    let bytes = if meta.contains(";base64") { decode_base64(payload)? } else { payload.as_bytes().to_vec() };
    Some((format, bytes))
}

fn decode_base64(input: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len() * 3 / 4);
    let mut buf: u32 = 0;
    let mut bits = 0u32;
    for byte in input.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' | b' ' | b'\t' => continue,
            _ => return None,
        };
        buf = (buf << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buf >> bits) as u8);
            buf &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// Renders cover art: a circular or rounded image when the URI is a decodable data URI, otherwise a neutral placeholder.
pub fn cover_art(uri: Option<&str>, size: f32, round: bool, palette: &Palette) -> AnyElement {
    let image = uri.and_then(|uri| {
        let uri = if uri.starts_with("data:") { uri.to_owned() } else { return None };
        decode_data_uri(&uri).map(|(format, bytes)| Arc::new(Image::from_bytes(format, bytes)))
    });
    let base = match image {
        Some(image) => img(image)
            .w(px(size))
            .h(px(size))
            .object_fit(ObjectFit::Cover)
            .into_any_element(),
        None => div()
            .size(px(size))
            .flex()
            .items_center()
            .justify_center()
            .bg(palette.surface_strong)
            .child(icon_element(Icon::MusicNote, palette.text_alpha(0.45), size * 0.45))
            .into_any_element(),
    };
    if round {
        div().size(px(size)).rounded_full().overflow_hidden().flex().flex_none().child(base).into_any_element()
    } else {
        div().size(px(size)).rounded(px(4.0)).overflow_hidden().flex().flex_none().child(base).into_any_element()
    }
}

pub fn text_style(size: f32, line_height: f32, weight: gpui::FontWeight, color: Rgba) -> impl FnOnce(gpui::Div) -> gpui::Div {
    move |d| d.text_size(px(size)).line_height(px(line_height)).font_weight(weight).text_color(color)
}

pub fn section_title(s: impl Into<SharedString>, palette: &Palette) -> AnyElement {
    div()
        .text_size(px(beatseam_viewmodel::tokens::font::SM))
        .line_height(px(beatseam_viewmodel::tokens::line_height::SMALL))
        .font_weight(gpui::FontWeight::SEMIBOLD)
        .text_color(palette.text_alpha(0.6))
        .child(s.into())
        .into_any_element()
}

pub fn body_text(s: impl Into<SharedString>, color: Rgba) -> AnyElement {
    div()
        .text_size(px(beatseam_viewmodel::tokens::font::BODY))
        .line_height(px(beatseam_viewmodel::tokens::line_height::BODY))
        .text_color(color)
        .child(s.into())
        .into_any_element()
}

pub fn caption_text(s: impl Into<SharedString>, color: Rgba) -> AnyElement {
    div().text_size(px(12.0)).line_height(px(16.0)).text_color(color).child(s.into()).into_any_element()
}

pub fn full_div() -> gpui::Div {
    div().w_full()
}

pub fn top_bar_divider(palette: &Palette) -> AnyElement {
    div().w_full().h(px(1.0)).bg(palette.border).into_any_element()
}

#[allow(dead_code)]
pub fn spacer() -> AnyElement {
    div().flex_1().into_any_element()
}
