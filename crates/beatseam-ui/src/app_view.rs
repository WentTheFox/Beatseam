//! The GPUI root view: owns a [`UiHost`] (real desktop app state or a fixture), renders the shared
//! [`beatseam_viewmodel::AppViewModel`] and maps interactions back to [`Action`]s.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use beatseam_viewmodel::{Action, AppViewModel, RawPlaylist, ScreenModel, ViewportTier};
use gpui::{
    App, AppContext, ClickEvent, Context, Entity, FocusHandle, Focusable, IntoElement, Render, Role, SharedString, WeakEntity, Window, div, prelude::*, px,
};

use crate::screens::*;
use crate::slider::Slider;
use crate::text_input::TextInput;
use crate::theme::Palette;
use crate::widgets::*;


pub use beatseam_viewmodel::UiHost;

pub struct BeatseamAppView<H: UiHost + 'static> {
    pub host: Rc<RefCell<H>>,
    pub search_input: Entity<TextInput>,
    pub server_address_input: Entity<TextInput>,
    pub seek_slider: Entity<Slider>,
    pub volume_slider: Entity<Slider>,
    pub crossfade_slider: Entity<Slider>,
    pub lyrics_menu_open: bool,
    pub reset_confirm_open: bool,
    dialog: Option<Dialog>,
    /// Takes the keyboard for a dialog without a text field, so Escape still reaches it.
    dialog_focus: FocusHandle,
    /// The dialog just opened, so its text field takes the keyboard on the next frame.
    focus_dialog: bool,
}

