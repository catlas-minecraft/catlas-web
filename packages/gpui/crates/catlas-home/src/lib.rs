#![cfg(target_arch = "wasm32")]
use catlas_ui::{app_header, brand_mark, col, icons::IconName as I, label, row};
use catlas_workspace::{WorkspaceHost, WorldEntry};
use gpui::{
    AppContext as _, Bounds, BoxShadow, Context, Div, FontWeight, InteractiveElement,
    ParentElement, PathBuilder, SharedString, Stateful, StatefulInteractiveElement, Styled,
    Subscription, Window, canvas, div, fill, hsla, point, prelude::FluentBuilder, px, rgb, rgba,
    size,
};
use gpui_kit::component::{
    Disableable as _, Sizable as _,
    button::{Button, ButtonVariants},
    input::{Input, InputEvent, InputState},
};

pub struct HomeState {
    pub form: Option<WorldForm>,
    pub loading: bool,
    pub load_error: Option<String>,
    search: gpui::Entity<InputState>,
    _search_sub: Subscription,
}

impl HomeState {
    pub fn new<T: HomeHost>(window: &mut Window, cx: &mut Context<T>) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Filter worlds…"));
        let _search_sub = cx.subscribe_in(&search, window, |_, _, ev: &InputEvent, _, cx| {
            if matches!(ev, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            form: None,
            loading: false,
            load_error: None,
            search,
            _search_sub,
        }
    }
}

pub struct WorldForm {
    name: gpui::Entity<InputState>,
    slug: gpui::Entity<InputState>,
    tiles: gpui::Entity<InputState>,
    bluemap_open: bool,
    bluemap_url: gpui::Entity<InputState>,
    bluemap_map: gpui::Entity<InputState>,
    _subs: Vec<Subscription>,
}

fn slugify(name: &str) -> String {
    name.trim()
        .to_lowercase()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join("-")
}

fn card_shadow(light: bool) -> Vec<BoxShadow> {
    if light {
        vec![
            BoxShadow {
                color: hsla(200. / 360., 0.25, 0.14, 0.06),
                offset: point(px(0.), px(6.)),
                blur_radius: px(16.),
                spread_radius: px(-4.),
                inset: false,
            },
            BoxShadow {
                color: hsla(200. / 360., 0.25, 0.14, 0.04),
                offset: point(px(0.), px(1.)),
                blur_radius: px(3.),
                spread_radius: px(0.),
                inset: false,
            },
        ]
    } else {
        vec![BoxShadow {
            color: hsla(0., 0., 0., 0.28),
            offset: point(px(0.), px(8.)),
            blur_radius: px(20.),
            spread_radius: px(-6.),
            inset: false,
        }]
    }
}

fn slug_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

/// Paints a deterministic, subtle cartographic vector graphic representing a world's map canvas.
fn cartographic_canvas(seed: u64, light: bool, has_tiles: bool) -> impl gpui::IntoElement {
    let bg_color = if light { 0xeff5f7 } else { 0x131920 };
    let grid_color = if light { 0x16293212 } else { 0xe7eff712 };
    let major_grid_color = if light { 0x1629321e } else { 0xe7eff71d };
    let area_fill = if light {
        if has_tiles { 0x0877611e } else { 0x4f667018 }
    } else if has_tiles {
        0x6ee5ba1c
    } else {
        0xa3b4c718
    };
    let area_stroke = if light {
        if has_tiles { 0x08776166 } else { 0x4f667052 }
    } else if has_tiles {
        0x6ee5ba66
    } else {
        0xa3b4c74d
    };
    let route_primary = if light { 0x087761cc } else { 0x6ee5bacc };
    let route_secondary = if light { 0x1f7ab899 } else { 0x67c4ff99 };
    let node_ring = if light { 0x087761ff } else { 0x6ee5baff };
    let node_core = if light { 0xffffffff } else { 0x131920ff };
    let highlight_ring = if light { 0xd17b0fff } else { 0xffbc53ff };

    canvas(
        |_, _, _| (),
        move |bounds: Bounds<gpui::Pixels>, _, window: &mut Window, _| {
            let x0 = f32::from(bounds.origin.x);
            let y0 = f32::from(bounds.origin.y);
            let w = f32::from(bounds.size.width).max(1.);
            let h = f32::from(bounds.size.height).max(1.);

            window.paint_quad(fill(bounds, rgb(bg_color)));

            // Coordinate grid
            let step = 24.0_f32;
            let offset_x = ((seed % 17) as f32) + 8.;
            let offset_y = (((seed >> 5) % 13) as f32) + 6.;
            let mut gx = offset_x % step;
            let mut idx = 0usize;
            while gx < w {
                let color = if idx.is_multiple_of(3) {
                    major_grid_color
                } else {
                    grid_color
                };
                window.paint_quad(fill(
                    Bounds::new(point(px(x0 + gx), px(y0)), size(px(1.), px(h))),
                    rgba(color),
                ));
                gx += step;
                idx += 1;
            }
            let mut gy = offset_y % step;
            let mut row_idx = 0usize;
            while gy < h {
                let color = if row_idx.is_multiple_of(3) {
                    major_grid_color
                } else {
                    grid_color
                };
                window.paint_quad(fill(
                    Bounds::new(point(px(x0), px(y0 + gy)), size(px(w), px(1.))),
                    rgba(color),
                ));
                gy += step;
                row_idx += 1;
            }

            let pt = |u: f32, v: f32| point(px(x0 + u * w), px(y0 + v * h));
            let variant = (seed % 6) as usize;

            // Stylized area polygon
            let poly: &[(f32, f32)] = match variant {
                0 => &[(0.08, 0.24), (0.34, 0.16), (0.44, 0.56), (0.18, 0.72)],
                1 => &[(0.54, 0.20), (0.86, 0.16), (0.92, 0.62), (0.64, 0.76)],
                2 => &[(0.26, 0.18), (0.62, 0.26), (0.56, 0.72), (0.20, 0.64)],
                3 => &[(0.10, 0.36), (0.38, 0.24), (0.48, 0.74), (0.14, 0.80)],
                4 => &[(0.42, 0.16), (0.76, 0.22), (0.82, 0.66), (0.48, 0.74)],
                _ => &[(0.18, 0.18), (0.52, 0.14), (0.60, 0.58), (0.24, 0.68)],
            };
            for solid in [true, false] {
                let mut pb = if solid {
                    PathBuilder::fill()
                } else {
                    PathBuilder::stroke(px(1.25))
                };
                pb.move_to(pt(poly[0].0, poly[0].1));
                for &(u, v) in &poly[1..] {
                    pb.line_to(pt(u, v));
                }
                pb.close();
                if let Ok(path) = pb.build() {
                    window.paint_path(path, rgba(if solid { area_fill } else { area_stroke }));
                }
            }

            // Secondary route line (sky blue)
            let secondary: &[(f32, f32)] = match variant {
                0 => &[(0.04, 0.84), (0.32, 0.66), (0.64, 0.42), (0.96, 0.28)],
                1 => &[(0.06, 0.34), (0.34, 0.50), (0.62, 0.36), (0.95, 0.74)],
                2 => &[(0.05, 0.78), (0.36, 0.52), (0.70, 0.58), (0.96, 0.22)],
                3 => &[(0.04, 0.24), (0.36, 0.44), (0.68, 0.72), (0.95, 0.56)],
                4 => &[(0.05, 0.62), (0.30, 0.30), (0.64, 0.68), (0.96, 0.46)],
                _ => &[(0.04, 0.52), (0.34, 0.76), (0.68, 0.34), (0.95, 0.44)],
            };
            let mut pb = PathBuilder::stroke(px(1.75));
            pb.move_to(pt(secondary[0].0, secondary[0].1));
            for &(u, v) in &secondary[1..] {
                pb.line_to(pt(u, v));
            }
            if let Ok(path) = pb.build() {
                window.paint_path(path, rgba(route_secondary));
            }

            // Primary route line (accent emerald)
            let primary: &[(f32, f32)] = match variant {
                0 => &[(0.14, 0.46), (0.42, 0.38), (0.66, 0.68), (0.90, 0.54)],
                1 => &[(0.12, 0.74), (0.38, 0.46), (0.68, 0.54), (0.88, 0.30)],
                2 => &[(0.10, 0.32), (0.44, 0.42), (0.62, 0.24), (0.88, 0.64)],
                3 => &[(0.10, 0.68), (0.34, 0.52), (0.60, 0.28), (0.88, 0.38)],
                4 => &[(0.12, 0.26), (0.46, 0.58), (0.72, 0.32), (0.90, 0.68)],
                _ => &[(0.14, 0.64), (0.42, 0.32), (0.66, 0.60), (0.88, 0.26)],
            };
            let mut pb = PathBuilder::stroke(px(2.0));
            pb.move_to(pt(primary[0].0, primary[0].1));
            for &(u, v) in &primary[1..] {
                pb.line_to(pt(u, v));
            }
            if let Ok(path) = pb.build() {
                window.paint_path(path, rgba(route_primary));
            }

            // Vertex markers along the primary route
            for (i, &(u, v)) in primary.iter().enumerate() {
                let p = pt(u, v);
                let is_focal = i == 1;
                let outer_r = if is_focal { 5.0 } else { 3.5 };
                let inner_r = if is_focal { 2.2 } else { 1.5 };
                let ring_color = if is_focal { highlight_ring } else { node_ring };
                window.paint_quad(
                    fill(
                        Bounds::new(
                            p - point(px(outer_r), px(outer_r)),
                            size(px(outer_r * 2.), px(outer_r * 2.)),
                        ),
                        rgba(ring_color),
                    )
                    .corner_radii(px(outer_r)),
                );
                window.paint_quad(
                    fill(
                        Bounds::new(
                            p - point(px(inner_r), px(inner_r)),
                            size(px(inner_r * 2.), px(inner_r * 2.)),
                        ),
                        rgba(node_core),
                    )
                    .corner_radii(px(inner_r)),
                );
            }
        },
    )
    .size_full()
}

pub trait HomeHost: WorkspaceHost {
    fn home(&self) -> &HomeState;
    fn home_mut(&mut self) -> &mut HomeState;
    fn create(
        &mut self,
        name: String,
        slug: String,
        tiles: String,
        bluemap_url: String,
        bluemap_map: String,
        cx: &mut Context<Self>,
    );
    fn refresh(&mut self, cx: &mut Context<Self>);
    fn login(&mut self);
    fn navigate(&mut self, url: &str);
    fn world_url(&self, slug: &str) -> String;
    fn header_utilities(
        &self,
        primary_signin: bool,
        hide_theme: bool,
        cx: &mut Context<Self>,
    ) -> Div;

