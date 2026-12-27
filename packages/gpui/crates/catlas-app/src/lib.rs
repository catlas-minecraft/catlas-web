#![cfg(target_arch = "wasm32")]
mod api;
mod context_menu;
mod display_name;
mod drafts;
mod editor;
mod history;
mod history_graph;
mod home;
mod icons;
mod input;
mod inspector;
mod review;
mod settings;
mod standalone;
mod ui;
mod view_url;
use catlas_api_client::{User, World};
use catlas_core::{Editor, Id, Kind, Point3D, Vertex};
use catlas_map::{
    Camera, CircleMarker, LayerGroup, Map, MapEvent, Marker, Point, Polygon, Polyline, Projection,
    Shape, TileLayer,
};
use gpui::{App, Context, FocusHandle, Window, WindowOptions, prelude::*};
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
#[derive(Clone, Debug)]
pub(crate) struct WorldEntry {
    pub slug: String,
    pub name: String,
    pub config_url: Option<String>,
    pub created_by: Option<String>,
    pub creator_id: Option<i64>,
    pub created_date: Option<String>,
}
impl From<World> for WorldEntry {
    fn from(world: World) -> Self {
        Self {
            slug: world.slug,
            name: world.name,
            config_url: world.config_url,
            creator_id: Some(world.created_by.id),
            created_by: (!world.created_by.username.is_empty())
                .then_some(world.created_by.username),
            created_date: Some(world.created_at.format("%Y-%m-%d").to_string()),
        }
    }
}
struct Catlas {
    coords: gpui::Entity<Coordinates>,
    focus: FocusHandle,
    input: Option<input::Input>,
    home: home::HomeState,
    world_form: Option<home::WorldForm>,
    inspector: inspector::InspectorState,
    review: review::ReviewState,
    locale: String,
    slug: String,
    map: gpui::Entity<Map>,
    editor: Editor,
    drafts: drafts::Drafts,
    targets: Vec<Target>,
    drag_snap: Option<catlas_core::Snap>,
    cursor: Option<Point>, // Logical pixels relative to the map
    camera: Camera,
    panel: Panel,
    settings: settings::SettingsState,
    status: String,
    config_generation: u64,
    worlds: Vec<WorldEntry>,
    user: Option<User>,
    username_setup_pending: bool,
    name_dialog: Option<display_name::NameDialog>,
    oidc: bool,
    developer: bool,
    history: history::History,
    request_id: u64,
    busy: bool,
    light: bool,
    sidebar: f32,
    show_sidebar: Option<bool>,
    resizing: bool,
    standalone: bool,
    offline: bool,
    resuming: bool,
    build_info: settings::BuildInfo,
    show_licenses: bool,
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
        if !reload {
            self.map.update(cx, |m, cx| m.clear_tile_layer(cx));
            if self.settings.open && self.settings.page == settings::SettingsPage::Cache {
                self.cache_action("stats", cx);
            }
        }
        let Some(url) = self.worlds.first().and_then(|w| w.config_url.clone()) else {
            return;
        };
        let slug = self.slug.clone();
        cx.spawn(async move |this, cx| {
            let result = api::load_layer(&url, &slug).await;
            let _ = this.update(cx, |s, cx| {
                if generation != s.config_generation {
                    return;
                }
                match result {
                    Ok(layer) => {
                        s.apply_layer(layer, reload, cx);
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
        map.update(cx, |m, cx| m.set_debug_grid(preferences.debug_grid, cx));
        map.update(cx, |m, cx| m.clear_tile_layer(cx));
        cx.subscribe(&map, |this, _, ev, cx| this.handle_map(*ev, cx))
            .detach();
        let focus = cx.focus_handle();
        focus.focus(window, cx);
        let mut app = Self {
            coords: cx.new(|_| Coordinates(Point::default())),
            focus,
            input: None,
            home: home::HomeState::new(window, cx),
            world_form: None,
            inspector: inspector::InspectorState::new(window, cx),
            review: review::ReviewState::new(window, cx),
            locale: browser_locale(),
            map,
            slug,
            editor: Editor::default(),
            drafts: Default::default(),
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
            username_setup_pending: false,
            name_dialog: None,
            oidc: false,
            developer: false,
            history: history::History::default(),
            request_id: 0,
            busy: false,
            light: preferences.light,
            sidebar: 300.,
            show_sidebar: None,
            resizing: false,
            standalone,
            offline: false,
            resuming,
            build_info: settings::BuildInfo::load(),
            show_licenses: js_sys::Reflect::get(&browser(), &"catlasLicenses".into())
                .ok()
                .and_then(|value| value.as_bool())
                .unwrap_or(false),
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
            ui::apply_theme(preferences.light, cx);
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
