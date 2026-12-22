//! Now Playing: crossfade disc art, title/up-next, seek bar, transport controls and the lyrics column.

use beatseam_viewmodel::{AppViewModel, CrossfadeArtModel, Icon, NowPlayingModel};
use gpui::{AnyElement, Entity, IntoElement, PathBuilder, Point, Role, WeakEntity, canvas, div, fill, point, prelude::*, px, size};

use crate::app_view::{BeatseamAppView, UiHost, button, click_action, icon_button};
use crate::slider::Slider;
use crate::theme::Palette;
use crate::widgets::*;

pub(crate) fn render_now_playing<H: UiHost + 'static>(
    now: &NowPlayingModel,
    _model: &AppViewModel,
    palette: &Palette,
    overlay: bool,
    weak: &WeakEntity<BeatseamAppView<H>>,
    seek_slider: &Entity<Slider>,
    volume_slider: &Entity<Slider>,
) -> AnyElement {
    let model = _model;
    let mut children: Vec<AnyElement> = Vec::new();

    // Header row.
    let mut header_children: Vec<AnyElement> = Vec::new();
    if let Some(back) = &now.back {
        header_children.push(icon_button(
            weak,
            "now-playing-back",
            &back.label,
            Icon::Back,
            Some(back.action.clone()),
            back.enabled,
            palette,
            20.0,
            None,
        ));
    }
    header_children.push(
        div()
            
            .flex_1()
            .min_w(px(0.0))
            .text_size(px(17.0))
            .line_height(px(22.0))
            .font_weight(gpui::FontWeight::SEMIBOLD)
            .truncate()
            .child(now.header_title)
            .into_any_element(),
    );
    header_children.push(super::header::render_header_actions(model, palette, weak));
    children.push(
        div()
            .w_full()
            .flex()
            .flex_row()
            .items_center()
            .gap(px(8.0))
            .px(px(16.0))
            .py(px(12.0))
            .children(header_children)
            .into_any_element(),
    );

    // Disc art.
    children.push(
        div()
            .w_full()
            .flex()
            .justify_center()
            .py(px(8.0))
            .child(render_crossfade_art(&now.art, palette))
            .into_any_element(),
    );

    // Title / up-next.
    let mut title_block = div()
        .w_full()
        .flex()
        .flex_col()
        .items_center()
        .gap(px(4.0))
        .px(px(24.0))
        .child(
            div()
                
                .text_center()
                .text_size(px(20.0))
                .line_height(px(26.0))
                .font_weight(gpui::FontWeight::BOLD)
                .truncate()
                .child(now.title.clone()),
        );
    if now.is_loading {
        title_block = title_block.child(caption_text("Loading...", palette.text_alpha(0.65)));
    }
    if let Some(next) = &now.up_next_title {
        title_block = title_block.child(caption_text(format!("Up next: {next}"), palette.text_alpha(0.6)));
    }
    children.push(title_block.into_any_element());

    // Seek bar + labels.
    children.push(
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .px(px(24.0))
            .pt(px(10.0))
            .child(seek_slider.clone())
            .child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .justify_between()
                    .text_size(px(12.0))
                    .text_color(palette.text_alpha(0.65))
                    .child(div().child(now.position_label.clone()))
                    .child(div().child(now.duration_label.clone())),
            )
            .into_any_element(),
    );

    // Transport controls.
    let controls = &now.controls;
    let mut transport: Vec<AnyElement> = Vec::new();
    transport.push(icon_button(
        weak,
        "toggle-shuffle",
        controls.shuffle_label,
        controls.shuffle_icon,
        Some(controls.toggle_shuffle.clone()),
        !controls.disabled,
        palette,
        22.0,
        Some(if controls.shuffle_enabled { palette.accent } else { palette.text_alpha(0.55) }),
    ));
    transport.push(icon_button(
        weak,
        "previous-track",
        &controls.previous.label,
        Icon::SkipPrevious,
        Some(controls.previous.action.clone()),
        controls.previous.enabled,
        palette,
        26.0,
        None,
    ));
    // Primary play/pause: accent circle.
    transport.push(
        div()
            .id("play-pause")
            .role(Role::Button)
            .aria_label(controls.play_pause.label.clone())
            .flex()
            .items_center()
            .justify_center()
            .size(px(58.0))
            .rounded_full()
            .bg(palette.accent)
            .cursor_pointer()
            .when(!controls.play_pause.enabled, |d| d.opacity(0.45))
            .when(controls.play_pause.enabled, |d| d.on_click(click_action(weak, controls.play_pause.action.clone())))
            .child(icon_element(
                if controls.play_pause.label == "Pause" { Icon::Pause } else { Icon::Play },
                palette.bg,
                28.0,
            ))
            .into_any_element(),
    );
    transport.push(icon_button(
        weak,
        "next-track",
        &controls.next.label,
        Icon::SkipNext,
        Some(controls.next.action.clone()),
        controls.next.enabled,
        palette,
        26.0,
        None,
    ));
    transport.push(icon_button(
        weak,
        "cycle-loop",
        controls.loop_label,
        controls.loop_icon,
        Some(controls.cycle_loop.clone()),
        !controls.disabled,
        palette,
        22.0,
        Some(if controls.loop_active { palette.accent } else { palette.text_alpha(0.55) }),
    ));
    let mut controls_row = div()
        .w_full()
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(10.0))
        .px(px(16.0))
        .pt(px(8.0))
        .children(transport);
    if controls.show_volume_button {
        controls_row = controls_row.child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(6.0))
                .w(px(150.0))
                .child(icon_element(controls.volume_icon, palette.text_alpha(0.75), 18.0))
                .child(volume_slider.clone()),
        );
    }
    children.push(controls_row.into_any_element());

    // Lyrics.
    if now.lyrics_enabled
        && let Some(lyrics) = &now.lyrics
    {
        children.push(render_lyrics(lyrics, palette, weak));
    }

    let _ = overlay;
    div()
        .id("now-playing-scroll")
        .w_full()
        .max_w(px(beatseam_viewmodel::tokens::spacing::MAX_CONTENT_WIDTH))
        .flex_1()
        .min_h(px(0.0))
        .overflow_y_scroll()
        .flex()
        .flex_col()
        .items_center()
        .pb(px(20.0))
        .children(children)
        .into_any_element()
}