    fn open_world_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.shared().user.is_none() {
            self.shared_mut().status = "Sign in to create a world.".into();
            cx.notify();
            return;
        }
        self.shared_mut().status.clear();
        let mut field = |hint| cx.new(|cx| InputState::new(window, cx).placeholder(hint));
        let name = field("My world");
        let slug = field("my-world");
        let tiles = field("/tiles/my-world/world.json");
        let bluemap_url = field("/bluemap");
        let bluemap_map = field("world");
        let subs = vec![
            cx.subscribe_in(&name, window, |_, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            }),
            cx.subscribe_in(&slug, window, |_, _, ev: &InputEvent, _, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            }),
        ];
        name.update(cx, |input, cx| input.focus(window, cx));
        self.home_mut().form = Some(WorldForm {
            name,
            slug,
            tiles,
            bluemap_open: false,
            bluemap_url,
            bluemap_map,
            _subs: subs,
        });
        cx.notify();
    }

    fn render_world_form(&self, form: &WorldForm, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let compact = width < 640.;
        let name_val = form.name.read(cx).value().to_string();
        let slug_val = form.slug.read(cx).value().trim().to_owned();
        let preview_slug = if slug_val.is_empty() {
            let derived = slugify(&name_val);
            if derived.is_empty() {
                "my-world".to_owned()
            } else {
                derived
            }
        } else {
            slug_val
        };

        let field = |title: &'static str, state: &gpui::Entity<InputState>, hint: SharedString| {
            col()
                .gap_1p5()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(t.text))
                        .child(title),
                )
                .child(Input::new(state).disabled(self.shared().busy))
                .child(label(t, hint))
        };

        let badge_bg = if self.shared().light {
            0x0877611a
        } else {
            0x6ee5ba1c
        };
        let badge_border = if self.shared().light {
            0x08776138
        } else {
            0x6ee5ba38
        };
        let err_bg = if self.shared().light {
            0xad253712
        } else {
            0xff968b18
        };
        let err_border = if self.shared().light {
            0xad253744
        } else {
            0xff968b44
        };
        let err_text = if self.shared().light {
            0x991b2c
        } else {
            0xffa69c
        };

        col()
            .size_full()
            .gap_0()
            .child(self.render_home_header(width, true, cx))
            .child(
                div()
                    .id("create-world")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .items_start()
                    .justify_center()
                    .px(px(if compact { 16. } else { 24. }))
                    .py(px(if compact { 20. } else { 36. }))
                    .child(
                        col()
                            .w_full()
                            .max_w(px(560.))
                            .gap_0()
                            .rounded_2xl()
                            .bg(rgb(t.panel))
                            .border_1()
                            .border_color(rgb(t.line))
                            .shadow(card_shadow(self.shared().light))
                            .overflow_hidden()
                            .child(
                                row()
                                    .gap_3p5()
                                    .p_6()
                                    .border_b_1()
                                    .border_color(rgb(t.line))
                                    .child(
                                        div()
                                            .w(px(40.))
                                            .h(px(40.))
                                            .flex_none()
                                            .rounded_xl()
                                            .bg(rgba(badge_bg))
                                            .border_1()
                                            .border_color(rgba(badge_border))
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .text_color(rgb(t.accent))
                                            .text_lg()
                                            .child(I::Map),
                                    )
                                    .child(
                                        col()
                                            .gap_0p5()
                                            .min_w_0()
                                            .child(
                                                div()
                                                    .text_xl()
                                                    .font_weight(FontWeight::SEMIBOLD)
                                                    .text_color(rgb(t.text))
                                                    .child("Create world"),
                                            )
                                            .child(label(
                                                t,
                                                "Set up a world namespace and connect its tile manifest.",
                                            )),
                                    ),
                            )
                            .child(
                                col()
                                    .p_6()
                                    .gap_5()
                                    .child(field(
                                        "World name",
                                        &form.name,
                                        "Display name shown in the workspace (up to 128 characters).".into(),
                                    ))
                                    .child(field(
                                        "World slug",
                                        &form.slug,
                                        format!(
                                            "URL path: /worlds/{preview_slug} · Lowercase letters, digits, and hyphens."
                                        )
                                        .into(),
                                    ))
                                    .child(field(
                                        "Config URL",
                                        &form.tiles,
                                        "Required HTTP(S) URL or root-relative path to world.json.".into(),
                                    ))
                                    .when(form.bluemap_open, |d| {
                                        d.child(field(
                                            "BlueMap URL (optional)",
                                            &form.bluemap_url,
                                            "HTTP(S) URL or root-relative path such as /bluemap."
                                                .into(),
                                        ))
                                        .child(field(
                                            "BlueMap map ID (optional)",
                                            &form.bluemap_map,
                                            "BlueMap map name (defaults to the first map in settings.json)."
                                                .into(),
                                        ))
                                    })
                                    .when(!self.shared().status.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .px_3p5()
                                                .py_2p5()
                                                .rounded_lg()
                                                .bg(rgba(err_bg))
                                                .border_1()
                                                .border_color(rgba(err_border))
                                                .text_xs()
                                                .text_color(rgb(err_text))
                                                .child(self.shared().status.clone()),
                                        )
                                    }),
                            )
                            .child(
                                row()
                                    .flex_wrap()
                                    .justify_between()
                                    .gap_2p5()
                                    .px_6()
                                    .py_4()
                                    .bg(rgb(t.bg))
                                    .border_t_1()
                                    .border_color(rgb(t.line))
                                    .child(
                                        Button::new("toggle-world-bluemap")
                                            .icon(I::Box)
                                            .label(if form.bluemap_open {
                                                "Hide BlueMap"
                                            } else {
                                                "BlueMap 3D"
                                            })
                                            .h(px(36.))
                                            .px_3()
                                            .ghost()
                                            .disabled(self.shared().busy)
                                            .on_click(cx.listener(|s, _, _, cx| {
                                                if let Some(f) = &mut s.home_mut().form {
                                                    f.bluemap_open = !f.bluemap_open;
                                                    cx.notify();
                                                }
                                            })),
                                    )
                                    .child(
                                        row()
                                            .gap_2p5()
                                            .child(
                                                Button::new("Cancel")
                                                    .label("Cancel")
                                                    .h(px(36.))
                                                    .px_3p5()
                                                    .ghost()
                                                    .bg(rgb(t.panel))
                                                    .border_1()
                                                    .border_color(rgb(t.line))
                                                    .disabled(self.shared().busy)
                                                    .on_click(cx.listener(|s, _, _, cx| {
                                                        if !s.shared().busy {
                                                            s.home_mut().form = None;
                                                            s.shared_mut().status.clear();
                                                            cx.notify();
                                                        }
                                                    })),
                                            )
                                            .child(
                                                Button::new("submit-world")
                                                    .primary()
                                                    .icon(I::Plus)
                                                    .label(if self.shared().busy {
                                                        "Creating…"
                                                    } else {
                                                        "Create world"
                                                    })
                                                    .h(px(36.))
                                                    .px_4()
                                                    .disabled(self.shared().busy)
                                                    .on_click(cx.listener(|s, _, _, cx| {
                                                        if s.shared().busy {
                                                            return;
                                                        }
                                                        let Some(f) = &s.home().form else { return };
                                                        let value = |field: &gpui::Entity<InputState>| {
                                                            field.read(cx).value().trim().to_owned()
                                                        };
                                                        let name = value(&f.name);
                                                        let mut slug = value(&f.slug);
                                                        if slug.is_empty() {
                                                            slug = slugify(&name);
                                                        }
                                                        let bm_url = value(&f.bluemap_url);
                                                        let bm_map = value(&f.bluemap_map);
                                                        s.create(
                                                            name,
                                                            slug,
                                                            value(&f.tiles),
                                                            bm_url,
                                                            bm_map,
                                                            cx,
                                                        );
                                                        cx.notify();
                                                    })),
                                            ),
                                    ),
                            ),
                    ),
            )
    }

    fn render_home(&self, width: f32, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let compact = width < 680.;
        let query = self.home().search.read(cx).value().trim().to_lowercase();
        let show_search = self.shared().worlds.len() >= 4 || !query.is_empty();

        let filtered: Vec<&WorldEntry> = self
            .shared()
            .worlds
            .iter()
            .filter(|w| {
                if query.is_empty() {
                    return true;
                }
                let slug = w.slug.to_lowercase();
                let name = w.name.to_lowercase();
                let creator = w.created_by.as_deref().unwrap_or_default().to_lowercase();
                slug.contains(&query) || name.contains(&query) || creator.contains(&query)
            })
            .collect();

        // Hero / Workspace title bar
        let hero = row()
            .flex_wrap()
            .justify_between()
            .when(compact, |r| r.items_start())
            .when(!compact, |r| r.items_end())
            .gap_4()
            .child(
                col()
                    .gap_1p5()
                    .flex_1()
                    .min_w(px(220.))
                    .child(
                        row()
                            .gap_2()
                            .child(div().w(px(6.)).h(px(6.)).rounded_full().bg(rgb(t.accent)))
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.muted))
                                    .child(if self.shared().offline {
                                        "OFFLINE"
                                    } else {
                                        "WORKSPACE"
                                    }),
                            ),
                    )
                    .child(
                        row()
                            .gap_2p5()
                            .items_center()
                            .child(
                                div()
                                    .text_3xl()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text))
                                    .child("Worlds"),
                            )
                            .when(!self.shared().worlds.is_empty(), |r| {
                                r.child(
                                    div()
                                        .px_2p5()
                                        .py_0p5()
                                        .rounded_full()
                                        .bg(rgb(t.panel))
                                        .border_1()
                                        .border_color(rgb(t.line))
                                        .text_xs()
                                        .font_weight(FontWeight::SEMIBOLD)
                                        .text_color(rgb(t.muted))
                                        .child(self.shared().worlds.len().to_string()),
                                )
                            }),
                    )
                    .child(div().text_sm().text_color(rgb(t.muted)).child(
                        if self.shared().offline {
                            "Only previously viewed tiles are available."
                        } else if self.shared().user.is_some() {
                            "Select a world to edit map features, or create a new world."
                        } else {
                            "Select a world to explore its map."
                        },
                    )),
            )
            .child(
                row()
                    .gap_2()
                    .child(
                        Button::new("refresh-worlds")
                            .icon(I::RefreshCw)
                            .w(px(36.))
                            .h(px(36.))
                            .ghost()
                            .bg(rgb(t.panel))
                            .border_1()
                            .border_color(rgb(t.line))
                            .disabled(self.shared().busy || self.home().loading)
                            .tooltip("Refresh worlds")
                            .accessibility_label("Refresh worlds")
                            .on_click(cx.listener(|s, _, _, cx| {
                                if !s.shared().busy {
                                    s.shared_mut().status.clear();
                                    s.refresh(cx);
                                }
                            })),
                    )
                    .when(self.shared().user.is_some(), |d| {
                        d.child(
                            Button::new("new-world")
                                .primary()
                                .icon(I::Plus)
                                .label("Create world")
                                .h(px(36.))
                                .px_4()
                                .on_click(cx.listener(|s, _, w, cx| {
                                    s.open_world_form(w, cx);
                                })),
                        )
                    }),
            );

        let mut content = col()
            .w_full()
            .max_w(px(960.))
            .gap_6()
            .px(px(if compact { 16. } else { 24. }))
            .pt(px(if compact { 24. } else { 40. }))
            .pb_12()
            .child(hero);

        // Conditional inline notice / error banner
        if !self.shared().status.is_empty() {
            let needs_signin = self.shared().user.is_none()
                && self.shared().oidc
                && self.shared().status.contains("Sign in");
            let notice_bg = if self.shared().light {
                0xd17b0f14
            } else {
                0xffbc5316
            };
            let notice_border = if self.shared().light {
                0xd17b0f48
            } else {
                0xffbc5344
            };
            let notice_fg = if self.shared().light {
                0x8a4f04
            } else {
                0xffd185
            };
            content = content.child(
                row()
                    .flex_wrap()
                    .justify_between()
                    .gap_3()
                    .px_4()
                    .py_3()
                    .rounded_xl()
                    .bg(rgba(notice_bg))
                    .border_1()
                    .border_color(rgba(notice_border))
                    .child(
                        div()
                            .flex_1()
                            .min_w(px(180.))
                            .text_sm()
                            .text_color(rgb(notice_fg))
                            .child(self.shared().status.clone()),
                    )
                    .child(
                        row()
                            .gap_1p5()
                            .when(needs_signin, |r| {
                                r.child(
                                    Button::new("notice-sign-in")
                                        .label("Sign in")
                                        .h(px(28.))
                                        .px_2p5()
                                        .primary()
                                        .on_click(cx.listener(|s, _, _, cx| {
                                            if !s.shared().busy {
                                                s.login();
                                                cx.notify();
                                            }
                                        })),
                                )
                            })
                            .child(
                                Button::new("dismiss-status")
                                    .icon(I::X)
                                    .w(px(28.))
                                    .h(px(28.))
                                    .ghost()
                                    .tooltip("Dismiss")
                                    .accessibility_label("Dismiss message")
                                    .on_click(cx.listener(|s, _, _, cx| {
                                        s.shared_mut().status.clear();
                                        cx.notify();
                                    })),
                            ),
                    ),
            );
        }

        // Progressive-disclosure world search bar (4+ worlds or active query)
        if show_search {
            let count_text = if query.is_empty() {
                format!("{} worlds", self.shared().worlds.len())
            } else {
                format!(
                    "{} of {} worlds",
                    filtered.len(),
                    self.shared().worlds.len()
                )
            };
            content = content.child(
                row()
                    .flex_wrap()
                    .justify_between()
                    .gap_3()
                    .child(
                        div().w_full().max_w(px(340.)).child(
                            Input::new(&self.home().search)
                                .small()
                                .cleanable(true)
                                .prefix(div().text_color(rgb(t.muted)).child(I::Search)),
                        ),
                    )
                    .child(label(t, count_text)),
            );
        }

        // World cards or loading / error / empty state
        if self.shared().worlds.is_empty() {
            let badge_bg = if self.shared().light {
                0x08776114
            } else {
                0x6ee5ba16
            };
            let badge_border = if self.shared().light {
                0x08776130
            } else {
                0x6ee5ba30
            };
            let empty_card = if self.home().loading {
                col()
                    .items_center()
                    .gap_3()
                    .py_12()
                    .px_6()
                    .rounded_2xl()
                    .bg(rgb(t.panel))
                    .border_1()
                    .border_color(rgb(t.line))
                    .shadow(card_shadow(self.shared().light))
                    .child(
                        div()
                            .w(px(48.))
                            .h(px(48.))
                            .rounded_xl()
                            .bg(rgb(t.control))
                            .border_1()
                            .border_color(rgb(t.line))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xl()
                            .text_color(rgb(t.muted))
                            .child(I::Map),
                    )
                    .child(
                        col()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text))
                                    .child("Loading worlds…"),
                            )
                            .child(label(
                                t,
                                if self.shared().standalone {
                                    "Loading worlds.json…"
                                } else {
                                    "Connecting to the Catlas API."
                                },
                            )),
                    )
            } else if let Some(err) = &self.home().load_error {
                col()
                    .items_center()
                    .gap_4()
                    .py_10()
                    .px_6()
                    .rounded_2xl()
                    .bg(rgb(t.panel))
                    .border_1()
                    .border_color(rgb(t.line))
                    .shadow(card_shadow(self.shared().light))
                    .child(
                        div()
                            .w(px(48.))
                            .h(px(48.))
                            .rounded_xl()
                            .bg(rgb(t.control))
                            .border_1()
                            .border_color(rgb(t.line))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xl()
                            .text_color(rgb(t.muted))
                            .child(I::Map),
                    )
                    .child(
                        col()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text))
                                    .child("Unable to load worlds"),
                            )
                            .child(
                                div()
                                    .max_w(px(460.))
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .child(err.clone()),
                            ),
                    )
                    .child(
                        Button::new("retry-worlds")
                            .icon(I::RefreshCw)
                            .label("Retry")
                            .h(px(36.))
                            .px_4()
                            .ghost()
                            .bg(rgb(t.control))
                            .border_1()
                            .border_color(rgb(t.line))
                            .on_click(cx.listener(|s, _, _, cx| {
                                if !s.shared().busy {
                                    s.shared_mut().status.clear();
                                    s.refresh(cx);
                                }
                            })),
                    )
            } else {
                col()
                    .items_center()
                    .gap_4()
                    .py_12()
                    .px_6()
                    .rounded_2xl()
                    .bg(rgb(t.panel))
                    .border_1()
                    .border_color(rgb(t.line))
                    .shadow(card_shadow(self.shared().light))
                    .child(
                        div()
                            .w(px(48.))
                            .h(px(48.))
                            .rounded_xl()
                            .bg(rgba(badge_bg))
                            .border_1()
                            .border_color(rgba(badge_border))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_xl()
                            .text_color(rgb(t.accent))
                            .child(I::Map),
                    )
                    .child(
                        col()
                            .items_center()
                            .gap_1()
                            .child(
                                div()
                                    .text_base()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text))
                                    .child("No worlds yet"),
                            )
                            .child(label(
                                t,
                                if self.shared().standalone {
                                    "Add a world to worlds.json."
                                } else if self.shared().user.is_some() {
                                    "Create your first world to start mapping features."
                                } else {
                                    "Sign in to create a world."
                                },
                            )),
                    )
                    .when(self.shared().user.is_some(), |d| {
                        d.child(
                            Button::new("empty-create-world")
                                .primary()
                                .icon(I::Plus)
                                .label("Create world")
                                .h(px(36.))
                                .px_4()
                                .on_click(cx.listener(|s, _, w, cx| {
                                    s.open_world_form(w, cx);
                                })),
                        )
                    })
            };
            content = content.child(empty_card);
        } else if filtered.is_empty() {
            content = content.child(
                col()
                    .items_center()
                    .gap_3()
                    .py_10()
                    .px_6()
                    .rounded_2xl()
                    .bg(rgb(t.panel))
                    .border_1()
                    .border_color(rgb(t.line))
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(rgb(t.text))
                            .child(format!("No worlds matching \"{query}\"")),
                    )
                    .child(
                        Button::new("clear-world-filter")
                            .icon(I::X)
                            .label("Clear filter")
                            .h(px(36.))
                            .px_3p5()
                            .ghost()
                            .bg(rgb(t.control))
                            .border_1()
                            .border_color(rgb(t.line))
                            .on_click(cx.listener(|s, _, w, cx| {
                                s.home().search.update(cx, |input, cx| {
                                    input.set_value("", w, cx);
                                });
                                cx.notify();
                            })),
                    ),
            );
        } else if filtered.len() == 1 && !compact {
            content = content.child(self.render_world_card(filtered[0], true, cx));
        } else if compact {
            let mut list = col().gap_3();
            for w in filtered {
                list = list.child(self.render_world_card(w, false, cx));
            }
            content = content.child(list);
        } else {
            let mut grid = col().gap_4();
            for pair in filtered.chunks(2) {
                let mut r = div().flex().items_stretch().gap_4();
                r = r.child(self.render_world_card(pair[0], false, cx));
                if let Some(second) = pair.get(1) {
                    r = r.child(self.render_world_card(second, false, cx));
                } else {
                    r = r.child(div().flex_1().min_w_0());
                }
                grid = grid.child(r);
            }
            content = content.child(grid);
        }

        col()
            .size_full()
            .gap_0()
            .child(self.render_home_header(width, false, cx))
            .child(
                div()
                    .id("worlds")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .items_start()
                    .justify_center()
                    .child(content),
            )
            .when(self.shared().show_licenses, |d| {
                d.child(
                    row()
                        .flex_none()
                        .justify_center()
                        .px_4()
                        .py_1()
                        .bg(rgb(t.panel))
                        .border_t_1()
                        .border_color(rgb(t.line))
                        .child(self.licenses_button()),
                )
            })
    }
}