impl<H: UiHost + 'static> BeatseamAppView<H> {
    /// Creates the view and wires the shared text inputs + the periodic tick loop.
    pub fn create(host: H, cx: &mut App) -> Entity<Self> {
        let host = Rc::new(RefCell::new(host));
        let search_input = cx.new(|cx| TextInput::new("Search tracks.", cx).with_label("Search tracks"));
        let server_address_input = cx.new(|cx| TextInput::new("https://music.example.com", cx).with_label("Server address"));
        let seek_slider = cx.new(|cx| Slider::new("seek-slider", "Seek", 0.0, 0.0, 1.0, cx));
        let volume_slider = cx.new(|cx| Slider::new("volume-slider", "Volume", 0.25, 0.0, 1.0, cx));
        let crossfade_slider = cx.new(|cx| Slider::new("crossfade-slider", "Crossfade duration", 5.0, 0.0, 30.0, cx));
        let host_for_view = host.clone();
        let entity = cx.new(|cx| Self {
            dialog_focus: cx.focus_handle(),
            host: host_for_view,
            search_input,
            server_address_input,
            lyrics_menu_open: false,
            reset_confirm_open: false,
            dialog: None,
            focus_dialog: false,
            seek_slider,
            volume_slider,
            crossfade_slider,
        });
        entity.update(cx, |view, cx| {
            view.wire_inputs(cx);
            view.sync_inputs(cx);
            // Keep the UI live for asynchronous state changes (the host's local executor and timers).
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_millis(50)).await;
                    let result = this.update(cx, |view, cx| {
                        view.host.borrow_mut().pump();
                        view.poll_dialog(cx);
                        view.sync_inputs(cx);
                        cx.notify();
                    });
                    if result.is_err() {
                        break;
                    }
                }
            })
            .detach();
        });
        entity
    }

    fn wire_inputs(&mut self, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        self.search_input.update(cx, |input, _| {
            let weak = weak.clone();
            input.set_on_change(Rc::new(move |value, _window, cx| {
                let _ = weak.update(cx, |view, cx| {
                    view.host.borrow_mut().set_search_query(value.to_owned());
                    cx.notify();
                });
            }));
        });
        self.server_address_input.update(cx, |input, _| {
            let weak = weak.clone();
            input.set_on_change(Rc::new(move |value, _window, cx| {
                let _ = weak.update(cx, |view, cx| {
                    view.host.borrow_mut().set_server_address(value.to_owned());
                    cx.notify();
                });
            }));
        });
        let seek_weak = weak.clone();
        self.seek_slider.update(cx, |slider, _| {
            slider.set_on_change(Rc::new(move |value, cx| {
                let _ = seek_weak.update(cx, |view, cx| {
                    view.host.borrow_mut().dispatch(Action::SeekTo { position_seconds: value });
                    cx.notify();
                });
            }));
        });
        let volume_weak = weak.clone();
        self.volume_slider.update(cx, |slider, _| {
            slider.set_on_change(Rc::new(move |value, cx| {
                let _ = volume_weak.update(cx, |view, cx| {
                    view.host.borrow_mut().dispatch(Action::SetVolume { volume: value });
                    cx.notify();
                });
            }));
        });
        self.crossfade_slider.update(cx, |slider, _| {
            slider.set_on_change(Rc::new(move |value, cx| {
                let _ = weak.update(cx, |view, cx| {
                    view.host.borrow_mut().dispatch(Action::SetCrossfadeSeconds { seconds: value });
                    cx.notify();
                });
            }));
        });
    }

    pub(crate) fn sync_inputs(&mut self, cx: &mut Context<Self>) {
        let (query, address) = {
            let host = self.host.borrow();
            let model = host.model();
            (host.search_query(), model_server_address(&model))
        };
        let palette = Palette::from_colors(self.host.borrow().model().colors);
        self.search_input.update(cx, |input, cx| {
            input.set_value(&query, cx);
            input.set_colors(palette.text, palette.text_alpha(0.45), palette.accent);
        });
        if let Some(address) = address {
            self.server_address_input.update(cx, |input, cx| {
                input.set_value(&address, cx);
                input.set_colors(palette.text, palette.text_alpha(0.45), palette.accent);
            });
        }
        let (seek_value, seek_max, seek_enabled, volume_value, crossfade_value, crossfade_min, crossfade_max) = {
            let model = self.host.borrow().model();
            let now = model.now_playing.as_ref();
            (
                now.map_or(0.0, |n| n.position_seconds),
                now.map_or(1.0, |n| n.duration_seconds.max(1.0)),
                now.is_some_and(|n| n.seek_enabled),
                model.settings.as_ref().map_or_else(|| now.map_or(0.25, |n| n.controls.volume), |s| s.volume),
                model.settings.as_ref().map_or(5.0, |s| s.crossfade_seconds),
                model.settings.as_ref().map_or(0.0, |s| s.crossfade_min),
                model.settings.as_ref().map_or(30.0, |s| s.crossfade_max),
            )
        };
        let track_color = palette.text_alpha(0.25);
        self.seek_slider.update(cx, |slider, cx| {
            slider.set_range(0.0, seek_max, cx);
            slider.set_value(seek_value, cx);
            slider.set_enabled(seek_enabled, cx);
            slider.set_colors(palette.accent, track_color);
        });
        self.volume_slider.update(cx, |slider, cx| {
            slider.set_value(volume_value, cx);
            slider.set_colors(palette.accent, track_color);
        });
        self.crossfade_slider.update(cx, |slider, cx| {
            slider.set_range(crossfade_min, crossfade_max, cx);
            slider.set_value(crossfade_value, cx);
            slider.set_colors(palette.accent, track_color);
        });
    }

    fn prompt_folder(&mut self, cx: &mut Context<Self>, lyrics: bool) {
        let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(if lyrics { "Choose a lyrics folder".into() } else { "Choose a music folder".into() }),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |view, cx| {
                    if lyrics {
                        view.host.borrow_mut().add_lyrics_folder_path(path);
                    } else {
                        view.host.borrow_mut().add_folder_path(path);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn prompt_lyrics_file(&mut self, cx: &mut Context<Self>) {
        let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Choose a lyrics file".into()),
        });
        cx.spawn(async move |this, cx| {
            if let Ok(Ok(Some(paths))) = receiver.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = this.update(cx, |view, cx| {
                    view.host.borrow_mut().pick_lyrics_file_path(path);
                    cx.notify();
                });
            }
        })
        .detach();
    }

    fn open_dialog(&mut self, dialog: Dialog, cx: &mut Context<Self>) {
        self.dialog = Some(dialog);
        self.focus_dialog = true;
        cx.notify();
    }

    fn text_field(&self, label: &str, value: &str, multiline: bool, cx: &mut Context<Self>) -> Entity<TextInput> {
        let palette = Palette::from_colors(self.host.borrow().model().colors);
        cx.new(|cx| {
            let mut input = TextInput::new("", cx).with_label(label);
            if multiline {
                input = input.multiline();
            }
            input.set_value(value, cx);
            input.set_colors(palette.text, palette.text_alpha(0.45), palette.accent);
            input
        })
    }

    pub(crate) fn close_dialog(&mut self, cx: &mut Context<Self>) {
        self.dialog = None;
        cx.notify();
    }

    /// Escape, which must not throw away edits to a file.
    pub(crate) fn dismiss_dialog(&mut self, cx: &mut Context<Self>) {
        if let Some(Dialog::EditRaw { playlist, input, .. }) = &self.dialog
            && input.read(cx).value() != playlist.text
        {
            return;
        }
        self.close_dialog(cx);
    }

    pub(crate) fn confirm_dialog(&mut self, cx: &mut Context<Self>) {
        match &mut self.dialog {
            Some(Dialog::NewPlaylist(input)) => {
                let name = input.read(cx).value().to_owned();
                if name.trim().is_empty() {
                    return;
                }
                self.host.borrow_mut().create_user_playlist(name);
            }
            Some(Dialog::RenamePlaylist(input)) => {
                let name = input.read(cx).value().to_owned();
                if name.trim().is_empty() {
                    return;
                }
                self.host.borrow_mut().rename_playlist(name);
            }
            Some(Dialog::DeletePlaylist(_)) => self.host.borrow_mut().dispatch(Action::DeletePlaylist),
            // Stays open until the write has succeeded, so a failure loses nothing.
            Some(Dialog::EditRaw { playlist, input, saving, error }) => {
                if !*saving {
                    *saving = true;
                    *error = None;
                    let text = input.read(cx).value().to_owned();
                    self.host.borrow_mut().save_raw_playlist(RawPlaylist { text, ..playlist.clone() });
                }
                cx.notify();
                return;
            }
            None => {}
        }
        self.close_dialog(cx);
    }

    /// Opens the raw editor once its file has been read, and closes it once it has been written.
    fn poll_dialog(&mut self, cx: &mut Context<Self>) {
        let loaded = self.host.borrow_mut().take_raw_playlist();
        match loaded {
            Some(Ok(playlist)) => {
                let input = self.text_field("Playlist file", &playlist.text, true, cx);
                self.open_dialog(Dialog::EditRaw { playlist, input, saving: false, error: None }, cx);
            }
            Some(Err(message)) => self.host.borrow_mut().report_error("Edit raw playlist", &message),
            None => {}
        }
        let saved = self.host.borrow_mut().take_raw_save();
        match (saved, &mut self.dialog) {
            (Some(Ok(())), Some(Dialog::EditRaw { .. })) => self.close_dialog(cx),
            (Some(Err(message)), Some(Dialog::EditRaw { saving, error, .. })) => {
                *saving = false;
                *error = Some(message);
                cx.notify();
            }
            _ => {}
        }
    }

    pub fn act(&mut self, action: Action, cx: &mut Context<Self>) {
        // Actions the view itself can complete with platform services (the system browser, the file dialog)
        // never reach the host; everything else is dispatched as-is.
        match &action {
            Action::StartCreatePlaylist { .. } if self.host.borrow().user_playlists_active() => {
                let input = self.text_field("Playlist name", "", false, cx);
                self.open_dialog(Dialog::NewPlaylist(input), cx);
                return;
            }
            Action::RenamePlaylist | Action::DeletePlaylist => {
                let Some(name) = self.host.borrow().model().playlist.map(|p| p.title) else { return };
                let dialog = if action == Action::DeletePlaylist {
                    Dialog::DeletePlaylist(name)
                } else {
                    Dialog::RenamePlaylist(self.text_field("Playlist name", &name, false, cx))
                };
                self.open_dialog(dialog, cx);
                return;
            }
            Action::OpenUrl { url } | Action::OpenApprovalPage { url } | Action::CreateFirstAccount { url } => {
                cx.open_url(url);
                return;
            }
            Action::AddFolder => {
                self.prompt_folder(cx, false);
                return;
            }
            Action::AddLyricsFolder | Action::AddLyricsFolderScope => {
                self.prompt_folder(cx, true);
                return;
            }
            Action::OpenLyricsPicker => {
                self.prompt_lyrics_file(cx);
                return;
            }
            Action::StartCreatePlaylist { root_id } => {
                let root_id = root_id.clone();
                let receiver = cx.prompt_for_paths(gpui::PathPromptOptions {
                    files: false,
                    directories: true,
                    multiple: false,
                    prompt: Some("Choose a folder to make a playlist from".into()),
                });
                cx.spawn(async move |this, cx| {
                    if let Ok(Ok(Some(paths))) = receiver.await
                        && let Some(path) = paths.into_iter().next()
                    {
                        let _ = this.update(cx, |view, cx| {
                            view.host.borrow_mut().create_playlist_folder(root_id, path);
                            cx.notify();
                        });
                    }
                })
                .detach();
                return;
            }
            _ => {}
        }
        match &action {
            Action::CloseResetConfirm => {
                self.reset_confirm_open = false;
            }
            Action::ResetSettings => {
                if self.reset_confirm_open {
                    self.host.borrow_mut().dispatch(action.clone());
                    self.reset_confirm_open = false;
                } else {
                    self.reset_confirm_open = true;
                }
            }
            _ => {
                self.lyrics_menu_open = false;
                self.host.borrow_mut().dispatch(action.clone());
            }
        }
        if let Some(url) = self.host.borrow_mut().take_open_url() {
            cx.open_url(&url);
        }
        self.sync_inputs(cx);
        cx.notify();
    }

    pub fn toggle_notifications(&mut self, cx: &mut Context<Self>) {
        self.host.borrow_mut().toggle_notifications();
        cx.notify();
    }

    pub fn is_lyrics_sync_open(model: &AppViewModel) -> bool {
        model.lyrics_sync.is_some()
    }
}

