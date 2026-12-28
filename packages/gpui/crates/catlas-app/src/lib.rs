#![cfg(target_arch = "wasm32")]
mod api;
mod context_menu;
mod display_name;
mod drafts;
mod editor;
mod input;
mod panels;
mod standalone;
mod ui;
mod view_url;

use catlas_api_client::User;
use catlas_bluemap::{BlueMapEvent, BlueMapProjection, BlueMapSource, BlueMapView};
use catlas_core::{Editor, Id, Kind, Point3D, Vertex};
use catlas_history::{self as history, HistoryHost};
use catlas_home::{self as home, HomeHost};
use catlas_inspector::{self as inspector, InspectorHost};
use catlas_map::{
    Camera, CircleMarker, LayerGroup, Map, MapEvent, Marker, Point, Polygon, Polyline, Projection,
    Shape, TileLayer,
};
use catlas_review::{self as review, ReviewHost};
use catlas_settings::{self as settings, SettingsHost};
use catlas_ui::icons;
use catlas_workspace::*;
use gpui::{App, Context, Window, WindowBackgroundAppearance, WindowOptions, prelude::*};
use std::borrow::Cow;
use wasm_bindgen::prelude::*;

fn browser_locale() -> String {
    js_sys::Reflect::get(&browser(), &"navigator".into())
        .ok()
        .and_then(|nav| js_sys::Reflect::get(&nav, &"language".into()).ok())
        .and_then(|lang| lang.as_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "ja".into())
}
fn page_url() -> web_sys::Url {
    web_sys::Url::new(&browser().location().href().unwrap()).unwrap()
}
#[derive(Clone, Copy)]
enum Target {
    Item(Id),
    Midpoint(Id, usize),
}
struct Coordinates {
    pos: Point,
    y: Option<f64>,
}
struct Catlas {
    shared: Workspace,
    coords: gpui::Entity<Coordinates>,
    input: Option<input::Input>,
    home: home::HomeState,
    inspector: inspector::InspectorState,
    review: review::ReviewState,
    bluemap_menu: Option<context_menu::BlueMapMenu>,
    world_json_bluemap: Option<BlueMapSource>,
    bluemap_status: Option<String>,
    drafts: drafts::Drafts,
    targets: Vec<Target>,
    drag_snap: Option<catlas_core::Snap>,
    settings: settings::SettingsState,
    config_generation: u64,
    username_setup_pending: bool,
    name_dialog: Option<display_name::NameDialog>,
    developer: bool,
    history: history::History,
    request_id: u64,
    show_sidebar: Option<bool>,
    resizing: bool,
    resuming: bool,
    load: Option<gpui::Task<()>>,
    url_update: Option<gpui::Task<()>>,
    pending_viewport: Option<catlas_core::Viewport>,
    copy_notice: Option<(&'static str, gpui::Task<()>)>,
}
fn slug_ok(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 64
        && s.split('-').all(|v| {
            !v.is_empty()
                && v.bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}
impl Catlas {
    pub(crate) fn resolved_bluemap(&self) -> Option<BlueMapSource> {
        if let Some(world) = self.shared.worlds.first()
            && let Some(raw_url) = world
                .bluemap_url
                .as_deref()
                .map(str::trim)
                .filter(|u| !u.is_empty())
        {
            let base_url = web_sys::Url::new_with_base(raw_url, &page_url().href())
                .ok()
                .filter(|u| matches!(u.protocol().as_str(), "http:" | "https:"))
                .map(|u| u.href())
                .unwrap_or_else(|| raw_url.to_owned());
            return Some(BlueMapSource::new(base_url, world.bluemap_map.clone()));
        }
        self.world_json_bluemap.clone()
    }

    pub(crate) fn sync_bluemap_source(&mut self, cx: &mut Context<Self>) {
        let source = self.resolved_bluemap();
        if source.is_none() && self.shared.view_mode.is_bluemap() {
            self.shared.view_mode = ViewMode::Tiles2D;
        }
        self.shared
            .bluemap
            .update(cx, |view, cx| view.set_source(source, cx));
    }

    pub(crate) fn set_view_mode(&mut self, mode: ViewMode, cx: &mut Context<Self>) {
        if self.shared.view_mode == mode {
            return;
        }
        if mode.is_bluemap() && self.resolved_bluemap().is_none() {
            return;
        }
        self.flush_inspector_drafts(cx);
        self.close_bluemap_menu(cx);
        match mode {
            ViewMode::BlueMap(projection) => {
                if self.shared.panel == Panel::History {
                    self.leave_history(cx);
                }
                if self.shared.editor.mode.is_some() {
                    self.shared.editor.set_mode(None);
                }
                self.shared.panel = Panel::Inspect;
                let cam2d =
                    (!self.shared.view_mode.is_bluemap()).then(|| self.shared.map.read(cx).camera);
                self.shared.bluemap.update(cx, |v, cx| {
                    if let Some(camera) = cam2d {
                        v.sync_from_2d(camera, cx);
                    }
                    v.set_projection(projection, cx);
                });
                self.shared.view_mode = mode;
                self.sync_bluemap_overlay(cx);
                self.viewport(cx);
            }
            ViewMode::Tiles2D => {
                let (center, zoom) = self
                    .shared
                    .bluemap
                    .read(cx)
                    .camera()
                    .to_2d_center_and_zoom(self.shared.camera.projection.reference_zoom);
                self.shared.view_mode = ViewMode::Tiles2D;
                self.coords.update(cx, |c, cx| {
                    c.y = None;
                    cx.notify();
                });
                self.shared
                    .map
                    .update(cx, |m, cx| m.set_view(center, zoom, cx));
                self.layers(cx);
            }
        }
        cx.notify();
    }

    fn refresh_tile_layer(&mut self, cx: &mut Context<Self>) {
        self.sync_bluemap_source(cx);
        self.fetch_layer(false, cx)
    }
    fn apply_layer(&mut self, layer: TileLayer, reload: bool, cx: &mut Context<Self>) {
        self.shared.map.update(cx, |m, cx| {
            m.set_tile_layer(layer, cx);
            if reload {
                m.reload_visible();
            }
        });
        if self.settings.open && self.settings.page == settings::SettingsPage::Cache {
            self.cache_action("stats", cx);
        }
    }
    fn fetch_layer(&mut self, reload: bool, cx: &mut Context<Self>) {
        self.config_generation += 1;
        let generation = self.config_generation;
        if !reload {
            self.world_json_bluemap = None;
            self.shared.map.update(cx, |m, cx| m.clear_tile_layer(cx));
            self.sync_bluemap_source(cx);
            if self.settings.open && self.settings.page == settings::SettingsPage::Cache {
                self.cache_action("stats", cx);
            }
        }
        let Some(url) = self
            .shared
            .worlds
            .first()
            .and_then(|w| w.config_url.clone())
        else {
            if !reload && self.resolved_bluemap().is_some() {
                self.set_view_mode(ViewMode::BlueMap(BlueMapProjection::Perspective), cx);
            }
            return;
        };
        let slug = self.shared.slug.clone();
        cx.spawn(async move |this, cx| {
            let result = api::load_world_config(&url, &slug).await;
            let _ = this.update(cx, |s, cx| {
                if generation != s.config_generation {
                    return;
                }
                match result {
                    Ok(loaded) => {
                        s.world_json_bluemap = loaded.bluemap;
                        s.sync_bluemap_source(cx);
                        if let Some(layer) = loaded.tiles {
                            s.apply_layer(layer, reload, cx);
                        } else if s.resolved_bluemap().is_some() {
                            s.set_view_mode(ViewMode::BlueMap(BlueMapProjection::Perspective), cx);
                        }
                        s.resuming = false;
                        s.remember_view(cx);
                    }
                    Err(e) => s.unavailable(format!("World config: {e}. Retry with refresh.")),
                }
                cx.notify()
            });
        })
        .detach();
    }
    fn new(
        window: &mut Window,
        cx: &mut Context<Self>,
        preferences: settings::Preferences,
    ) -> Self {
        let resuming = view_url::resume();
        let location = browser().location();
        let path = location.pathname().unwrap_or_default();
        let standalone = standalone::enabled();
        let slug = if standalone {
            page_url().search_params().get("world").unwrap_or_default()
        } else {
            path.strip_prefix("/worlds/")
                .filter(|s| slug_ok(s))
                .unwrap_or_default()
                .to_owned()
        };
        let projection = Projection::cartesian(17.);
        let tiles = TileLayer::new("").native_zoom_range(8..=17).tile_size(512);
        let map = cx.new(|_| {
            let map = Map::new(tiles, projection);
            if slug.is_empty() {
                return map;
            }
            let (center, zoom) = view_url::read();
            // World configs can lower the minimum zoom below the placeholder's 8.
            map.zoom_range(0.0..=22.0).center(center).zoom(zoom)
        });
        if !slug.is_empty() {
            view_url::listen(cx);
            if !standalone {
                drafts::listen(cx);
            }
        }
        let bluemap = cx.new(|cx| {
            let mut view = BlueMapView::new();
            view.set_render_distances(preferences.bluemap, cx);
            view.set_tile_grid(preferences.bluemap_grid, cx);
            view
        });
        map.update(cx, |m, cx| m.set_debug_grid(preferences.debug_grid, cx));
        map.update(cx, |m, cx| m.clear_tile_layer(cx));
        cx.subscribe(&map, |this, _, ev, cx| this.handle_map(*ev, cx))
            .detach();
        cx.subscribe_in(
            &bluemap,
            window,
            |this, _, ev: &BlueMapEvent, window, cx| this.handle_bluemap(ev.clone(), window, cx),
        )
        .detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut app = Self {
            shared: Workspace {
                focus,
                locale: browser_locale(),
                slug,
                view_mode: ViewMode::Tiles2D,
                map,
                bluemap,
                window_transparent: false,
                editor: Editor::default(),
                cursor: None,
                camera: Camera::new(projection),
                panel: Panel::Inspect,
                status: String::new(),
                worlds: vec![],
                user: None,
                oidc: false,
                busy: false,
                light: preferences.light,
                sidebar: 300.,
                standalone,
                offline: false,
                show_licenses: js_sys::Reflect::get(&browser(), &"catlasLicenses".into())
                    .ok()
                    .and_then(|value| value.as_bool())
                    .unwrap_or(false),
            },
            coords: cx.new(|_| Coordinates {
                pos: Point::default(),
                y: None,
            }),
            input: None,
            home: home::HomeState::new(window, cx),
            inspector: inspector::InspectorState::new(window, cx),
            review: review::ReviewState::new(window, cx),
            bluemap_menu: None,
            world_json_bluemap: None,
            bluemap_status: None,
            drafts: Default::default(),
            targets: vec![],
            drag_snap: None,
            settings: Default::default(),
            config_generation: 0,
            username_setup_pending: false,
            name_dialog: None,
            developer: false,
            history: history::History::default(),
            request_id: 0,
            show_sidebar: None,
            resizing: false,
            resuming,
            load: None,
            url_update: None,
            pending_viewport: None,
            copy_notice: None,
        };
        app.refresh(cx);
        app.layers(cx);
        app
    }
}
#[wasm_bindgen(start)]
pub fn start() {
    if view_url::redirect_launch() {
        return;
    }
    gpui_platform::web_init();
    use gpui_platform_web::{CanvasFontFallback, WebBackendPreference, WebPlatform};
    let backend = if page_url().search_params().has("webgl") {
        WebBackendPreference::WebGl
    } else {
        WebBackendPreference::Auto
    };
    let platform = WebPlatform::new_with_backend_and_font_fallback(
        false,
        backend,
        CanvasFontFallback::EmojiAndCjk,
    );
    gpui::Application::with_platform(std::rc::Rc::new(platform))
        .with_assets(icons::Icons)
        .run(|cx: &mut App| {
            gpui_kit::init(cx);
            let preferences = settings::Preferences::load();
            catlas_ui::apply_theme(preferences.light, cx);
            cx.text_system()
                .add_fonts(vec![
                    Cow::Borrowed(
                        include_bytes!("../../../web/fonts/IBMPlexSans-Regular.ttf").as_slice(),
                    ),
                    Cow::Borrowed(
                        include_bytes!("../../../web/fonts/IBMPlexSans-SemiBold.ttf").as_slice(),
                    ),
                ])
                .expect("Plex Sans");
            cx.open_window(
                WindowOptions {
                    titlebar: None,
                    ..Default::default()
                },
                |w, cx| {
                    let view = cx.new(|cx| Catlas::new(w, cx, preferences));
                    cx.new(|cx| gpui_kit::component::Root::new(view, w, cx))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        })
}