impl<T: HomeHost> PanelExt for T {}
trait PanelExt: HomeHost {
    fn render_home_header(&self, width: f32, back_to_worlds: bool, cx: &mut Context<Self>) -> Div {
        let t = self.theme();
        let narrow = width < 520.;
        let left: Div = if back_to_worlds {
            row()
                .gap_2()
                .child(
                    Button::new("form-back-home")
                        .icon(I::ArrowLeft)
                        .label("Worlds")
                        .h(px(32.))
                        .px_2p5()
                        .ghost()
                        .bg(rgb(t.control))
                        .border_1()
                        .border_color(rgb(t.line))
                        .accessibility_label("Back to worlds")
                        .on_click(cx.listener(|s, _, _, cx| {
                            if !s.shared().busy {
                                s.home_mut().form = None;
                                s.shared_mut().status.clear();
                                cx.notify();
                            }
                        })),
                )
                .child(
                    div()
                        .flex_none()
                        .text_xs()
                        .text_color(rgb(t.muted))
                        .child(I::ChevronRight),
                )
                .child(
                    div()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(rgb(t.text))
                        .child("New world"),
                )
        } else {
            brand_mark(t, self.shared().light, true)
        };

        app_header(t, left, self.header_utilities(!back_to_worlds, narrow, cx))
    }

