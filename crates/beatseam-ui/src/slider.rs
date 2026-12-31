//! A horizontal slider (seek bar, volume, crossfade duration) with mouse drag, keyboard arrows and
//! accessible actions. Adapted from the Phase 0 Windows spike's slider.

use std::rc::Rc;

use gpui::{
    AccessibleAction, App, Bounds, Context, Entity, FocusHandle, Focusable, KeyBinding, MouseButton, MouseDownEvent, MouseMoveEvent, Orientation, Pixels, Rgba,
    Role, SharedString, Window, actions, canvas, div, prelude::*, px, relative,
};

actions!(slider, [SliderLeft, SliderRight, SliderHome, SliderEnd]);

pub fn bind_slider_keys(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("left", SliderLeft, Some("Slider")),
        KeyBinding::new("right", SliderRight, Some("Slider")),
        KeyBinding::new("home", SliderHome, Some("Slider")),
        KeyBinding::new("end", SliderEnd, Some("Slider")),
    ]);
}

pub type ChangeHandler = Rc<dyn Fn(f64, &mut App)>;

pub struct Slider {
    focus_handle: FocusHandle,
    id: SharedString,
    aria_label: SharedString,
    value: f64,
    min: f64,
    max: f64,
    enabled: bool,
    dragging: bool,
    bounds: Bounds<Pixels>,
    accent: Rgba,
    track: Rgba,
    on_change: Option<ChangeHandler>,
}

impl Slider {
    pub fn new(id: &str, label: &str, value: f64, min: f64, max: f64, cx: &mut Context<Self>) -> Self {
        Self {
            focus_handle: cx.focus_handle(),
            id: id.into(),
            aria_label: label.into(),
            value: value.clamp(min, max),
            min,
            max,
            enabled: true,
            dragging: false,
            bounds: Bounds::default(),
            accent: gpui::rgb(0x6181b8),
            track: gpui::rgb(0x888888),
            on_change: None,
        }
    }

    pub fn set_range(&mut self, min: f64, max: f64, cx: &mut Context<Self>) {
        if (min - self.min).abs() > f64::EPSILON || (max - self.max).abs() > f64::EPSILON {
            self.min = min;
            self.max = max;
            self.value = self.value.clamp(min, max);
            cx.notify();
        }
    }

    pub fn set_colors(&mut self, accent: Rgba, track: Rgba) {
        self.accent = accent;
        self.track = track;
    }

    pub fn set_enabled(&mut self, enabled: bool, cx: &mut Context<Self>) {
        if self.enabled != enabled {
            self.enabled = enabled;
            cx.notify();
        }
    }

    pub fn set_on_change(&mut self, handler: ChangeHandler) {
        self.on_change = Some(handler);
    }

    /// Sets the value without firing the change handler (used to mirror the model into the slider).
    pub fn set_value(&mut self, value: f64, cx: &mut Context<Self>) {
        let value = value.clamp(self.min, self.max);
        if (value - self.value).abs() > f64::EPSILON {
            self.value = value;
            cx.notify();
        }
    }

    pub fn value(&self) -> f64 {
        self.value
    }

    fn fraction(&self) -> f32 {
        if self.max > self.min { ((self.value - self.min) / (self.max - self.min)).clamp(0.0, 1.0) as f32 } else { 0.0 }
    }

    fn step(&self) -> f64 {
        ((self.max - self.min) / 100.0).max(0.01)
    }

    fn commit(&mut self, value: f64, cx: &mut Context<Self>) {
        let value = value.clamp(self.min, self.max);
        if (value - self.value).abs() <= f64::EPSILON {
            return;
        }
        self.value = value;
        if let Some(handler) = self.on_change.clone() {
            handler(value, cx);
        }
        cx.notify();
    }

    fn set_from_x(&mut self, x: Pixels, cx: &mut Context<Self>) {
        if !self.enabled {
            return;
        }
        let bounds = self.bounds;
        if bounds.size.width > px(0.) {
            let frac = ((x - bounds.origin.x) / bounds.size.width).clamp(0.0, 1.0) as f64;
            let value = self.min + frac * (self.max - self.min);
            self.commit(value, cx);
        }
    }

    fn nudge(&mut self, delta: f64, cx: &mut Context<Self>) {
        if self.enabled {
            let value = self.value + delta;
            self.commit(value, cx);
        }
    }
}

impl Render for Slider {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        let measure = this.clone();
        let (inc, dec) = (this.clone(), this.clone());
        let id = self.id.clone();
        let aria = self.aria_label.clone();
        let fraction = self.fraction();
        let enabled = self.enabled;
        div()
            .id(id)
            .focusable()
            .tab_stop(true)
            .role(Role::Slider)
            .aria_label(aria)
            .aria_orientation(Orientation::Horizontal)
            .aria_numeric_value(self.value)
            .aria_min_numeric_value(self.min)
            .aria_max_numeric_value(self.max)
            .aria_numeric_value_step(self.step())
            .track_focus(&self.focus_handle)
            .key_context("Slider")
            .when(!enabled, |d| d.opacity(0.45))
            .on_action(cx.listener(|s, _: &SliderLeft, _, cx| {
                let step = s.step();
                s.nudge(-step, cx)
            }))
            .on_action(cx.listener(|s, _: &SliderRight, _, cx| {
                let step = s.step();
                s.nudge(step, cx)
            }))
            .on_action(cx.listener(|s, _: &SliderHome, _, cx| {
                let min = s.min;
                s.commit(min, cx)
            }))
            .on_action(cx.listener(|s, _: &SliderEnd, _, cx| {
                let max = s.max;
                s.commit(max, cx)
            }))
            .on_a11y_action(AccessibleAction::Increment, move |_, _, cx| {
                inc.update(cx, |s, cx| {
                    let step = s.step();
                    s.nudge(step, cx);
                });
            })
            .on_a11y_action(AccessibleAction::Decrement, move |_, _, cx| {
                dec.update(cx, |s, cx| {
                    let step = s.step();
                    s.nudge(-step, cx);
                });
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, e: &MouseDownEvent, window, cx| {
                    if !s.enabled {
                        return;
                    }
                    s.dragging = true;
                    window.focus(&s.focus_handle, cx);
                    s.set_from_x(e.position.x, cx);
                }),
            )
            .on_mouse_move(cx.listener(|s, e: &MouseMoveEvent, _window, cx| {
                if s.dragging {
                    s.set_from_x(e.position.x, cx);
                }
            }))
            .on_mouse_up(MouseButton::Left, cx.listener(|s, _, _, _| s.dragging = false))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|s, _, _, _| s.dragging = false))
            .w_full()
            .h(px(24.0))
            .flex()
            .items_center()
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(px(4.0))
                    .rounded(px(2.0))
                    .bg(self.track)
                    .child(
                        canvas(
                            move |bounds, _, cx| {
                                measure.update(cx, |s, _| s.bounds = bounds);
                            },
                            |_, _, _, _| (),
                        )
                        .absolute()
                        .size_full(),
                    )
                    .child(div().h(px(4.0)).w(relative(fraction)).rounded(px(2.0)).bg(self.accent)),
            )
    }
}

impl Focusable for Slider {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

#[allow(dead_code)]
fn _entity(_: Entity<Slider>) {}
