#![cfg(target_arch = "wasm32")]
mod api;
mod editor;
mod home;
mod input;
mod inspector;
mod sample;
mod settings;
mod ui;
use catlas_core::{Editor, Id, Kind, Point3D, Vertex};
use catlas_map::{
    Camera, CircleMarker, LayerGroup, Map, MapEvent, Marker, Point, Polygon, Polyline, Projection,
    Shape, TileLayer,
};
use gpui::{App, Context, FocusHandle, Window, WindowOptions, prelude::*};
use serde_json::{Value, json};
use std::borrow::Cow;
use wasm_bindgen::prelude::*;

fn browser() -> web_sys::Window {
    web_sys::window().unwrap()
}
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
fn update_tile_query(catlast: bool) {
    let url = page_url();
    if catlast {
        url.search_params().set("tiles", "catlast");
    } else {
        url.search_params().delete("tiles");
    }
    if let Ok(history) = browser().history() {
        let _ = history.replace_state_with_url(&JsValue::NULL, "", Some(&url.href()));
    }
}
fn demo_layer(slug: &str) -> TileLayer {
    let template =
        option_env!("CATLAS_TILE_TEMPLATE").unwrap_or("/tiles/{worldSlug}/{z}/{x}/{y}.png");
    let min = if !template.contains("{z}") {
        17
    } else {
        option_env!("CATLAS_MIN_ZOOM")
            .and_then(|s| s.parse::<u8>().ok())
            .filter(|z| *z <= 17)
            .unwrap_or(8)
    };
    TileLayer::new(template.replace("{worldSlug}", slug))
        .native_zoom_range(min..=17)
        .tile_size(512)
}
#[derive(Clone, Copy)]
enum Target {
    Item(Id),
    Midpoint(Id, usize),
}
#[derive(Clone, Copy, PartialEq)]
enum Panel {
    Inspect,
    Review,
    History,
}
struct Coordinates(Point);
struct Catlas {
    coords: gpui::Entity<Coordinates>,
    focus: FocusHandle,
    input: Option<input::Input>,
    home: home::HomeState,
    world_form: Option<home::WorldForm>,
    inspector: inspector::InspectorState,
    locale: String,
    slug: String,
    catlast: bool,
    map: gpui::Entity<Map>,
    editor: Editor,
    targets: Vec<Target>,
    drag_snap: Option<catlas_core::Snap>,
    cursor: Option<Point>, // Logical pixels relative to the map
    camera: Camera,
    panel: Panel,
    settings: settings::SettingsState,
    status: String,
    config_generation: u64,
    worlds: Vec<Value>,
    user: Option<String>,
    oidc: bool,
    developer: bool,
    history: Vec<Value>,
    request_id: u64,
    busy: bool,
    light: bool,
    sidebar: f32,
    show_sidebar: Option<bool>,
    resizing: bool,
    sample: bool,
    load: Option<gpui::Task<()>>,
    pending_viewport: Option<catlas_core::Viewport>,
    hover: Option<Target>,
}
fn storage() -> Option<web_sys::Storage> {
    browser().session_storage().ok().flatten()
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
    fn toggle_catlast(&mut self, cx: &mut Context<Self>) {
        self.catlast = !self.catlast;
        self.refresh_tile_layer(cx);
        update_tile_query(self.catlast);
    }
    fn refresh_tile_layer(&mut self, cx: &mut Context<Self>) {
        self.fetch_layer(false, cx)
    }
    fn apply_layer(&mut self, layer: TileLayer, reload: bool, cx: &mut Context<Self>) {
        self.map.update(cx, |m, cx| {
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
        if self.sample && !self.catlast {
            let layer = demo_layer(&self.slug);
            self.apply_layer(layer, reload, cx);
            return;
        }
        if !reload {
            self.map.update(cx, |m, cx| m.clear_tile_layer(cx));
            if self.settings.open && self.settings.page == settings::SettingsPage::Cache {
                self.cache_action("stats", cx);
            }
        }
        let Some(url) = (if self.catlast {
            Some(format!("/catlas/tiles/{}/world.json", self.slug))
        } else {
            self.worlds
                .first()
                .and_then(|w| w["configUrl"].as_str())
                .map(str::to_owned)
        }) else {
            return;
        };
        cx.spawn(async move |this, cx| {
            let result = api::load_layer(&url).await;
            let _ = this.update(cx, |s, cx| {
                if generation != s.config_generation {
                    return;
                }
                match result {
                    Ok(layer) => s.apply_layer(layer, reload, cx),
                    Err(e) => s.status = format!("World config: {e}. Retry with refresh."),
                }
                cx.notify()
            });
        })
        .detach();
    }
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let location = browser().location();
        let path = location.pathname().unwrap_or_default();
        let sample = path == "/sample";
        let slug = if sample {
            "world".into()
        } else {
            path.strip_prefix("/worlds/")
                .filter(|s| slug_ok(s))
                .unwrap_or_default()
                .to_owned()
        };
        let projection = Projection::cartesian(17.);
        // The OIDC callback only restores the pathname.
        if let Some(store) = storage()
            && store
                .get_item("catlast-login-path")
                .ok()
                .flatten()
                .as_deref()
                == Some(&path)
        {
            let _ = store.remove_item("catlast-login-path");
            update_tile_query(true);
        }
        let catlast = page_url().search_params().get("tiles").as_deref() == Some("catlast");
        let tiles = if sample && !catlast {
            demo_layer(&slug)
        } else {
            TileLayer::new("").native_zoom_range(8..=17).tile_size(512)
        };
        let map = cx.new(|_| Map::new(tiles, projection));
        if !sample || catlast {
            map.update(cx, |m, cx| m.clear_tile_layer(cx));
        }
        if sample {
            map.update(cx, sample::attach)
        } else {
            cx.subscribe(&map, |this, _, ev, cx| this.handle_map(*ev, cx))
                .detach();
        }
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let editor = storage()
            .and_then(|s| s.get_item(&format!("draft:{slug}")).ok().flatten())
            .and_then(|v| serde_json::from_str(&v).ok())
            .unwrap_or_default();
        let mut app = Self {
            coords: cx.new(|_| Coordinates(Point::default())),
            focus,
            input: None,
            home: home::HomeState::new(window, cx),
            world_form: None,
            inspector: inspector::InspectorState::new(window, cx),
            locale: browser_locale(),
            map,
            slug,
            catlast,
            editor,
            targets: vec![],
            drag_snap: None,
            cursor: None,
            camera: Camera::new(projection),
            panel: Panel::Inspect,
            settings: Default::default(),
            status: String::new(),
            config_generation: 0,
            worlds: vec![],
            user: None,
            oidc: false,
            developer: false,
            history: vec![],
            request_id: 0,
            busy: false,
            light: false,
            sidebar: 300.,
            show_sidebar: None,
            resizing: false,
            sample,
            load: None,
            pending_viewport: None,
            hover: None,
        };
        if catlast {
            app.refresh_tile_layer(cx);
        }
        if !sample {
            app.refresh(cx);
            app.layers(cx)
        }
        app
    }
}
#[wasm_bindgen(start)]
pub fn start() {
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
        .with_assets(ui::Icons)
        .run(|cx: &mut App| {
            gpui_kit::init(cx);
            ui::apply_theme(false, cx);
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
                    let view = cx.new(|cx| Catlas::new(w, cx));
                    cx.new(|cx| gpui_kit::component::Root::new(view, w, cx))
                },
            )
            .detach_and_log_err(cx);
            cx.activate(true);
        })
}