fn render_crossfade_art(art: &CrossfadeArtModel, palette: &Palette) -> AnyElement {
    let disc_size = art.size;
    let angle = art.disc_angle_deg.to_radians();
    let tonearm_deg = art.tonearm_rotation_deg;
    let lifted = art.tonearm_lifted;
    let lift_px = if lifted { disc_size * art.tonearm_lift } else { 0.0 };
    let arm_len = disc_size * beatseam_viewmodel::TONEARM_ARM_LENGTH_FRACTION as f32;
    let accent = palette.accent;
    let groove_alpha = palette.text.alpha(0.10);
    let groove_diameters = art.groove_ring_diameters.clone();
    let disc = canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            paint_disc(bounds, window, angle, tonearm_deg, lift_px, arm_len, accent, groove_alpha, groove_diameters);
        },
    )
    .size(px(disc_size));

    let label_size = disc_size * art.label_diameter_fraction;
    let mut layers: Vec<AnyElement> = vec![disc.into_any_element()];
    // Current art on the label (circular). Does not rotate with the disc - the wedge pattern under it shows the spin.
    if let Some(uri) = &art.current_art_uri {
        layers.push(
            div()
                .absolute()
                .left(px((disc_size - label_size) / 2.0))
                .top(px((disc_size - label_size) / 2.0))
                .child(cover_art(Some(uri), label_size, true, palette))
                .into_any_element(),
        );
    }
    if let Some(uri) = &art.next_art_uri
        && art.next_gain > 0.01
    {
        layers.push(
            div()
                .absolute()
                .left(px((disc_size - label_size) / 2.0))
                .top(px((disc_size - label_size) / 2.0))
                .opacity(art.next_gain.clamp(0.0, 1.0))
                .child(cover_art(Some(uri), label_size, true, palette))
                .into_any_element(),
        );
    }
    div()
        .relative()
        .size(px(disc_size))
        .flex_none()
        .id("crossfade-disc")
        .role(Role::Image)
        .aria_label(if art.crossfading { "Record crossfading" } else { "Record" })
        .children(layers)
        .into_any_element()
}

