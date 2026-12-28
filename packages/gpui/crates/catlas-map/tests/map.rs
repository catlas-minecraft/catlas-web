use catlas_map::*;
fn setup() -> (Camera, TileLayer) {
    let mut c = Camera::new(Projection::cartesian(17.));
    c.size = Point::new(1024., 512.);
    (
        c,
        TileLayer::new("/tiles/world/{z}/{x}/{y}.png")
            .native_zoom_range(8..=17)
            .tile_size(512),
    )
}
#[test]
fn signed_tiles_and_edges() {
    let (mut c, l) = setup();
    let tiles = l.visible(c);
    assert_eq!(tiles.len(), 4);
    assert_eq!(l.url(tiles[0]), "/tiles/world/17/-1/-1.png");
    assert_eq!(
        tiles[0].parent().unwrap(),
        Tile {
            z: 16,
            x: -1,
            y: -1
        }
    );
    c.size.x += 1.;
    let row: Vec<_> = l.visible(c).into_iter().filter(|t| t.y == 0).collect();
    assert_eq!(row.iter().map(|t| t.x).collect::<Vec<_>>(), [-2, -1, 0, 1]);
    for pair in row.windows(2) {
        assert_eq!(l.rect(c, pair[0]).1.x, l.rect(c, pair[1]).0.x)
    }
}
#[test]
fn tile_grid_cells_clip_to_viewport_and_format_labels() {
    let (mut c, layer) = setup();
    let cells = layer.grid(c);
    assert_eq!(cells.len(), 4);
    assert_eq!(cells[0].label(), "17/-1/-1");
    assert_eq!(cells[0].world_label(), "X -512..0  Z -512..0");
    assert_eq!(cells[0].min, Point::new(0., -256.));
    assert_eq!(cells[0].max, Point::new(512., 256.));
    assert_eq!(cells[0].visible_min, Point::new(0., 0.));
    assert_eq!(cells[0].visible_max, Point::new(512., 256.));
    assert_eq!(cells[3].label(), "17/0/0");
    assert_eq!(cells[3].world_label(), "X 0..512  Z 0..512");
    assert_eq!(cells[3].visible_min, Point::new(512., 256.));
    assert_eq!(cells[3].visible_max, Point::new(1024., 512.));

    // At overzoom inside a single tile, the visible bounds clamp to the viewport.
    c.center = Point::new(256., 256.);
    c.zoom = 22.;
    let overzoom = layer.grid(c);
    assert_eq!(overzoom.len(), 1);
    assert_eq!(overzoom[0].label(), "17/0/0");
    assert_eq!(overzoom[0].visible_min, Point::new(0., 0.));
    assert_eq!(overzoom[0].visible_max, c.size);
    assert_eq!(overzoom[0].visible_size(), c.size);

    // y-up projection still normalizes min <= max.
    c.zoom = 17.;
    c.projection.y_up = true;
    for cell in layer.grid(c) {
        assert!(cell.min.x < cell.max.x);
        assert!(cell.min.y < cell.max.y);
        assert!(cell.visible_min.x < cell.visible_max.x);
        assert!(cell.visible_min.y < cell.visible_max.y);
    }

    // Zero-sized viewport yields no grid cells.
    c.size = Point::default();
    assert!(layer.grid(c).is_empty());
}
#[test]
fn zoom_out_keeps_signed_children_in_their_parent_quadrants() {
    let (mut c, layer) = setup();
    let child = Tile { z: 17, x: -5, y: 2 };
    let parent = child.ancestor(15).unwrap();
    assert_eq!(parent, Tile { z: 15, x: -2, y: 0 });
    assert_eq!(child.ancestor(17), Some(child));
    assert_eq!(child.ancestor(18), None);
    c.zoom = 15.5;
    let (a, b) = layer.rect(c, parent);
    let (lo, hi) = layer.rect(c, child);
    assert!((lo - (a + (b - a) * 0.75)).x.abs() < 1e-8);
    assert!((lo.y - (a.y + b.y) * 0.5).abs() < 1e-8);
    assert_eq!(hi.x, b.x);
}
#[test]
fn zoom_anchor_and_overzoom() {
    let (mut c, layer) = setup();
    let p = Point::new(55., 126.);
    let original = c.world(p);
    for z in [16.5, 8., 22.] {
        c.zoom_at(p, z);
        assert!((original - c.world(p)).length() < 1e-8);
        assert!((c.screen(original) - p).length() < 1e-8);
        assert_eq!(layer.visible(c)[0].z, (z as u8).min(17));
    }
    assert_eq!(layer.span(c, 16), 1024.);
    assert_eq!(layer.span(c, 8), 262144.);
}
#[test]
fn y_up_projection_preserves_screen_tile_order() {
    let (mut c, l) = setup();
    c.projection.y_up = true;
    c.center = Point::new(-1300., 1200.);
    let tiles = l.visible(c);
    assert!(tiles.iter().all(|t| t.x < 0 && t.y < 0));
    assert_eq!(c.bbox(), [-1812., 944., -788., 1456.]);
    c.pan(Point::new(1., 2.));
    assert_eq!(c.center, Point::new(-1301., 1202.));
}
#[test]
fn scene_orders_layers_and_culls_invisible_shapes() {
    let (c, _) = setup();
    let mut group = LayerGroup::default();
    group.add(Polygon::layer(
        1,
        vec![
            Point::new(-60., -80.),
            Point::new(100., -40.),
            Point::new(0., 120.),
        ],
    ));
    group.add(Polyline::layer(
        2,
        vec![Point::new(-1500., 0.), Point::new(900., 0.)],
    ));
    group.add(Marker::layer(3, Point::default()).draggable(true));
    group.add(Marker::layer(4, Point::default()).passive());
    group.add(Marker::layer(5, Point::new(1024., 125.)));
    let scene = Scene::from(group);
    assert_eq!(scene.visible(c).len(), 4);
    let hit = |x, y| scene.hit(c, c.screen(Point::new(x, y))).map(|g| g.id);
    assert_eq!(hit(0., 0.), Some(3));
    assert_eq!(hit(20., 0.), Some(2));
    assert_eq!(hit(0., 25.), Some(1));
    assert_eq!(hit(-50., 70.), None);
}
#[test]
fn custom_layer_is_addressable_by_id() {
    struct Route;
    impl Layer for Route {
        fn append(self, g: &mut LayerGroup) {
            g.add(Polyline::layer(10, vec![Point::new(-10., 0.), Point::new(10., 0.)]).weight(4.))
        }
    }
    let mut scene = Scene::default();
    let (c, _) = setup();
    scene.add_layer(Route);
    assert_eq!(scene.hit(c, c.size * 0.5).unwrap().id, 10);
    scene.remove_layer(10);
    assert!(scene.hit(c, c.size * 0.5).is_none());
}