fn model_server_address(model: &AppViewModel) -> Option<String> {
    model
        .onboarding
        .as_ref()
        .and_then(|o| o.sign_in.as_ref())
        .and_then(|s| s.address.clone())
        .or_else(|| model.server_screen.as_ref().and_then(|s| s.sign_in.as_ref()).and_then(|s| s.address.clone()))
}

pub(crate) fn click_action<H: UiHost + 'static>(
    weak: &WeakEntity<BeatseamAppView<H>>,
    action: Action,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let weak = weak.clone();
    move |_, _window, cx| {
        let _ = weak.update(cx, |view, cx| view.act(action.clone(), cx));
    }
}

pub(crate) fn click_bell<H: UiHost + 'static>(
    weak: &WeakEntity<BeatseamAppView<H>>,
) -> impl Fn(&ClickEvent, &mut Window, &mut App) + 'static {
    let weak = weak.clone();
    move |_, _window, cx| {
        let _ = weak.update(cx, |view, cx| view.toggle_notifications(cx));
    }
}

/// A small text or icon button (accessible `Button` role, disabled state dims and ignores clicks).
#[allow(clippy::too_many_arguments)]
pub(crate) fn button<H: UiHost + 'static>(
    weak: &WeakEntity<BeatseamAppView<H>>,
    id: impl Into<SharedString>,
    label: &str,
    icon: Option<beatseam_viewmodel::Icon>,
    action: Option<Action>,
    enabled: bool,
    palette: &Palette,
    accent: bool,
) -> gpui::AnyElement {
    let id: SharedString = id.into();
    let bg = if accent { palette.accent } else { palette.surface };
    let fg = if accent { palette.bg } else { palette.text };
    let mut el = div()
        .id(id)
        .role(Role::Button)
        .aria_label(label.to_owned())
        .flex()
        .flex_row()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .px(px(12.0))
        .py(px(8.0))
        .rounded(px(8.0))
        .bg(bg)
        .text_color(fg)
        .text_size(px(14.0))
        .line_height(px(20.0))
        .font_weight(gpui::FontWeight::MEDIUM)
        .when(!enabled, |d| d.opacity(0.45))
        .cursor_pointer();
    if let Some(icon) = icon {
        el = el.child(icon_element(icon, fg, 16.0));
    }
    el = el.child(label.to_owned());
    if let (Some(action), true) = (action, enabled) {
        el = el.on_click(click_action(weak, action));
    }
    el.into_any_element()
}

