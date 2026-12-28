#![cfg(target_arch = "wasm32")]
pub mod icons;
use catlas_core::{Feature, Kind};
use gpui::{
    App, BoxShadow, Div, FontWeight, SharedString, div, hsla, point, prelude::*, px, rgb, rgba,
};
use gpui_kit::component::{Theme as KitTheme, ThemeMode};
use icons::IconName as I;
pub fn apply_theme(light: bool, cx: &mut App) {
    KitTheme::change(
        if light {
            ThemeMode::Light
        } else {
            ThemeMode::Dark
        },
        None,
        cx,
    );
    let t = if light { &LIGHT } else { &DARK };
    KitTheme::update(cx, |kit| {
        let primary_fg = rgb(if light { 0xffffff } else { 0x0d3027 }).into();
        let primary_hover = rgb(if light { 0x086853 } else { 0x95f1cf }).into();
        let primary_active = rgb(if light { 0x065644 } else { 0x50cfa5 }).into();
        kit.colors.primary = rgb(t.accent).into();
        kit.colors.primary_foreground = primary_fg;
        kit.colors.primary_hover = primary_hover;
        kit.colors.primary_active = primary_active;
        kit.colors.button_primary = rgb(t.accent).into();
        kit.colors.button_primary_foreground = primary_fg;
        kit.colors.button_primary_hover = primary_hover;
        kit.colors.button_primary_active = primary_active;
        kit.colors.accent = rgb(t.hover).into();
        kit.colors.accent_foreground = rgb(t.text).into();
        kit.colors.popover = rgb(t.panel).into();
        kit.colors.popover_foreground = rgb(t.text).into();
        kit.colors.border = rgb(t.line).into();
        kit.colors.input = rgb(t.line).into();
        kit.colors.ring = rgb(t.accent).into();
        kit.colors.background = rgb(t.panel).into();
        kit.colors.secondary = rgb(t.control).into();
        kit.colors.secondary_hover = rgb(t.hover).into();
        kit.colors.secondary_foreground = rgb(t.text).into();
        kit.colors.list_hover = rgb(t.hover).into();
        kit.colors.muted_foreground = rgb(t.muted).into();
        kit.colors.switch = rgb(if light { 0xc3d3da } else { 0x455464 }).into();
        kit.colors.switch_thumb = rgb(if light { 0xffffff } else { 0x101317 }).into();
    });
}

pub struct Theme {
    pub bg: u32,
    pub panel: u32,
    pub text: u32,
    pub muted: u32,
    pub control: u32,
    pub hover: u32,
    pub line: u32,
    pub accent: u32,
}
pub const DARK: Theme = Theme {
    bg: 0x101317,
    panel: 0x191e24,
    text: 0xe7eff7,
    muted: 0xa3b4c7,
    control: 0x252c34,
    hover: 0x364351,
    line: 0x303940,
    accent: 0x6ee5ba,
};
pub const LIGHT: Theme = Theme {
    bg: 0xe9eff2,
    panel: 0xffffff,
    text: 0x162932,
    muted: 0x4f6670,
    control: 0xecf2f4,
    hover: 0xdce6eb,
    line: 0xd5e1e5,
    accent: 0x087761,
};

pub fn row() -> Div {
    div().flex().items_center().gap_2()
}
pub fn col() -> Div {
    div().flex().flex_col().gap_2()
}
pub fn label(t: &'static Theme, text: impl Into<SharedString>) -> Div {
    div().text_xs().text_color(rgb(t.muted)).child(text.into())
}
pub fn floating_shadow(light: bool) -> Vec<BoxShadow> {
    if light {
        vec![
            BoxShadow {
                color: hsla(200. / 360., 0.25, 0.14, 0.12),
                offset: point(px(0.), px(6.)),
                blur_radius: px(16.),
                spread_radius: px(-4.),
                inset: false,
            },
            BoxShadow {
                color: hsla(200. / 360., 0.25, 0.14, 0.08),
                offset: point(px(0.), px(1.)),
                blur_radius: px(3.),
                spread_radius: px(0.),
                inset: false,
            },
        ]
    } else {
        vec![
            BoxShadow {
                color: hsla(0., 0., 0., 0.42),
                offset: point(px(0.), px(8.)),
                blur_radius: px(20.),
                spread_radius: px(-4.),
                inset: false,
            },
            BoxShadow {
                color: hsla(0., 0., 0., 0.28),
                offset: point(px(0.), px(1.)),
                blur_radius: px(3.),
                spread_radius: px(0.),
                inset: false,
            },
        ]
    }
}
pub fn brand_mark(t: &'static Theme, light: bool, show_label: bool) -> Div {
    let badge_bg = if light { 0x0877611a } else { 0x6ee5ba1c };
    let badge_border = if light { 0x08776138 } else { 0x6ee5ba38 };
    row()
        .gap_2()
        .child(
            div()
                .w(px(28.))
                .h(px(28.))
                .flex_none()
                .rounded_lg()
                .bg(rgba(badge_bg))
                .border_1()
                .border_color(rgba(badge_border))
                .flex()
                .items_center()
                .justify_center()
                .text_color(rgb(t.accent))
                .child(I::Map),
        )
        .when(show_label, |r| {
            r.child(
                div()
                    .text_base()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(rgb(t.text))
                    .child("Catlas"),
            )
        })
}
pub fn app_header(t: &'static Theme, left: Div, right: Div) -> Div {
    row()
        .flex_none()
        .w_full()
        .h(px(52.))
        .px_3()
        .gap_2()
        .bg(rgb(t.panel))
        .border_b_1()
        .border_color(rgb(t.line))
        .child(left.flex_1().min_w_0())
        .child(right.flex_none())
}
pub fn kind_name(kind: Kind) -> &'static str {
    match kind {
        Kind::Node => "Point",
        Kind::Line => "Line",
        Kind::Area => "Area",
    }
}

pub fn kind_icon(kind: Kind) -> I {
    match kind {
        Kind::Node => I::MapPin,
        Kind::Line => I::Route,
        Kind::Area => I::Pentagon,
    }
}

pub fn feature_icon(feature: &Feature) -> I {
    match feature.id.as_str() {
        "portal.nether" => I::Sparkles,
        "building.generic" => I::Building2,
        "facility.automatic_storage" => I::Cpu,
        "facility.storage" => I::Warehouse,
        "facility.farm" => I::Wheat,
        "facility.tree_farm" => I::Trees,
        "place.base" => I::House,
        "transport.station" => I::TrainFront,
        "transport.subway_station" | "transport.subway" => I::TrainFrontTunnel,
        "transport.rail" => I::TrainTrack,
        _ => match feature.category.as_str() {
            "portal" => I::Sparkles,
            "building" => I::Building2,
            "facility" => I::Warehouse,
            "place" => I::House,
            "transport" => I::TrainFront,
            _ => feature
                .applies_to
                .first()
                .copied()
                .map_or(I::MapPin, kind_icon),
        },
    }
}

pub fn icon_badge(t: &'static Theme, icon: I, size: f32) -> Div {
    div()
        .w(px(size))
        .h(px(size))
        .flex_none()
        .flex()
        .items_center()
        .justify_center()
        .rounded_lg()
        .bg(rgb(t.panel))
        .border_1()
        .border_color(rgb(t.line))
        .text_color(rgb(t.accent))
        .child(icon)
}
