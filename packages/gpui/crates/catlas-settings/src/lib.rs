#![cfg(target_arch = "wasm32")]
use catlas_bluemap::RenderDistances;
use catlas_ui::{DARK, LIGHT, Theme, apply_theme, col, icons::IconName as I, label, row};
use catlas_workspace::{WorkspaceHost, browser};
use gpui::{App, Context, Window, prelude::*};
use gpui::{BoxShadow, Div, FontWeight, MouseButton, div, hsla, point, px, rgb};
use gpui_kit::component::{
    Disableable as _,
    button::{Button, ButtonVariants},
    switch::Switch,
};
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

#[derive(Default, serde::Deserialize, serde::Serialize)]
#[serde(default)]
pub struct Preferences {
    pub light: bool,
    pub debug_grid: bool,
    pub bluemap: RenderDistances,
    pub bluemap_grid: bool,
}

impl Preferences {
    const KEY: &str = "catlas:preferences:v1";

    pub fn load() -> Self {
        browser()
            .local_storage()
            .ok()
            .flatten()
            .and_then(|store| store.get_item(Self::KEY).ok().flatten())
            .and_then(|raw| serde_json::from_str(&raw).ok())
            .unwrap_or_default()
    }

    fn save(&self) {
        if let (Ok(Some(store)), Ok(raw)) = (browser().local_storage(), serde_json::to_string(self))
        {
            let _ = store.set_item(Self::KEY, &raw);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum SettingsPage {
    #[default]
    General,
    Rendering,
    Cache,
    Build,
}

impl SettingsPage {
    const ALL: [Self; 4] = [Self::General, Self::Rendering, Self::Cache, Self::Build];

    fn id(self) -> &'static str {
        match self {
            Self::General => "settings-nav-general",
            Self::Rendering => "settings-nav-rendering",
            Self::Cache => "settings-nav-cache",
            Self::Build => "settings-nav-build",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::General => "General",
            Self::Rendering => "Rendering",
            Self::Cache => "Cache",
            Self::Build => "Build",
        }
    }

    fn description(self) -> &'static str {
        match self {
            Self::General => "Customize how Catlas looks and behaves.",
            Self::Rendering => "Choose how maps are drawn in this browser.",
            Self::Cache => "Tiles follow the server’s cache policy. Clear stored tiles here.",
            Self::Build => "Identify the version of Catlas running in this window.",
        }
    }

    fn icon(self) -> I {
        match self {
            Self::General => I::SlidersHorizontal,
            Self::Rendering => I::Layers,
            Self::Cache => I::Database,
            Self::Build => I::Info,
        }
    }
}

struct BuildInfo {
    commit: String,
    built_at: String,
}

impl Default for BuildInfo {
    fn default() -> Self {
        let info = js_sys::Reflect::get(&browser(), &"catlasBuildInfo".into()).unwrap_or_default();
        let read = |key: &str| {
            js_sys::Reflect::get(&info, &key.into())
                .ok()
                .and_then(|v| v.as_string())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "Unknown".into())
        };
        Self {
            commit: read("commit"),
            built_at: read("builtAt"),
        }
    }
}
impl BuildInfo {
    fn fields(&self, standalone: bool) -> [(&'static str, &str); 4] {
        [
            ("Build number", self.commit.get(..8).unwrap_or("Unknown")),
            ("Commit SHA", &self.commit),
            ("Built at", &self.built_at),
            (
                "Edition",
                if standalone { "Standalone" } else { "Standard" },
            ),
        ]
    }
}

#[derive(Default)]
struct CachePanel {
    counts: Option<Value>,
    confirm: Option<&'static str>,
    pending: bool,
    generation: u64,
}

#[derive(Default)]
pub struct SettingsState {
    build_info: BuildInfo,
    pub open: bool,
    pub page: SettingsPage,
    cache: CachePanel,
}

async fn cache_counts(world: &str, template: &str, action: &str) -> Result<Value, JsValue> {
    use wasm_bindgen_futures::JsFuture;
    let storage = browser().caches()?;
    let current = format!(
        "catlas-tiles-v1:{world}:{}",
        catlas_map::template_id(template)
    );
    let mut all = [0usize; 2];
    let mut local = [0usize; 2];
    let names = JsFuture::from(storage.keys())
        .await?
        .dyn_into::<js_sys::Array>()?;
    for key in names.iter().filter_map(|k| k.as_string()) {
        if key.starts_with("catlas-public-v1:")
            && (action == "all" || (action == "current" && key.ends_with(&format!(":{world}"))))
        {
            JsFuture::from(storage.delete(&key)).await?;
        }
        if !key.starts_with("catlas-tiles-v1:") {
            continue;
        }
        if action == "all" || (action == "current" && key == current) {
            JsFuture::from(storage.delete(&key)).await?;
            continue;
        }
        let cache = JsFuture::from(storage.open(&key))
            .await?
            .dyn_into::<web_sys::Cache>()?;
        let requests = JsFuture::from(cache.keys())
            .await?
            .dyn_into::<js_sys::Array>()?;
        for request in requests.iter() {
            let missing = request
                .dyn_into::<web_sys::Request>()?
                .headers()
                .has("X-Catlas-Missing")? as usize;
            all[missing] += 1;
            if key == current {
                local[missing] += 1;
            }
        }
    }
    Ok(json!({"current": local, "all": all}))
}

fn dialog_shadow(light: bool) -> Vec<BoxShadow> {
    let alpha = if light { 0.14 } else { 0.42 };
    vec![
        BoxShadow {
            color: hsla(0., 0., 0., alpha),
            offset: point(px(0.), px(24.)),
            blur_radius: px(40.),
            spread_radius: px(-8.),
            inset: false,
        },
        BoxShadow {
            color: hsla(0., 0., 0., alpha * 0.6),
            offset: point(px(0.), px(8.)),
            blur_radius: px(16.),
            spread_radius: px(-4.),
            inset: false,
        },
    ]
}

fn theme_preview(preview: &'static Theme) -> Div {
    div()
        .w_full()
        .h(px(76.))
        .rounded_lg()
        .overflow_hidden()
        .border_1()
        .border_color(rgb(preview.line))
        .bg(rgb(preview.bg))
        .flex()
        .flex_col()
        .child(
            div()
                .h(px(15.))
                .px_2()
                .bg(rgb(preview.panel))
                .border_b_1()
                .border_color(rgb(preview.line))
                .flex()
                .items_center()
                .gap_1p5()
                .child(
                    div()
                        .w(px(6.))
                        .h(px(6.))
                        .rounded_full()
                        .bg(rgb(preview.accent)),
                )
                .child(
                    div()
                        .w(px(28.))
                        .h(px(4.))
                        .rounded_full()
                        .bg(rgb(preview.control)),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .w(px(14.))
                        .h(px(4.))
                        .rounded_full()
                        .bg(rgb(preview.control)),
                ),
        )
        .child(
            div()
                .flex_1()
                .flex()
                .child(
                    div()
                        .flex_1()
                        .p_1p5()
                        .relative()
                        .flex()
                        .items_end()
                        .justify_between()
                        .gap_1()
                        .child(
                            div()
                                .w(px(20.))
                                .h(px(6.))
                                .rounded_sm()
                                .bg(rgb(preview.panel))
                                .border_1()
                                .border_color(rgb(preview.line)),
                        )
                        .child(
                            div()
                                .h(px(10.))
                                .px_1()
                                .rounded_md()
                                .bg(rgb(preview.panel))
                                .border_1()
                                .border_color(rgb(preview.line))
                                .flex()
                                .items_center()
                                .gap_0p5()
                                .child(
                                    div()
                                        .w(px(6.))
                                        .h(px(6.))
                                        .rounded_sm()
                                        .bg(rgb(preview.accent)),
                                )
                                .child(
                                    div()
                                        .w(px(6.))
                                        .h(px(6.))
                                        .rounded_sm()
                                        .bg(rgb(preview.control)),
                                )
                                .child(
                                    div()
                                        .w(px(6.))
                                        .h(px(6.))
                                        .rounded_sm()
                                        .bg(rgb(preview.control)),
                                ),
                        )
                        .child(
                            div()
                                .w(px(9.))
                                .p_0p5()
                                .rounded_md()
                                .bg(rgb(preview.panel))
                                .border_1()
                                .border_color(rgb(preview.line))
                                .flex()
                                .flex_col()
                                .gap_0p5()
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(5.))
                                        .rounded_sm()
                                        .bg(rgb(preview.control)),
                                )
                                .child(
                                    div()
                                        .w_full()
                                        .h(px(5.))
                                        .rounded_sm()
                                        .bg(rgb(preview.control)),
                                ),
                        ),
                )
                .child(
                    div()
                        .w(px(46.))
                        .p_1p5()
                        .bg(rgb(preview.panel))
                        .border_l_1()
                        .border_color(rgb(preview.line))
                        .flex()
                        .flex_col()
                        .gap_1()
                        .child(
                            div()
                                .w(px(24.))
                                .h(px(4.))
                                .rounded_full()
                                .bg(rgb(preview.muted)),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(10.))
                                .rounded_sm()
                                .bg(rgb(preview.control)),
                        )
                        .child(
                            div()
                                .w_full()
                                .h(px(10.))
                                .rounded_sm()
                                .bg(rgb(preview.control)),
                        ),
                ),
        )
}