    fn render_world_card(
        &self,
        w: &WorldEntry,
        featured_horizontal: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let t = self.theme();
        let slug = w.slug.clone();
        let name = if w.name.is_empty() {
            slug.clone()
        } else {
            w.name.clone()
        };
        let has_tiles = w
            .config_url
            .as_deref()
            .is_some_and(|u| !u.trim().is_empty());
        let has_bluemap = w
            .bluemap_url
            .as_deref()
            .is_some_and(|u| !u.trim().is_empty());
        let creator = w.created_by.clone();
        let created_date = w.created_date.clone();

        let seed = slug_hash(&slug);
        let pill_bg = if self.shared().light {
            0xffffffe6
        } else {
            0x191e24e6
        };
        let card_hover_bg = if self.shared().light {
            0xf9fcfd
        } else {
            0x1f262e
        };
        let nav_slug = slug.clone();

        let status_pill = row()
            .gap_1()
            .child(
                row()
                    .gap_1()
                    .px_2()
                    .py_0p5()
                    .rounded_full()
                    .bg(rgba(pill_bg))
                    .border_1()
                    .border_color(rgb(t.line))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(if has_tiles { t.accent } else { t.muted }))
                    .when(has_tiles, |r| r.child(I::Layers))
                    .child(if has_tiles { "Tiles" } else { "Vector only" }),
            )
            .when(has_bluemap, |r| {
                r.child(
                    row()
                        .gap_1()
                        .px_2()
                        .py_0p5()
                        .rounded_full()
                        .bg(rgba(pill_bg))
                        .border_1()
                        .border_color(rgb(t.line))
                        .text_xs()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(rgb(t.accent))
                        .child(I::Box)
                        .child("3D"),
                )
            });