#[test]
fn world_config_layer() {
    let config = |version, min_zoom| WorldConfig {
        version,
        tiles: Some(TileConfig {
            path: "{z}/{x}/{y}.gif".into(),
            size: 512,
            min_zoom,
            max_zoom: 17,
        }),
        bluemap: None,
    };
    let layer = config(1, 12).into_layer().unwrap();
    assert_eq!(layer.native, 12..=17);
    assert_eq!(layer.url(Tile { z: 12, x: -1, y: 2 }), "12/-1/2.gif");
    assert!(config(2, 8).into_layer().is_err());
    assert!(config(1, 18).into_layer().is_err());

    let both = WorldConfig {
        version: 1,
        tiles: Some(TileConfig {
            path: "{z}/{x}/{y}.png".into(),
            size: 512,
            min_zoom: 8,
            max_zoom: 17,
        }),
        bluemap: Some(BlueMapConfig {
            url: "/bluemap".into(),
            map: Some("world".into()),
        }),
    };
    let (tiles, bm) = both.into_sources().unwrap();
    assert!(tiles.is_some());
    assert_eq!(
        bm,
        Some(BlueMapConfig {
            url: "/bluemap".into(),
            map: Some("world".into()),
        })
    );

    let bluemap_only = WorldConfig {
        version: 1,
        tiles: None,
        bluemap: Some(BlueMapConfig {
            url: "https://bluemap.example/".into(),
            map: None,
        }),
    };
    let (tiles, bm) = bluemap_only.into_sources().unwrap();
    assert!(tiles.is_none());
    assert_eq!(
        bm,
        Some(BlueMapConfig {
            url: "https://bluemap.example/".into(),
            map: None,
        })
    );

    let empty = WorldConfig {
        version: 1,
        tiles: None,
        bluemap: None,
    };
    assert!(empty.into_sources().is_err());
}