fn metric_tile(t: &'static Theme, title: &'static str, value: u64) -> Div {
    info_tile(
        t,
        title,
        div()
            .text_xl()
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(rgb(t.text))
            .child(value.to_string()),
    )
    .flex_1()
    .min_w(px(140.))
}

fn info_tile(t: &'static Theme, title: &'static str, value: Div) -> Div {
    col()
        .gap_0p5()
        .px_3()
        .py_2p5()
        .rounded_lg()
        .bg(rgb(t.panel))
        .border_1()
        .border_color(rgb(t.line))
        .child(label(t, title))
        .child(value)
}

pub trait SettingsHost: WorkspaceHost {
    fn settings(&self) -> &SettingsState;
    fn settings_mut(&mut self) -> &mut SettingsState;
    fn copy_text(&mut self, value: &str, cx: &mut Context<Self>);
    fn clear_view(slug: Option<&str>);
    fn flush_inputs(&mut self, cx: &mut Context<Self>);

    fn set_theme(&mut self, light: bool, cx: &mut Context<Self>) {
        if self.shared().light == light {
            return;
        }
        self.shared_mut().light = light;
        apply_theme(self.shared().light, cx);
        if self.shared().window_transparent {
            gpui_kit::component::Theme::update(cx, |kit| {
                kit.colors.background = gpui::transparent_black();
            });
        }
        self.save_preferences(cx);
        cx.notify();
    }