        let preview = div()
            .relative()
            .overflow_hidden()
            .when(featured_horizontal, |d| {
                d.w(px(264.))
                    .h(px(144.))
                    .flex_none()
                    .border_r_1()
                    .border_color(rgb(t.line))
            })
            .when(!featured_horizontal, |d| {
                d.w_full().h(px(96.)).border_b_1().border_color(rgb(t.line))
            })
            .child(cartographic_canvas(seed, self.shared().light, has_tiles))
            .child(div().absolute().top_2p5().right_2p5().child(status_pill));

        let open_pill = div()
            .flex_none()
            .h(px(32.))
            .px_3()
            .rounded_lg()
            .bg(rgb(t.control))
            .border_1()
            .border_color(rgb(t.line))
            .flex()
            .items_center()
            .gap_1p5()
            .text_xs()
            .font_weight(FontWeight::MEDIUM)
            .text_color(rgb(t.text))
            .child("Open")
            .child(div().text_color(rgb(t.accent)).child(I::ArrowRight));

        let has_meta = creator.is_some() || created_date.is_some();

        let body = col()
            .flex_1()
            .min_w_0()
            .when(featured_horizontal && !has_meta, |d| d.justify_center())
            .when(!featured_horizontal || has_meta, |d| d.justify_between())
            .gap_3()
            .p(px(if featured_horizontal { 20. } else { 16. }))
            .child(
                row()
                    .justify_between()
                    .items_center()
                    .gap_3()
                    .child(
                        col()
                            .gap_1()
                            .flex_1()
                            .min_w_0()
                            .child(
                                div()
                                    .truncate()
                                    .when(featured_horizontal, |d| d.text_xl())
                                    .when(!featured_horizontal, |d| d.text_base())
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(t.text))
                                    .child(name),
                            )
                            .child(div().truncate().text_xs().text_color(rgb(t.muted)).child(
                                if self.shared().standalone {
                                    format!("?world={slug}")
                                } else {
                                    format!("/worlds/{slug}")
                                },
                            )),
                    )
                    .child(open_pill),
            )
            .when(has_meta, |d| {
                d.child(
                    row()
                        .flex_wrap()
                        .gap_3()
                        .pt_2()
                        .border_t_1()
                        .border_color(rgb(t.line))
                        .when_some(creator, |r, user| {
                            r.child(
                                row()
                                    .gap_1p5()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .child(I::UserRound)
                                    .child(user),
                            )
                        })
                        .when_some(created_date, |r, date| {
                            r.child(
                                row()
                                    .gap_1p5()
                                    .text_xs()
                                    .text_color(rgb(t.muted))
                                    .child(I::Clock)
                                    .child(date),
                            )
                        }),
                )
            });

        div()
            .id(SharedString::from(format!("world-card-{slug}")))
            .flex()
            .when(!featured_horizontal, |d| d.flex_col().flex_1())
            .when(featured_horizontal, |d| d.w_full())
            .min_w_0()
            .rounded_2xl()
            .bg(rgb(t.panel))
            .border_1()
            .border_color(rgb(t.line))
            .shadow(card_shadow(self.shared().light))
            .overflow_hidden()
            .cursor_pointer()
            .hover(move |d| d.border_color(rgb(t.accent)).bg(rgb(card_hover_bg)))
            .on_click(cx.listener(move |s, _, _, _| {
                if !s.shared().busy {
                    s.navigate(&s.world_url(&nav_slug));
                }
            }))
            .child(preview)
            .child(body)
    }
}