#[test]
fn cache_deadline_matches_http_cache_policy() {
    let started = 1_000_000.;
    let now = 1_000_200.;

    // Defaults with no cache headers
    assert_eq!(
        cache_deadline(CacheHeaders::default(), 200, started, now),
        f64::INFINITY
    );
    assert_eq!(
        cache_deadline(CacheHeaders::default(), 404, started, now),
        now + 900_000.
    );

    // max-age takes precedence over Expires and s-maxage, with RFC 9111 Age correction
    assert_eq!(
        cache_deadline(
            CacheHeaders {
                cache_control: Some("public, max-age=120, s-maxage=1"),
                expires_ms: Some(Some(0.)),
                date_ms: None,
                age: Some("30"),
            },
            200,
            started,
            now,
        ),
        now + 120_000. - (30_000. + 200.)
    );

    // Quoted max-age and comma inside quoted directive value
    assert_eq!(
        cache_deadline(
            CacheHeaders {
                cache_control: Some("foo=\"a, b\", max-age=\"14400\""),
                ..Default::default()
            },
            200,
            started,
            now,
        ),
        now + 14_400_000. - 200.
    );

    // Date correction on 404 with max-age
    assert_eq!(
        cache_deadline(
            CacheHeaders {
                cache_control: Some("max-age=300"),
                date_ms: Some(now - 60_000.),
                ..Default::default()
            },
            404,
            started,
            now,
        ),
        now + 240_000.
    );

    // Expires without Cache-Control
    assert_eq!(
        cache_deadline(
            CacheHeaders {
                expires_ms: Some(Some(now + 120_000.)),
                ..Default::default()
            },
            200,
            started,
            now,
        ),
        now + 120_000. - 200.
    );

    // Invalid Expires header expires immediately
    assert_eq!(
        cache_deadline(
            CacheHeaders {
                expires_ms: Some(None),
                ..Default::default()
            },
            200,
            started,
            now,
        ),
        0.
    );

    // Non-reusable or malformed Cache-Control directives expire immediately
    for cc in [
        "no-cache",
        "no-cache=\"Set-Cookie, ETag\", max-age=300",
        "no-store",
        "private, max-age=300",
        "max-age=abc",
        "max-age=10, max-age=20",
    ] {
        assert_eq!(
            cache_deadline(
                CacheHeaders {
                    cache_control: Some(cc),
                    ..Default::default()
                },
                200,
                started,
                now,
            ),
            0.,
            "directive: {cc}"
        );
    }
}

#[test]
fn context_tile_matches_renderer() {
    let (mut c, layer) = setup();
    for (zoom, z) in [(16.9, 16), (22., 17), (7., 8)] {
        c.zoom = zoom;
        let d = layer.span(c, z);
        assert_eq!(
            layer.tile_at(c, Point::new(-0.01, d)),
            Tile { z, x: -1, y: 1 }
        );
        assert_eq!(
            layer.tile_at(c, Point::new(-d, 0.)),
            Tile { z, x: -1, y: 0 }
        );
        for tile in layer.visible(c) {
            let (a, b) = layer.rect(c, tile);
            assert_eq!(layer.tile_at(c, c.world((a + b) * 0.5)), tile);
        }
    }
}
