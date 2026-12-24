//! A standalone map view. No world metadata, API client or editor needed.
use catlas_map::{LayerGroup, Map, MapEvent, Marker, Point, Polygon, Polyline};
use gpui::Context;

// Keep the demo inside the origin tile, even when the source is sparse.
const CENTER: Point = Point::new(256., 256.);

pub fn attach(map: &mut Map, cx: &mut Context<Map>) {
    map.camera.center = CENTER;
    map.camera.zoom = 18.5;
    map.set_layers(layers(CENTER), cx);
    cx.subscribe_self(|map, event, cx| {
        if let MapEvent::Drag(2, position) | MapEvent::Drop(2, position) = event {
            map.set_layers(layers(*position), cx);
        }
    })
    .detach();
}
fn layers(marker: Point) -> LayerGroup {
    let mut layers = LayerGroup::default();
    layers.add(
        Polygon::layer(
            0,
            vec![
                Point::new(142., 201.),
                Point::new(181., 163.),
                Point::new(224., 176.),
                Point::new(231., 210.),
                Point::new(202., 242.),
                Point::new(161., 229.),
            ],
        )
        .color(0x70d5a7),
    );
    layers.add(
        Polyline::layer(
            1,
            vec![
                Point::new(184., 207.),
                Point::new(197., 239.),
                Point::new(230., 260.),
                marker,
                Point::new(302., 273.),
                Point::new(316., 308.),
                Point::new(371., 322.),
            ],
        )
        .weight(4.)
        .color(0xffbc53),
    );
    layers.add(Marker::layer(2, marker).color(0x91deff).draggable(true));
    layers
}