#[allow(clippy::too_many_arguments)]
fn paint_disc(
    bounds: gpui::Bounds<gpui::Pixels>,
    window: &mut gpui::Window,
    angle: f32,
    tonearm_deg: f32,
    lift_px: f32,
    arm_len: f32,
    accent: gpui::Rgba,
    groove: gpui::Rgba,
    groove_diameters: Vec<f32>,
) {
    let c = bounds.center();
    let r = f32::from(bounds.size.width.min(bounds.size.height)) / 2.0;
    // Vinyl body: rotating wedge fan so the spin is visible.
    for i in 0..24 {
        let a0 = angle + i as f32 * std::f32::consts::TAU / 24.0;
        let a1 = a0 + std::f32::consts::TAU / 24.0;
        let mut pb = PathBuilder::fill();
        pb.move_to(c);
        pb.line_to(point(c.x + px(r * a0.cos()), c.y + px(r * a0.sin())));
        pb.line_to(point(c.x + px(r * a1.cos()), c.y + px(r * a1.sin())));
        pb.close();
        if let Ok(path) = pb.build() {
            let shade = if i % 2 == 0 { gpui::rgb(0x111111) } else { gpui::rgb(0x1c1c1c) };
            window.paint_path(path, shade);
        }
    }
    // Groove rings.
    for diameter in groove_diameters {
        let gr = r * diameter;
        let mut pb = PathBuilder::stroke(px(1.0));
        let segments = 48;
        for i in 0..=segments {
            let a = i as f32 * std::f32::consts::TAU / segments as f32;
            let p = point(c.x + px(gr * a.cos()), c.y + px(gr * a.sin()));
            if i == 0 { pb.move_to(p); } else { pb.line_to(p); }
        }
        pb.close();
        if let Ok(path) = pb.build() {
            window.paint_path(path, groove);
        }
    }
    // Label.
    let label_r = r * 0.5;
    paint_circle(window, c, label_r, accent);
    // Spindle hole.
    paint_circle(window, c, r * 0.09, gpui::rgb(0x000000));
    // Tonearm: pivot at top-right, arm extends left rotated by tonearm_deg (negative sweeps down/inward).
    let pivot = point(bounds.origin.x + bounds.size.width - px(8.0), bounds.origin.y + px(8.0) - px(lift_px));
    let phi = std::f32::consts::PI + tonearm_deg.to_radians();
    let tip = point(pivot.x + px(arm_len * phi.cos()), pivot.y + px(arm_len * phi.sin()));
    let mut pb = PathBuilder::stroke(px(3.0));
    pb.move_to(pivot);
    pb.line_to(tip);
    if let Ok(path) = pb.build() {
        window.paint_path(path, gpui::rgb(0x374151));
    }
    paint_circle(window, pivot, 3.5, gpui::rgb(0x1f2937));
    paint_circle(window, tip, 2.5, gpui::rgb(0x111827));
}

fn paint_circle(window: &mut gpui::Window, center: Point<gpui::Pixels>, radius: f32, color: gpui::Rgba) {
    let mut pb = PathBuilder::fill();
    let segments = 48;
    for i in 0..=segments {
        let a = i as f32 * std::f32::consts::TAU / segments as f32;
        let p = point(center.x + px(radius * a.cos()), center.y + px(radius * a.sin()));
        if i == 0 { pb.move_to(p); } else { pb.line_to(p); }
    }
    pb.close();
    if let Ok(path) = pb.build() {
        window.paint_path(path, color);
    }
    let _ = fill(gpui::Bounds::centered_at(center, size(px(radius * 2.0), px(radius * 2.0))), color);
}

fn render_lyrics<H: UiHost + 'static>(
    lyrics: &beatseam_viewmodel::LyricsModel,
    palette: &Palette,
    weak: &WeakEntity<BeatseamAppView<H>>,
) -> AnyElement {
    let mut children: Vec<AnyElement> = Vec::new();
    if let Some(error) = &lyrics.error {
        children.push(body_text(error.clone(), palette.error));
    }
    if lyrics.loading {
        children.push(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap(px(8.0))
                .text_color(palette.text_alpha(0.65))
                .child(icon_element(Icon::ProgressClock, palette.text_alpha(0.65), 16.0))
                .child("Loading lyrics...")
                .into_any_element(),
        );
    } else if !lyrics.available {
        if let Some(placeholder) = lyrics.placeholder {
            children.push(div().text_color(palette.text_alpha(0.6)).child(placeholder).into_any_element());
        }
        if let Some(link) = &lyrics.link_control {
            children.push(
                div()
                    .flex()
                    .justify_center()
                    .child(button(weak, "link-lyrics", &link.label, link.icon, Some(link.action.clone()), link.enabled, palette, false))
                    .into_any_element(),
            );
        }
    } else {
        for line in &lyrics.lines {
            let mut line_el = div()
                .id(format!("lyric-line-{}", line.index))
                .role(Role::Button)
                .aria_label(line.text.clone())
                .w_full()
                .flex()
                .flex_col()
                .px(px(10.0))
                .py(px(6.0))
                .rounded(px(6.0))
                .when(line.is_current, |d| d.bg(palette.accent.alpha(0.16)))
                .child(
                    div()
                        .text_size(px(17.0))
                        .line_height(px(26.0))
                        .font_weight(if line.is_current { gpui::FontWeight::SEMIBOLD } else { gpui::FontWeight::NORMAL })
                        .text_color(palette.text.alpha(line.opacity))
                        .child(if line.text.is_empty() { "♪".to_owned() } else { line.text.clone() }),
                );
            if let Some(translation) = &line.translation {
                let opacity = line.translation_opacity.unwrap_or(line.opacity * 0.75);
                line_el = line_el.child(
                    div()
                        .text_size(px(13.0))
                        .line_height(px(18.0))
                        .text_color(palette.text.alpha(opacity))
                        .child(translation.clone()),
                );
            }
            if let Some(action) = &line.seek_action {
                line_el = line_el.cursor_pointer().on_click(click_action(weak, action.clone()));
            }
            children.push(line_el.into_any_element());
        }
    }
    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(2.0))
        .px(px(24.0))
        .pt(px(14.0))
        .id("lyrics-list")
        .role(Role::List)
        .aria_label("Lyrics")
        .children(children)
        .into_any_element()
}