    fn set_debug_grid(&mut self, enabled: bool, cx: &mut Context<Self>) {
        self.shared()
            .map
            .update(cx, |map, cx| map.set_debug_grid(enabled, cx));
        self.save_preferences(cx);
        cx.notify();
    }

    fn toggle_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.settings().open {
            self.close_settings(window, cx);
        } else {
            self.flush_inputs(cx);
            self.settings_mut().open = true;
            self.settings_mut().cache.confirm = None;
            self.shared().focus.focus(window, cx);
            if self.settings().page == SettingsPage::Cache {
                self.cache_action("stats", cx);
            }
            cx.notify();
        }
    }

    fn close_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.settings().open {
            return;
        }
        self.settings_mut().open = false;
        self.settings_mut().cache.confirm = None;
        self.shared().focus.focus(window, cx);
        cx.notify();
    }

    fn cache_action(&mut self, action: &'static str, cx: &mut Context<Self>) {
        let template = self.shared().map.read(cx).tile_template().to_owned();
        let world = self.shared().slug.clone();
        self.settings_mut().cache.generation += 1;
        let generation = self.settings().cache.generation;
        self.settings_mut().cache.pending = true;
        self.settings_mut().cache.confirm = None;
        cx.notify();
        cx.spawn(async move |this, cx| {
            let counts = cache_counts(&world, &template, action).await.ok();
            let _ = this.update(cx, |s, cx| {
                if generation == s.settings().cache.generation {
                    if action != "stats"
                        && counts.is_some()
                        && s.shared().map.read(cx).tile_template() == template
                    {
                        Self::clear_view((action == "current").then_some(world.as_str()));
                        s.shared().map.update(cx, |map, _| map.forget_tiles());
                    }
                    s.settings_mut().cache.pending = false;
                    s.settings_mut().cache.counts = counts;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn render_settings_modal(&self, width: f32, cx: &mut Context<Self>) -> gpui::Stateful<Div> {
        let t = self.theme();
        let compact = width < 640.;
        let page = self.settings().page;

        let close_btn = Button::new("close-settings")
            .icon(I::X)
            .w(px(32.))
            .h(px(32.))
            .ghost()
            .tooltip("Close settings (Esc)")
            .accessibility_label("Close settings")
            .on_click(cx.listener(|s, _, w, cx| s.close_settings(w, cx)));

        let page_content = match page {
            SettingsPage::General => self.render_general_page(cx),
            SettingsPage::Rendering => self.render_rendering_page(cx),
            SettingsPage::Cache => self.render_cache_page(cx),
            SettingsPage::Build => self.render_build_page(compact, cx),
        };

        let dialog_inner = if compact {
            let mut tabs = row()
                .gap_1()
                .px_2()
                .py_2p5()
                .bg(rgb(t.bg))
                .border_b_1()
                .border_color(rgb(t.line));
            for item in SettingsPage::ALL {
                tabs = tabs.child(self.render_settings_nav_item(item, true, cx));
            }
            col()
                .size_full()
                .gap_0()
                .child(
                    row()
                        .flex_none()
                        .justify_between()
                        .px_4()
                        .py_3()
                        .rounded_t_2xl()
                        .bg(rgb(t.panel))
                        .border_b_1()
                        .border_color(rgb(t.line))
                        .child(
                            row()
                                .gap_2()
                                .child(div().text_color(rgb(t.accent)).child(I::Settings))
                                .child(
                                    div()
                                        .text_base()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child("Settings"),
                                ),
                        )
                        .child(close_btn),
                )
                .child(tabs)
                .child(
                    div()
                        .id("settings-body")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .rounded_b_2xl()
                        .p_4()
                        .child(page_content),
                )
        } else {
            let mut nav = col()
                .w(px(208.))
                .flex_none()
                .gap_1()
                .p_4()
                .rounded_l_2xl()
                .bg(rgb(t.bg))
                .border_r_1()
                .border_color(rgb(t.line))
                .child(
                    row()
                        .gap_2()
                        .px_2p5()
                        .pb_3()
                        .child(div().text_color(rgb(t.accent)).child(I::Settings))
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Settings"),
                        ),
                );
            for item in SettingsPage::ALL {
                nav = nav.child(self.render_settings_nav_item(item, false, cx));
            }

            let content_pane = col()
                .flex_1()
                .min_w_0()
                .gap_0()
                .rounded_r_2xl()
                .bg(rgb(t.panel))
                .child(
                    row()
                        .flex_none()
                        .justify_between()
                        .items_start()
                        .gap_3()
                        .px_6()
                        .py_4()
                        .border_b_1()
                        .border_color(rgb(t.line))
                        .child(
                            col()
                                .gap_0p5()
                                .min_w_0()
                                .child(
                                    div()
                                        .text_lg()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .child(page.title()),
                                )
                                .child(label(t, page.description())),
                        )
                        .child(close_btn),
                )
                .child(
                    div()
                        .id("settings-body")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .px_6()
                        .py_5()
                        .child(page_content),
                );

            div().size_full().flex().child(nav).child(content_pane)
        };

        let dialog = div()
            .id("settings-dialog")
            .w_full()
            .when(!compact, |d| d.max_w(px(760.)).h(px(580.)).max_h_full())
            .when(compact, |d| d.h_full())
            .rounded_2xl()
            .bg(rgb(t.panel))
            .border_1()
            .border_color(rgb(t.line))
            .shadow(dialog_shadow(self.shared().light))
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .child(dialog_inner);

        div()
            .id("settings-backdrop")
            .absolute()
            .inset_0()
            .bg(hsla(
                0.,
                0.,
                0.,
                if self.shared().light { 0.35 } else { 0.58 },
            ))
            .flex()
            .items_center()
            .justify_center()
            .p(px(if compact { 12. } else { 24. }))
            .occlude()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|s, _, w, cx| s.close_settings(w, cx)),
            )
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_scroll(|_, _, cx| cx.stop_propagation())
            .child(dialog)
    }
}

impl<T: SettingsHost> PanelExt for T {}
trait PanelExt: SettingsHost {
    fn save_preferences(&self, cx: &App) {
        Preferences {
            light: self.shared().light,
            debug_grid: self.shared().map.read(cx).debug_grid(),
            bluemap: self.shared().bluemap.read(cx).render_distances(),
            bluemap_grid: self.shared().bluemap.read(cx).tile_grid(),
        }
        .save();
    }

    fn select_settings_page(
        &mut self,
        page: SettingsPage,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.settings().page == page {
            return;
        }
        self.settings_mut().page = page;
        self.settings_mut().cache.confirm = None;
        self.shared().focus.focus(window, cx);
        if page == SettingsPage::Cache {
            self.cache_action("stats", cx);
        }
        cx.notify();
    }

    fn render_settings_nav_item(
        &self,
        page: SettingsPage,
        compact: bool,
        cx: &mut Context<Self>,
    ) -> Button {
        let t = self.theme();
        let active = self.settings().page == page;
        let btn = Button::new(page.id())
            .h(px(36.))
            .px_2p5()
            .toggled(active)
            .accessibility_label(page.title())
            .on_click(cx.listener(move |s, _, w, cx| {
                if !s.shared().busy {
                    s.select_settings_page(page, w, cx);
                }
            }));
        let btn = if compact {
            btn.flex_1().px_0()
        } else {
            btn.w_full()
        };
        let btn = if active {
            btn.ghost()
                .bg(rgb(t.control))
                .border_1()
                .border_color(rgb(t.line))
        } else {
            btn.ghost()
        };
        btn.child(
            row()
                .flex_1()
                .min_w_0()
                .gap_2p5()
                .when(compact, |r| r.justify_center())
                .when(!compact, |r| {
                    r.child(
                        div()
                            .text_color(rgb(if active { t.accent } else { t.muted }))
                            .child(page.icon()),
                    )
                })
                .child(
                    div()
                        .truncate()
                        .font_weight(if active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::MEDIUM
                        })
                        .text_color(rgb(if active { t.text } else { t.muted }))
                        .child(page.title()),
                ),
        )
    }

    fn render_general_page(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let theme_card = |id: &'static str,
                          name: &'static str,
                          description: &'static str,
                          icon: I,
                          target_light: bool,
                          preview: &'static Theme| {
            let active = self.shared().light == target_light;
            let check_fg = if self.shared().light {
                0xffffff
            } else {
                0x0d3027
            };
            div()
                .flex_1()
                .min_w(px(180.))
                .rounded_xl()
                .border_1()
                .border_color(rgb(if active { t.accent } else { t.line }))
                .bg(rgb(if active { t.control } else { t.bg }))
                .child(
                    Button::new(id)
                        .ghost()
                        .w_full()
                        .h_auto()
                        .p_3()
                        .rounded_xl()
                        .toggled(active)
                        .accessibility_label(format!("{name} theme"))
                        .on_click(cx.listener(move |s, _, _, cx| {
                            if !s.shared().busy {
                                s.set_theme(target_light, cx);
                            }
                        }))
                        .child(
                            col().w_full().gap_3().child(theme_preview(preview)).child(
                                row()
                                    .w_full()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        row()
                                            .min_w_0()
                                            .gap_2()
                                            .child(
                                                div()
                                                    .text_color(rgb(if active {
                                                        t.accent
                                                    } else {
                                                        t.muted
                                                    }))
                                                    .child(icon),
                                            )
                                            .child(
                                                col()
                                                    .gap_0()
                                                    .min_w_0()
                                                    .child(
                                                        div()
                                                            .font_weight(FontWeight::SEMIBOLD)
                                                            .text_color(rgb(t.text))
                                                            .child(name),
                                                    )
                                                    .child(label(t, description)),
                                            ),
                                    )
                                    .child(if active {
                                        div()
                                            .w(px(18.))
                                            .h(px(18.))
                                            .flex_none()
                                            .rounded_full()
                                            .bg(rgb(t.accent))
                                            .text_color(rgb(check_fg))
                                            .text_xs()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .child(I::Check)
                                    } else {
                                        div()
                                            .w(px(18.))
                                            .h(px(18.))
                                            .flex_none()
                                            .rounded_full()
                                            .border_1()
                                            .border_color(rgb(t.line))
                                    }),
                            ),
                        ),
                )
        };

        col()
            .gap_6()
            .child(
                col()
                    .gap_3()
                    .child(
                        col()
                            .gap_1()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.muted))
                                    .child("APPEARANCE"),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Theme"),
                            )
                            .child(label(
                                t,
                                "Choose between the dark and light interface themes.",
                            )),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_3()
                            .child(theme_card(
                                "settings-theme-dark",
                                "Dark",
                                "Low-glare dark workspace",
                                I::Moon,
                                false,
                                &DARK,
                            ))
                            .child(theme_card(
                                "settings-theme-light",
                                "Light",
                                "Bright high-contrast workspace",
                                I::Sun,
                                true,
                                &LIGHT,
                            )),
                    ),
            )
            .when(self.shared().show_licenses, |d| {
                d.child(row().child(self.licenses_button()))
            })
    }

    fn render_rendering_page(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let heading = |icon: I, title: &'static str| {
            row()
                .text_base()
                .font_weight(FontWeight::SEMIBOLD)
                .child(div().text_color(rgb(t.accent)).child(icon))
                .child(title)
        };
        let catlas_grid = self.grid_setting(
            "settings-debug-tile-grid",
            "Catlas tile grid",
            "Show tile boundaries with z/x/y and world X/Z coordinates.",
            self.shared().map.read(cx).debug_grid(),
            Self::set_debug_grid,
            cx,
        );
        let bluemap_grid = self.grid_setting(
            "settings-bluemap-tile-grid",
            "BlueMap tile grid",
            "Trace tile boundaries on the terrain in 3D and 3D Flat.",
            self.shared().bluemap.read(cx).tile_grid(),
            |s, enabled, cx| {
                s.shared()
                    .bluemap
                    .update(cx, |view, cx| view.set_tile_grid(enabled, cx));
                s.save_preferences(cx);
                cx.notify();
            },
            cx,
        );
        col()
            .gap_4()
            .child(
                col()
                    .gap_2()
                    .child(heading(I::Layers, "Catlas"))
                    .child(catlas_grid),
            )
            .child(div().h(px(1.)).bg(rgb(t.line)))
            .child(
                col()
                    .gap_2()
                    .child(heading(I::Box, "BlueMap"))
                    .child(bluemap_grid),
            )
            .child(self.bluemap_settings(cx))
    }

    fn bluemap_settings(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let distances = self.shared().bluemap.read(cx).render_distances();
        let mut content = col().gap_5();
        for (id, title, description, current, options) in [
            (
                "detail",
                "Block detail",
                "Radius in blocks for individual blocks and textures.",
                distances.detail,
                [64, 128, 192],
            ),
            (
                "terrain",
                "Distant terrain",
                "Minimum radius in blocks for simplified terrain.",
                distances.terrain,
                [800, 1600, 3200],
            ),
        ] {
            let mut choices = row().gap_1();
            for (index, value) in std::iter::once(None).chain(options.map(Some)).enumerate() {
                let text = value.map_or_else(|| "Auto".to_owned(), |n| n.to_string());
                let active = value == current;
                let button = Button::new((id, index))
                    .flex_1()
                    .px_1()
                    .toggled(active)
                    .disabled(self.shared().busy)
                    .accessibility_label(format!("{title} {text}"))
                    .label(text)
                    .on_click(cx.listener(move |s, _, _, cx| {
                        let mut distances = s.shared().bluemap.read(cx).render_distances();
                        if id == "detail" {
                            distances.detail = value;
                        } else {
                            distances.terrain = value;
                        }
                        s.shared()
                            .bluemap
                            .update(cx, |v, cx| v.set_render_distances(distances, cx));
                        s.save_preferences(cx);
                        cx.notify();
                    }));
                choices = choices.child(if active {
                    button.primary()
                } else {
                    button.outline()
                });
            }
            content = content.child(
                col()
                    .gap_2()
                    .child(div().font_weight(FontWeight::SEMIBOLD).child(title))
                    .child(label(t, description))
                    .child(choices),
            );
        }
        content.child(label(
            t,
            "Auto uses the world’s settings for 3D and 3D Flat. Larger distances load more tiles.",
        ))
    }

    fn grid_setting(
        &self,
        id: &'static str,
        name: &'static str,
        description: &'static str,
        debug_grid: bool,
        on_change: fn(&mut Self, bool, &mut Context<Self>),
        cx: &mut Context<Self>,
    ) -> Div {
        let t = self.theme();
        row()
            .justify_between()
            .gap_4()
            .p_3p5()
            .rounded_xl()
            .bg(rgb(t.bg))
            .border_1()
            .border_color(rgb(t.line))
            .child(
                row()
                    .flex_1()
                    .min_w_0()
                    .gap_3()
                    .child(
                        div()
                            .w(px(32.))
                            .h(px(32.))
                            .flex_none()
                            .rounded_lg()
                            .bg(rgb(t.panel))
                            .border_1()
                            .border_color(rgb(t.line))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(rgb(if debug_grid { t.accent } else { t.muted }))
                            .child(I::Grid3x3),
                    )
                    .child(
                        col()
                            .gap_0p5()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text))
                                    .child("Tile grid"),
                            )
                            .child(label(t, description)),
                    ),
            )
            .child(
                Switch::new(id)
                    .checked(debug_grid)
                    .color(rgb(t.accent))
                    .disabled(self.shared().busy)
                    .accessibility_label(name)
                    .on_change(cx.listener(move |s, checked: &bool, _, cx| {
                        if s.shared().busy {
                            return;
                        }
                        on_change(s, *checked, cx);
                    })),
            )
    }

    fn render_build_page(&self, compact: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let [
            (num_label, num_value),
            (sha_label, sha_value),
            (built_label, built_value),
            (edition_label, edition_value),
        ] = self.settings().build_info.fields(self.shared().standalone);

        col()
            .gap_3p5()
            .child(
                row()
                    .flex_wrap()
                    .justify_between()
                    .gap_3()
                    .child(
                        col()
                            .gap_0p5()
                            .flex_1()
                            .min_w(px(180.))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.muted))
                                    .child("APPLICATION"),
                            )
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Build details"),
                            ),
                    )
                    .child(
                        Button::new("copy-build-info")
                            .icon(I::Copy)
                            .label("Copy build info")
                            .accessibility_label("Copy build info")
                            .h(px(32.))
                            .ghost()
                            .bg(rgb(t.control))
                            .border_1()
                            .border_color(rgb(t.line))
                            .on_click(cx.listener(|s, _, _, cx| {
                                let text = s
                                    .settings()
                                    .build_info
                                    .fields(s.shared().standalone)
                                    .map(|(name, value)| format!("{name}: {value}"))
                                    .join("\n");
                                s.copy_text(&text, cx);
                            })),
                    ),
            )
            .child(
                col()
                    .gap_2p5()
                    .p_3p5()
                    .rounded_xl()
                    .bg(rgb(t.bg))
                    .border_1()
                    .border_color(rgb(t.line))
                    .child(
                        row()
                            .gap_3()
                            .child(
                                div()
                                    .w(px(32.))
                                    .h(px(32.))
                                    .flex_none()
                                    .rounded_lg()
                                    .bg(rgb(t.panel))
                                    .border_1()
                                    .border_color(rgb(t.line))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .text_color(rgb(t.accent))
                                    .child(I::Info),
                            )
                            .child(
                                col()
                                    .gap_0p5()
                                    .flex_1()
                                    .min_w_0()
                                    .child(label(t, num_label))
                                    .child(
                                        div()
                                            .text_xl()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .text_color(rgb(t.accent))
                                            .child(num_value.to_owned()),
                                    ),
                            ),
                    )
                    .child(
                        info_tile(
                            t,
                            sha_label,
                            div()
                                .min_w_0()
                                .text_xs()
                                .when(compact, |d| d.text_size(px(11.)))
                                .text_color(rgb(t.text))
                                .child(sha_value.to_owned()),
                        )
                        .w_full()
                        .min_w_0(),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2p5()
                            .child(
                                info_tile(
                                    t,
                                    built_label,
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(t.text))
                                        .child(built_value.to_owned()),
                                )
                                .flex_1()
                                .min_w(px(200.)),
                            )
                            .child(
                                info_tile(
                                    t,
                                    edition_label,
                                    div()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(t.text))
                                        .child(edition_value.to_owned()),
                                )
                                .flex_1()
                                .min_w(px(200.)),
                            ),
                    ),
            )
            .child(label(
                t,
                "Build metadata is embedded at build time and available offline.",
            ))
    }

    fn render_cache_page(&self, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let cache = &self.settings().cache;
        let danger_border = if self.shared().light {
            0xd97583
        } else {
            0x803c45
        };

        let mut page = col().gap_3p5().child(
            row()
                .flex_wrap()
                .justify_between()
                .gap_3()
                .child(
                    col()
                        .gap_0p5()
                        .flex_1()
                        .min_w(px(180.))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(rgb(t.muted))
                                .child("BROWSER STORAGE"),
                        )
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::SEMIBOLD)
                                .child("Tile cache"),
                        ),
                )
                .child(
                    Button::new("refresh-cache")
                        .icon(I::RefreshCw)
                        .label(if cache.pending {
                            "Refreshing…"
                        } else {
                            "Refresh"
                        })
                        .h(px(32.))
                        .ghost()
                        .bg(rgb(t.control))
                        .border_1()
                        .border_color(rgb(t.line))
                        .disabled(cache.pending)
                        .on_click(cx.listener(|s, _, _, cx| {
                            if !s.shared().busy {
                                s.cache_action("stats", cx);
                            }
                        })),
                ),
        );

        if cache.pending && cache.counts.is_none() {
            return page.child(
                col()
                    .items_center()
                    .py_8()
                    .px_4()
                    .rounded_xl()
                    .bg(rgb(t.bg))
                    .border_1()
                    .border_color(rgb(t.line))
                    .child(label(t, "Loading cache statistics…")),
            );
        }

        let Some(counts) = &cache.counts else {
            return page.child(
                col()
                    .gap_1p5()
                    .p_4()
                    .rounded_xl()
                    .bg(rgb(t.bg))
                    .border_1()
                    .border_color(rgb(t.line))
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("Tile cache unavailable"),
                    )
                    .child(label(
                        t,
                        "Browser Cache Storage is not available in this context.",
                    )),
            );
        };

        for (scope, title, subtitle, button_label, confirm_label, show_badges) in [
            (
                "current",
                "Current map",
                None,
                "Clear cache",
                "Clear current map cache",
                true,
            ),
            (
                "all",
                "All maps",
                Some("Combined cache across all worlds and tile layers"),
                "Clear all",
                "Clear all tile caches",
                false,
            ),
        ] {
            if scope == "current" && self.shared().slug.is_empty() {
                continue;
            }
            let images = counts[scope][0].as_u64().unwrap_or(0);
            let missing = counts[scope][1].as_u64().unwrap_or(0);
            let empty = images == 0 && missing == 0;
            let confirming = cache.confirm == Some(scope);

            let mut header_left = col().gap_1().flex_1().min_w(px(160.)).child(
                div()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.text))
                    .child(title),
            );
            if show_badges {
                header_left = header_left.child(
                    row().flex_wrap().gap_1p5().child(
                        div()
                            .px_2()
                            .py_0p5()
                            .rounded_md()
                            .bg(rgb(t.panel))
                            .border_1()
                            .border_color(rgb(t.line))
                            .text_xs()
                            .text_color(rgb(t.muted))
                            .child(self.shared().slug.clone()),
                    ),
                );
            } else if let Some(sub) = subtitle {
                header_left = header_left.child(label(t, sub));
            }

            let mut card = col()
                .gap_2p5()
                .p_3p5()
                .rounded_xl()
                .bg(rgb(t.bg))
                .border_1()
                .border_color(rgb(t.line))
                .child(
                    row()
                        .flex_wrap()
                        .justify_between()
                        .gap_3()
                        .child(header_left)
                        .when(!confirming, |r| {
                            r.child(
                                Button::new(format!("cache-clear-{scope}"))
                                    .icon(I::Trash)
                                    .label(button_label)
                                    .h(px(32.))
                                    .danger()
                                    .outline()
                                    .disabled(empty || cache.pending)
                                    .tooltip(confirm_label)
                                    .accessibility_label(confirm_label)
                                    .on_click(cx.listener(move |s, _, _, cx| {
                                        if !s.shared().busy {
                                            s.settings_mut().cache.confirm = Some(scope);
                                            cx.notify();
                                        }
                                    })),
                            )
                        }),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .gap_2p5()
                        .child(metric_tile(t, "Cached images", images))
                        .child(metric_tile(t, "Missing tiles (404)", missing)),
                );

            if confirming {
                card = card.child(
                    row()
                        .flex_wrap()
                        .justify_between()
                        .gap_2()
                        .p_3()
                        .rounded_lg()
                        .bg(rgb(t.panel))
                        .border_1()
                        .border_color(rgb(danger_border))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::MEDIUM)
                                .text_color(rgb(t.text))
                                .child(format!("{confirm_label}?")),
                        )
                        .child(
                            row()
                                .gap_2()
                                .child(
                                    Button::new(format!("cache-cancel-{scope}"))
                                        .label("Cancel")
                                        .h(px(30.))
                                        .ghost()
                                        .bg(rgb(t.control))
                                        .on_click(cx.listener(|s, _, _, cx| {
                                            s.settings_mut().cache.confirm = None;
                                            cx.notify();
                                        })),
                                )
                                .child(
                                    Button::new(format!("cache-confirm-{scope}"))
                                        .icon(I::Trash)
                                        .label("Clear")
                                        .h(px(30.))
                                        .danger()
                                        .on_click(cx.listener(move |s, _, _, cx| {
                                            if !s.shared().busy {
                                                s.cache_action(scope, cx);
                                            }
                                        })),
                                ),
                        ),
                );
            }

            page = page.child(card);
        }

        page.child(label(
            t,
            "Cleared tiles stay visible until you pan, zoom, or reload.",
        ))
    }
}
