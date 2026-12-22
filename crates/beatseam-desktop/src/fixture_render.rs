//! Headless parity render: every `beatseam-fixtures` entry through the real GPUI view to a PNG plus its
//! accessibility tree JSON. GPUI's headless renderer exists for Linux (wgpu) and macOS only at the pinned
//! revision, so on Windows this exits with guidance (run it on Linux/WSL, like the Phase 0 parity spike).
//!
//! ```text
//! cargo run --release -p beatseam-desktop --bin beatseam-fixture-render -- <out-dir>
//! ```

#[cfg(target_os = "linux")]
use beatseam_fixtures::{Fixture, catalog, fixture};
#[cfg(target_os = "linux")]
use beatseam_ui::{BeatseamAppView, UiHost};
#[cfg(target_os = "linux")]
use beatseam_viewmodel::{Action, AppViewModel};

#[cfg(target_os = "linux")]
struct FixtureHost {
    fixture: Fixture,
    search: String,
}

#[cfg(target_os = "linux")]
impl UiHost for FixtureHost {
    fn model(&self) -> AppViewModel {
        let mut model = self.fixture.view_model();
        let query = self.search.trim().to_lowercase();
        if !query.is_empty()
            && let Some(playlist) = &mut model.playlist
        {
            playlist.track_list.rows.retain(|row| {
                row.title.to_lowercase().contains(&query)
                    || row.subtitle.as_deref().is_some_and(|s| s.to_lowercase().contains(&query))
            });
        }
        model
    }

    fn dispatch(&mut self, _action: Action) {
        // Captures are static: dispatched actions are recorded by the interactive app, not re-applied here.
    }

    fn search_query(&self) -> String {
        self.search.clone()
    }

    fn set_search_query(&mut self, query: String) {
        self.search = query;
    }
}

#[cfg(target_os = "linux")]
fn main() {
    use std::borrow::Cow;
    use std::sync::Arc;

    use gpui::{HeadlessAppContext, PlatformTextSystem as _, px, size};
    use gpui_wgpu::CosmicTextSystem;

    let out_dir = std::env::args().nth(1).unwrap_or_else(|| "fixture-out".into());
    let out = std::path::Path::new(&out_dir);
    std::fs::create_dir_all(out).expect("create output dir");

    for descriptor in catalog() {
        let fixture = fixture(descriptor.kind, descriptor.tier);
        let viewport = fixture.viewport;
        let stem = format!("{:?}-{:?}", descriptor.kind, descriptor.tier).to_lowercase();

        let text_system = Arc::new(CosmicTextSystem::new_without_system_fonts("IBM Plex Sans"));
        text_system
            .add_fonts(vec![
                Cow::Borrowed(include_bytes!("../../beatseam-ui/assets/fonts/IBMPlexSans-Regular.ttf").as_slice()),
                Cow::Borrowed(include_bytes!("../../beatseam-ui/assets/fonts/IBMPlexSans-SemiBold.ttf").as_slice()),
            ])
            .expect("bundled fonts");
        let mut cx = HeadlessAppContext::with_platform(text_system, Arc::new(()), || {
            gpui_platform::current_headless_renderer()
        });
        let host = FixtureHost { fixture, search: String::new() };
        let window = cx
            .open_window(size(px(viewport.width), px(viewport.height)), |_, cx| {
                BeatseamAppView::create(host, cx)
            })
            .expect("open headless window");
        cx.run_until_parked();
        if let Ok(Some(tree)) = window.update(&mut cx, |_, window, _| window.debug_a11y_tree_json()) {
            let _ = std::fs::write(out.join(format!("{stem}.a11y.json")), tree);
        }
        let image = cx.capture_screenshot(window.into()).expect("capture screenshot");
        let path = out.join(format!("{stem}.png"));
        image.save(&path).expect("save png");
        eprintln!("wrote {}", path.display());
    }
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("GPUI's headless renderer is only wired for Linux and macOS at this revision; run this on Linux/WSL.");
    std::process::exit(2);
}
