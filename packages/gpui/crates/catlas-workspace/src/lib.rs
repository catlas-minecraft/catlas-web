#![cfg(target_arch = "wasm32")]
use catlas_api_client::{User, World};
use catlas_bluemap::{BlueMapProjection, BlueMapView};
use catlas_core::Editor;
use catlas_map::{Camera, Map, Point};
use catlas_ui::{DARK, LIGHT, Theme, icons::IconName as I};
use gpui::{Context, FocusHandle, SharedString, prelude::*, px, rgb};
use gpui_kit::component::button::{Button, ButtonVariants};
pub fn browser() -> web_sys::Window {
    web_sys::window().unwrap()
}
#[derive(Clone, Copy, PartialEq)]
pub enum Panel {
    Inspect,
    Review,
    History,
}
#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum ViewMode {
    #[default]
    Tiles2D,
    BlueMap(BlueMapProjection),
}
impl ViewMode {
    pub fn is_bluemap(self) -> bool {
        matches!(self, Self::BlueMap(_))
    }
}
#[derive(Clone, Debug)]
pub struct WorldEntry {
    pub slug: String,
    pub name: String,
    pub config_url: Option<String>,
    pub bluemap_url: Option<String>,
    pub bluemap_map: Option<String>,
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
            bluemap_url: world.bluemap_url,
            bluemap_map: world.bluemap_map,
            creator_id: Some(world.created_by.id),
            created_by: (!world.created_by.username.is_empty())
                .then_some(world.created_by.username),
            created_date: Some(world.created_at.format("%Y-%m-%d").to_string()),
        }
    }
}
/// State shared across screens. Each panel keeps its own form and selection state.
pub struct Workspace {
    pub focus: FocusHandle,
    pub locale: String,
    pub slug: String,
    pub view_mode: ViewMode,
    pub map: gpui::Entity<Map>,
    pub bluemap: gpui::Entity<BlueMapView>,
    pub window_transparent: bool,
    pub editor: Editor,
    pub cursor: Option<Point>, // Logical pixels relative to the map
    pub camera: Camera,
    pub panel: Panel,
    pub status: String,
    pub worlds: Vec<WorldEntry>,
    pub user: Option<User>,
    pub oidc: bool,
    pub busy: bool,
    pub light: bool,
    pub sidebar: f32,
    pub standalone: bool,
    pub offline: bool,
    pub show_licenses: bool,
}

pub const COMPACT_WIDTH: f32 = 720.;
pub const SPLITTER_WIDTH: f32 = 5.;

/// Access to shared state and editor actions from GPUI listeners.
pub trait WorkspaceHost: Sized + 'static {
    fn shared(&self) -> &Workspace;
    fn shared_mut(&mut self) -> &mut Workspace;
    fn layers(&mut self, cx: &mut Context<Self>);
    fn schedule_draft(&mut self, cx: &mut Context<Self>);
    fn desktop_sidebar_space(&self, width: f32) -> f32 {
        if width < COMPACT_WIDTH {
            0.
        } else {
            self.sidebar_width(width, false) + SPLITTER_WIDTH
        }
    }

    fn theme(&self) -> &'static Theme {
        if self.shared().light { &LIGHT } else { &DARK }
    }
    fn sidebar_width(&self, width: f32, compact: bool) -> f32 {
        if compact {
            self.shared().sidebar.min((width - 24.).max(0.))
        } else {
            self.shared().sidebar.min((width - 240.).max(208.))
        }
    }
    fn licenses_button(&self) -> Button {
        let url = if self.shared().standalone {
            "./licenses.html"
        } else {
            "/licenses.html"
        };
        Button::new("licenses")
            .link()
            .h(px(36.))
            .px_3()
            .icon(I::ExternalLink)
            .label("Licenses")
            .accessibility_label("Licenses (opens in a new tab)")
            .tooltip("Open third-party licenses in a new tab")
            .on_click(move |_, _, _| {
                let _ = browser().open_with_url_and_target_and_features(url, "_blank", "noopener");
            })
    }
}

pub fn button<T: WorkspaceHost>(
    cx: &mut Context<T>,
    t: &'static Theme,
    title: impl Into<SharedString>,
    active: bool,
    run: impl Fn(&mut T, &mut Context<T>) + 'static,
) -> Button {
    let title = title.into();
    let btn = Button::new(title.clone()).label(title).h(px(36.));
    let btn = if active {
        btn.primary()
    } else {
        btn.ghost().bg(rgb(t.control))
    };
    btn.on_click(cx.listener(move |s, _, _, cx| {
        if !s.shared().busy {
            run(s, cx);
            cx.notify()
        }
    }))
}