/// A borderless icon button.
#[allow(clippy::too_many_arguments)]
pub(crate) fn icon_button<H: UiHost + 'static>(
    weak: &WeakEntity<BeatseamAppView<H>>,
    id: impl Into<SharedString>,
    label: &str,
    icon: beatseam_viewmodel::Icon,
    action: Option<Action>,
    enabled: bool,
    palette: &Palette,
    size: f32,
    color: Option<gpui::Rgba>,
) -> gpui::AnyElement {
    let fg = color.unwrap_or(palette.text);
    let mut el = div()
        .id(id.into())
        .role(Role::Button)
        .aria_label(label.to_owned())
        .flex()
        .items_center()
        .justify_center()
        .size(px(size + 12.0))
        .rounded(px(8.0))
        .when(!enabled, |d| d.opacity(0.4))
        .when(enabled, |d| d.cursor_pointer())
        .child(icon_element(icon, fg, size));
    if let (Some(action), true) = (action, enabled) {
        el = el.on_click(click_action(weak, action));
    }
    el.into_any_element()
}

impl<H: UiHost + 'static> Render for BeatseamAppView<H> {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let viewport_width = f32::from(window.viewport_size().width);
        let model = {
            let mut host = self.host.borrow_mut();
            host.set_viewport_width(viewport_width);
            host.pump();
            host.model()
        };
        self.poll_dialog(cx);
        if self.focus_dialog {
            match &self.dialog {
                Some(Dialog::NewPlaylist(input) | Dialog::RenamePlaylist(input) | Dialog::EditRaw { input, .. }) => {
                    let handle = input.focus_handle(cx);
                    window.focus(&handle, cx);
                }
                Some(Dialog::DeletePlaylist(_)) => window.focus(&self.dialog_focus, cx),
                None => {}
            }
        }
        self.focus_dialog = false;
        request_frame_if_animating(&model, window);
        let palette = Palette::from_colors(model.colors);
        let weak = cx.entity().downgrade();

        if model.screen == ScreenModel::Restoring || model.screen == ScreenModel::Onboarding {
            return div()
                .id("beatseam-root")
                .role(Role::Application)
                .aria_label("Beatseam")
                .size_full()
                .flex()
                .flex_col()
                .bg(palette.bg)
                .text_color(palette.text)
                .font_family(beatseam_viewmodel::tokens::font_family::SANS)
                .text_size(px(beatseam_viewmodel::tokens::font::BODY))
                .line_height(px(beatseam_viewmodel::tokens::line_height::BODY))
                .when(model.screen == ScreenModel::Restoring, |d| {
                    d.child(render_restoring(&model, &palette))
                })
                .when(model.screen == ScreenModel::Onboarding, |d| {
                    d.child(render_onboarding(&model, &palette, &weak, &self.server_address_input))
                })
                .into_any_element();
        }

        let mut layers: Vec<gpui::AnyElement> = Vec::new();
        let mut main_children: Vec<gpui::AnyElement> = Vec::new();
        let mut main = div().size_full().flex().flex_col().bg(palette.bg).text_color(palette.text);

        // Content area (panes).
        let panes: Vec<gpui::AnyElement> = match model.layout.tier {
            ViewportTier::Wide => {
                let mut panes = Vec::new();
                panes.push(pane(&model, &palette, &self.search_input, PaneKind::Library, &weak, &self.seek_slider, &self.volume_slider));
                if let Some(playlist) = &model.playlist {
                    panes.push(pane(&model, &palette, &self.search_input, PaneKind::PlaylistPlaylist(playlist), &weak, &self.seek_slider, &self.volume_slider));
                } else {
                    panes.push(
                        div()
                            .flex_1()
                            .min_w(px(0.0))
                            .h_full()
                            .flex()
                            .justify_center()
                            .pt(px(24.0))
                            .border_l_1()
                            .border_color(palette.border)
                            .child(
                                div()
                                    .max_w(px(320.0))
                                    .text_center()
                                    .text_color(palette.text_alpha(0.6))
                                    .child(model.layout.playlist_placeholder.clone().unwrap_or_default()),
                            )
                            .into_any_element(),
                    );
                }
                panes.push(pane(&model, &palette, &self.search_input, PaneKind::NowPlaying, &weak, &self.seek_slider, &self.volume_slider));
                panes
            }
            ViewportTier::Medium => {
                let primary = if model.layout.show_playlist_pane {
                    PaneKind::PlaylistPlaylist(model.playlist.as_ref().unwrap_or_else(|| unreachable!()))
                } else {
                    PaneKind::Library
                };
                let mut panes = Vec::new();
                panes.push(pane(&model, &palette, &self.search_input, primary, &weak, &self.seek_slider, &self.volume_slider));
                if model.layout.show_now_playing_pane {
                    panes.push(pane(&model, &palette, &self.search_input, PaneKind::NowPlaying, &weak, &self.seek_slider, &self.volume_slider));
                }
                panes
            }
            ViewportTier::Narrow => {
                if model.layout.show_playlist_pane {
                    if let Some(playlist) = &model.playlist {
                        vec![pane(&model, &palette, &self.search_input, PaneKind::PlaylistPlaylist(playlist), &weak, &self.seek_slider, &self.volume_slider)]
                    } else {
                        Vec::new()
                    }
                } else {
                    vec![pane(&model, &palette, &self.search_input, PaneKind::Library, &weak, &self.seek_slider, &self.volume_slider)]
                }
            }
        };
        main_children.push(
            div().flex_1().min_h(px(0.0)).w_full().flex().flex_row().children(panes).into_any_element(),
        );
        main_children.push(render_mini_player(&model, &palette, &weak));
        main = main.children(main_children);
        layers.push(main.into_any_element());

        // Narrow-tier Now Playing overlay.
        if model.layout.tier == ViewportTier::Narrow
            && model.layout.show_now_playing_pane
            && let Some(now) = &model.now_playing
        {
            layers.push(
                div()
                    // Its own id keeps the ids inside it apart from the other layers'.
                    .id("layer-now-playing")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .occlude()
                    .bg(palette.bg)
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(render_now_playing(now, &model, &palette, true, &weak, &self.seek_slider, &self.volume_slider))
                    .into_any_element(),
            );
        }

        // Settings / server screen / lyric sync / notifications overlays.
        if let Some(settings) = &model.settings
            && model.server_screen.is_none()
        {
            layers.push(
                div()
                    // Its own id keeps the ids inside it apart from the other layers'.
                    .id("layer-settings")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .occlude()
                    .bg(palette.bg)
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(render_settings(settings, self.reset_confirm_open, &model, &palette, &weak, &self.crossfade_slider, &self.volume_slider))
                    .into_any_element(),
            );
        }
        if model.settings.is_some()
            && let Some(server) = &model.server_screen
        {
            layers.push(
                div()
                    // Its own id keeps the ids inside it apart from the other layers'.
                    .id("layer-server")
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .occlude()
                    .bg(palette.bg)
                    .flex()
                    .flex_col()
                    .items_center()
                    .child(render_server_screen(server, &model, &palette, &weak, &self.server_address_input))
                    .into_any_element(),
            );
        }
        if model.notifications_open {
            layers.push(render_notifications_panel(&model, &palette, &weak));
        }
        if let Some(sync) = &model.lyrics_sync {
            layers.push(render_lyrics_sync(sync, &model, &palette, &weak));
        }
        if self.lyrics_menu_open
            && let Some(menu) = &model.header.lyrics_menu
        {
            layers.push(render_lyrics_menu(menu, &model, &palette, &weak));
        }
        if let Some(dialog) = &self.dialog {
            layers.push(render_dialog(dialog, &palette, &weak, &self.dialog_focus));
        }

        div()
            .id("beatseam-root")
            .role(Role::Application)
            .aria_label("Beatseam")
            .relative()
            .size_full()
            .bg(palette.bg)
            .text_color(palette.text)
            .font_family(beatseam_viewmodel::tokens::font_family::SANS)
            .text_size(px(beatseam_viewmodel::tokens::font::BODY))
            .line_height(px(beatseam_viewmodel::tokens::line_height::BODY))
            .children(layers)
            .into_any_element()
    }
}

