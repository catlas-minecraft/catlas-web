use gpui::{App, AssetSource, IntoElement, RenderOnce, SharedString, Styled, Window, svg};
use gpui_kit::component::IconNamed;
use std::borrow::Cow;

pub(super) struct Icons;

// Keep the asset paths and the enum in sync without linking the full icon catalog.
macro_rules! icons {
    ($($name:ident => $file:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, IntoElement)]
        pub(super) enum IconName { $($name),+ }

        impl IconNamed for IconName {
            fn path(self) -> SharedString {
                match self { $(Self::$name => concat!("icons/", $file)),+ }.into()
            }
        }

        impl AssetSource for Icons {
            fn load(&self, path: &str) -> gpui::Result<Option<Cow<'static, [u8]>>> {
                match path {
                    $(concat!("icons/", $file) => Ok(Some(Cow::Borrowed(
                        include_bytes!(concat!(env!("CATLAS_ICONS_DIR"), "/", $file))
                    )))),+,
                    _ => Ok(None),
                }
            }

            fn list(&self, prefix: &str) -> gpui::Result<Vec<SharedString>> {
                Ok([$(concat!("icons/", $file)),+].into_iter()
                    .filter(|path| path.starts_with(prefix)).map(Into::into).collect())
            }
        }
    };
}

impl RenderOnce for IconName {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        let style = window.text_style();
        svg()
            .path(self.path())
            .flex_shrink_0()
            .size(style.font_size.to_pixels(window.rem_size()))
            .text_color(style.color)
    }
}

icons! {
    Map => "map.svg",
    MapPin => "map-pin.svg",
    MousePointer2 => "mouse-pointer-2.svg",
    Pentagon => "pentagon.svg",
    Route => "route.svg",
    Plus => "plus.svg",
    Minus => "minus.svg",
    RefreshCw => "refresh-cw.svg",
    Undo2 => "undo-2.svg",
    Redo2 => "redo-2.svg",
    Layers => "layers.svg",
    Box => "box.svg",
    Compass => "compass.svg",
    Clock => "clock.svg",
    Sun => "sun.svg",
    Moon => "moon.svg",
    ArrowRight => "arrow-right.svg",
    ArrowLeft => "arrow-left.svg",
    ExternalLink => "external-link.svg",
    PanelRight => "panel-right.svg",
    Check => "check.svg",
    Trash => "trash.svg",
    Settings => "settings.svg",
    SlidersHorizontal => "sliders-horizontal.svg",
    Database => "database.svg",
    Info => "info.svg",
    Copy => "copy.svg",
    Grid3x3 => "grid-3x3.svg",
    UserRoundCheck => "user-round-check.svg",
    UserRound => "user-round.svg",
    LogOut => "log-out.svg",
    Search => "search.svg",
    ChevronRight => "chevron-right.svg",
    ChevronDown => "chevron-down.svg",
    X => "x.svg",
    Tags => "tags.svg",
    Sparkles => "sparkles.svg",
    Building2 => "building-2.svg",
    Cpu => "cpu.svg",
    Warehouse => "warehouse.svg",
    Wheat => "wheat.svg",
    Trees => "trees.svg",
    House => "house.svg",
    TrainFront => "train-front.svg",
    TrainFrontTunnel => "train-front-tunnel.svg",
    TrainTrack => "train-track.svg",
    Pencil => "pencil.svg",
    TriangleAlert => "triangle-alert.svg",
    Upload => "upload.svg",
}