enum PaneKind<'a> {
    Library,
    PlaylistPlaylist(&'a beatseam_viewmodel::PlaylistScreenModel),
    NowPlaying,
}

fn pane<H: UiHost + 'static>(
    model: &AppViewModel,
    palette: &Palette,
    search_input: &Entity<TextInput>,
    kind: PaneKind<'_>,
    weak: &WeakEntity<BeatseamAppView<H>>,
    seek_slider: &Entity<Slider>,
    volume_slider: &Entity<Slider>,
) -> gpui::AnyElement {
    match kind {
        PaneKind::Library => div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .child(render_library_pane(model, palette, weak))
            .into_any_element(),
        PaneKind::PlaylistPlaylist(playlist) => div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .child(render_playlist_pane(playlist, model, palette, search_input, weak))
            .into_any_element(),
        PaneKind::NowPlaying => div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .flex_col()
            .items_center()
            .border_l_1()
            .border_color(palette.border)
            .child(
                model
                    .now_playing
                    .as_ref()
                    .map(|now| render_now_playing(now, model, palette, false, weak, seek_slider, volume_slider))
                    .unwrap_or_else(|| div().into_any_element()),
            )
            .into_any_element(),
    }
}

fn request_frame_if_animating(model: &AppViewModel, window: &mut Window) {
    let playing = model
        .now_playing
        .as_ref()
        .is_some_and(|n| n.art.current_turns_per_second > 0.0 || n.is_loading || n.art.crossfading);
    if playing {
        window.request_animation_frame();
    }
}
