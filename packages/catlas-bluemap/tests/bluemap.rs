use base64::Engine as _;
use catlas_bluemap::{
    Area3D, BlueMapCamera, BlueMapEndpoints, BlueMapOverlay, BlueMapProjection, BlueMapSource,
    HIRES_VERTEX_FLOATS, HeightLookup, HiresSettings, LOWRES_VERTEX_FLOATS, Line3D, LowresSettings,
    MapSettings, Marker3D, RenderDistances, RootSettings, TileCoord, TileFormat, Vec3,
    build_overlay_meshes,
    format::{
        decode_hires_tile, lowres_png::decode_lowres_png, v3_json::decode_textures_json,
        v5_prbm::inspect_prbm_header,
    },
    format_tile_coord, hit_test, plan_visible_tiles, project_markers, resolve_y,
    triangulate_polygon_xz,
};
use catlas_map::{Camera as Camera2D, Point, Projection};

fn encode_rgba_png(width: u32, height: u32, rgba: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    {
        let mut encoder = png::Encoder::new(&mut out, width, height);
        encoder.set_color(png::ColorType::Rgba);
        encoder.set_depth(png::BitDepth::Eight);
        let mut writer = encoder.write_header().unwrap();
        writer.write_image_data(rgba).unwrap();
    }
    out
}

#[test]
fn formats_bluemap_digit_split_tile_paths() {
    assert_eq!(format_tile_coord('x', 0), "x0");
    assert_eq!(format_tile_coord('x', 5), "x5");
    assert_eq!(format_tile_coord('x', -1), "x-1");
    assert_eq!(format_tile_coord('x', 10), "x1/0");
    assert_eq!(format_tile_coord('x', -10), "x-1/0");
    assert_eq!(format_tile_coord('z', 123), "z1/2/3");
    assert_eq!(format_tile_coord('z', -456), "z-4/5/6");

    let root: RootSettings =
        serde_json::from_str(r#"{"version":"3.16","maps":["world","world_nether"]}"#).unwrap();
    let endpoints = BlueMapEndpoints::resolve(
        &BlueMapSource::new("/bluemap/", Some("world".into())),
        &root,
    )
    .unwrap();
    assert_eq!(endpoints.format(), TileFormat::V3Json);
    assert_eq!(
        endpoints.map_settings_url(),
        "/bluemap/maps/world/settings.json"
    );
    assert_eq!(
        endpoints.textures_url(),
        "/bluemap/maps/world/textures.json"
    );
    assert_eq!(
        endpoints.hires_tile_url(-10, 23),
        "/bluemap/maps/world/tiles/0/x-1/0/z2/3.json"
    );
    assert_eq!(
        endpoints.lowres_tile_url(2, -1, 0),
        "/bluemap/maps/world/tiles/2/x-1/z0.png"
    );

    let root_v5: RootSettings =
        serde_json::from_str(r#"{"version":"5.4","maps":["world"]}"#).unwrap();
    let endpoints_v5 =
        BlueMapEndpoints::resolve(&BlueMapSource::new("https://map.example", None), &root_v5)
            .unwrap();
    assert_eq!(endpoints_v5.format(), TileFormat::V5Prbm);
    assert_eq!(
        endpoints_v5.hires_tile_url(0, 0),
        "https://map.example/maps/world/tiles/0/x0/z0.prbm"
    );
}

#[test]
fn maps_world_coordinates_to_hires_and_lowres_tiles() {
    let settings: MapSettings = serde_json::from_str(
        r#"{
            "name": "world",
            "hires": {"tileSize":[32,32],"scale":[1,1],"translate":[2,2]},
            "lowres": {"tileSize":[500,500],"lodFactor":5,"lodCount":3},
            "startPos": [-248, 56],
            "skyColor": [0.49, 0.67, 1.0, 1.0],
            "ambientLight": 0.1
        }"#,
    )
    .unwrap();

    // Hires tile (0,0) covers [2, 34) x [2, 34).
    assert_eq!(settings.hires_world_origin(0, 0), (2.0, 2.0));
    assert_eq!(settings.world_to_hires_tile(2.0, 2.0), (0, 0));
    assert_eq!(settings.world_to_hires_tile(1.9, 2.0), (-1, 0));
    assert_eq!(settings.world_to_hires_tile(34.0, 33.9), (1, 0));

    // Lowres LODs: LOD 1 = 1 block/cell (500/tile), LOD 2 = 5 (2500/tile), LOD 3 = 25 (12500/tile).
    assert_eq!(settings.lowres_cell_size(1), 1.0);
    assert_eq!(settings.lowres_cell_size(2), 5.0);
    assert_eq!(settings.lowres_cell_size(3), 25.0);
    assert_eq!(settings.world_to_lowres_tile(1, -1.0, 500.0), (-1, 1));
    assert_eq!(settings.lowres_world_origin(2, -1, 1), (-2500.0, 2500.0));
}

#[test]
fn decodes_textures_atlas_and_v3_hires_json_and_v5_stub() {
    let png1 = encode_rgba_png(
        2,
        2,
        &[
            255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255, 255, 0, 0, 255,
        ],
    );
    let png2 = encode_rgba_png(
        2,
        2,
        &[
            0, 0, 255, 128, 0, 0, 255, 128, 0, 0, 255, 128, 0, 0, 255, 128,
        ],
    );
    let b64 = |raw: &[u8]| {
        format!(
            "data:image/png;base64,{}",
            base64::engine::general_purpose::STANDARD.encode(raw)
        )
    };
    let textures_json = serde_json::json!([
        {"resourcePath": "minecraft:block/stone", "color": [0.5,0.5,0.5,1.0], "halfTransparent": false, "texture": b64(&png1)},
        {"resourcePath": "minecraft:block/water", "color": [0.1,0.3,0.9,0.5], "halfTransparent": true, "texture": b64(&png2)},
    ]);
    let atlas = decode_textures_json(textures_json.to_string().as_bytes()).unwrap();
    assert_eq!(atlas.materials.len(), 2);
    assert!(!atlas.material(0).half_transparent);
    assert!(atlas.material(1).half_transparent);
    assert!(atlas.material(0).uv_rect[2] > 0.0);

    let tile_json = serde_json::json!({
        "tileGeometry": {
            "type": "BufferGeometry",
            "data": {
                "attributes": {
                    "position": { "array": [0.0, 70.0, 0.0, 0.0, 70.0, 1.0, 1.0, 70.0, 0.0, 1.0, 62.0, 1.0, 1.0, 62.0, 2.0, 2.0, 62.0, 1.0] },
                    "normal": { "array": [0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0] },
                    "color": { "array": [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 0.2, 0.5, 1.0, 0.2, 0.5, 1.0, 0.2, 0.5, 1.0] },
                    "uv": { "array": [0.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 0.0] },
                    "ao": { "array": [1.0, 1.0, 1.0, 0.9, 0.9, 0.9] },
                    "blocklight": { "array": [0.0, 0.0, 0.0, 7.5, 7.5, 7.5] },
                    "sunlight": { "array": [15.0, 15.0, 15.0, 15.0, 15.0, 15.0] }
                },
                "groups": [
                    { "materialIndex": 0, "start": 0, "count": 3 },
                    { "materialIndex": 1, "start": 3, "count": 3 }
                ]
            }
        }
    });

    let mesh = decode_hires_tile(
        TileFormat::V3Json,
        tile_json.to_string().as_bytes(),
        0,
        0,
        &HiresSettings::default(),
        &atlas,
    )
    .unwrap();
    assert_eq!(mesh.origin_x, 2.0);
    assert_eq!(mesh.origin_z, 2.0);
    assert_eq!(mesh.opaque_vertex_count(), 3);
    assert_eq!(mesh.transparent_vertex_count(), 3);
    assert_eq!(mesh.opaque.len(), 3 * HIRES_VERTEX_FLOATS);
    assert_eq!(mesh.average_y, Some(66.0));

    // BlueMap v5 PRBM header inspection & clean unsupported error.
    let prbm_bytes = [0x81u8, 0x05, 0x00, 0x00];
    let header = inspect_prbm_header(&prbm_bytes).unwrap();
    assert_eq!(header.version, 1);
    assert!(header.indexed);
    assert_eq!(header.attribute_count, 5);
    assert!(
        decode_hires_tile(
            TileFormat::V5Prbm,
            &prbm_bytes,
            0,
            0,
            &HiresSettings::default(),
            &atlas
        )
        .is_err()
    );
}

#[test]
fn decodes_lowres_png_heights_including_negative_elevation() {
    // 3x3 cells -> 3x6 RGBA PNG (top 3x3 colors, bottom 3x3 blocklight + signed 16-bit height)
    let w = 3u32;
    let d = 3u32;
    let mut rgba = vec![0u8; (w * d * 2 * 4) as usize];
    let heights: [i16; 9] = [64, 65, 66, -12, -64, 120, 70, 71, 72];
    for z in 0..d as usize {
        for x in 0..w as usize {
            let i = z * w as usize + x;
            let top = i * 4;
            rgba[top..top + 4].copy_from_slice(&[80, 140, 60, 255]);
            let bot = ((z + d as usize) * w as usize + x) * 4;
            let [hi, lo] = heights[i].to_be_bytes();
            rgba[bot..bot + 4].copy_from_slice(&[10, hi, lo, 255]);
        }
    }
    let png_bytes = encode_rgba_png(w, d * 2, &rgba);
    let settings = LowresSettings {
        tile_size: [2, 2],
        lod_factor: 5,
        lod_count: 3,
    };
    let tile = decode_lowres_png(&png_bytes, 1, 0, 0, &settings).unwrap();
    assert_eq!(tile.height_grid.sample(0.5, 0.5), Some(65.0)); // 64 + 1
    assert_eq!(tile.height_grid.sample(1.5, 1.5), Some(-63.0)); // -64 + 1
    assert_eq!(tile.height_grid.sample(2.5, 1.5), Some(121.0)); // 120 + 1
    assert_eq!(tile.vertex_count(), 2 * 2 * 6);
    assert_eq!(
        tile.vertices.len(),
        tile.vertex_count() * LOWRES_VERTEX_FLOATS
    );
}

#[test]
fn orthographic_scale_matches_target_and_stays_constant_with_depth() {
    let perspective = BlueMapCamera::default();
    let ortho = BlueMapCamera {
        projection: BlueMapProjection::Orthographic,
        ..perspective
    };
    let width = |camera: BlueMapCamera, z: f64| {
        let start = camera.target + Vec3::new(0.0, 0.0, z);
        let end = start + Vec3::new(10.0, 0.0, 0.0);
        camera.project(end).unwrap().0 - camera.project(start).unwrap().0
    };
    assert!((width(ortho, 0.0) - width(perspective, 0.0)).abs() < 1e-8);
    assert!((width(ortho, 40.0) - width(ortho, -40.0)).abs() < 1e-8);
    assert!(width(perspective, 40.0) > width(perspective, -40.0));
}

#[test]
fn orthographic_view_matches_2d_at_every_height_and_preserves_perspective_angles() {
    let mut tiles = Camera2D::new(Projection::cartesian(17.0));
    tiles.size = Point::new(1200.0, 700.0);
    tiles.center = Point::new(-250.0, 100.0);
    tiles.zoom = 19.0;
    let perspective = BlueMapCamera::from_2d(tiles, 70.0, 1.2, 0.6);
    let mut camera = BlueMapCamera {
        projection: BlueMapProjection::Orthographic,
        ..perspective
    };
    camera.orbit(100.0, -25.0);
    let point = Point::new(-226.0, 90.0);
    let screen = tiles.screen(point);
    let mut depth = 1.0;
    for y in [-60.0, 70.0, 320.0] {
        let (x, z, d) = camera.project(Vec3::new(point.x, y, point.y)).unwrap();
        assert!((x - screen.x).abs() < 1e-8);
        assert!((z - screen.y).abs() < 1e-8);
        assert!(d < depth);
        depth = d;
    }
    camera.projection = BlueMapProjection::Perspective;
    assert_eq!(camera, perspective);
}

#[test]
fn orthographic_picking_pan_and_zoom_follow_the_cursor() {
    let mut camera = BlueMapCamera {
        projection: BlueMapProjection::Orthographic,
        yaw: 0.7,
        pitch: catlas_bluemap::camera::MIN_PITCH,
        distance: 12.0,
        ..Default::default()
    };
    let point = camera.ground_point(630.0, 700.0).unwrap();
    camera.zoom_at(630.0, 700.0, 0.8);
    assert!((camera.ground_point(630.0, 700.0).unwrap() - point).length() < 1e-8);
    camera.pan_screen((630.0, 700.0), (580.0, 650.0));
    let (x, y, _) = camera.project(point).unwrap();
    assert!((x - 580.0).abs() < 1e-8);
    assert!((y - 650.0).abs() < 1e-8);
}

#[test]
fn render_distances_follow_each_world_unless_overridden() {
    let auto = RenderDistances::default();
    assert_eq!(auto.resolve(100.0, 2000.0), (100.0, 2000.0));
    assert_eq!(auto.resolve(24.0, 8000.0), (64.0, 4000.0));
    let custom = RenderDistances {
        detail: Some(192),
        terrain: None,
    };
    assert_eq!(custom.resolve(100.0, 1600.0), (192.0, 1600.0));
    let camera = BlueMapCamera::default();
    let settings = MapSettings::default();
    let plan = |distances: RenderDistances| {
        let (detail, terrain) = distances.resolve(100.0, 2000.0);
        plan_visible_tiles(&camera, &settings, detail, terrain)
    };
    let near = plan(RenderDistances {
        terrain: Some(800),
        ..custom
    });
    assert!(near.hires.len() > plan(auto).hires.len());
    assert!(near.lowres.len() < plan(custom).lowres.len());
}

#[test]
fn small_detail_tiles_fit_the_gpu_cache_and_keep_the_nearest_tiles() {
    let mut settings = MapSettings::default();
    settings.hires.tile_size = [16, 16];
    let camera = BlueMapCamera {
        target: Vec3::new(-38.0, 64.0, 26.0),
        ..Default::default()
    };
    let plan = plan_visible_tiles(&camera, &settings, 192.0, 800.0);
    assert_eq!(plan.hires.len(), 160);
    let (x, z) = settings.world_to_hires_tile(camera.target.x, camera.target.z);
    assert_eq!(plan.hires[0], (x, z));
    for dx in -4..=4 {
        for dz in -4..=4 {
            assert!(plan.hires.contains(&(x + dx, z + dz)));
        }
    }
    assert!(!plan.hires.contains(&(x + 11, z)));
}

#[test]
fn syncs_2d_and_3d_cameras_and_plans_tiles() {
    let mut cam2d = Camera2D::new(Projection::cartesian(17.0));
    cam2d.size = Point::new(1280.0, 720.0);
    cam2d.center = Point::new(120.5, -45.25);
    cam2d.zoom = 16.25;

    let cam3d = BlueMapCamera::from_2d(cam2d, 72.0, 0.0, 0.78);
    assert!((cam3d.target.x - 120.5).abs() < 1e-6);
    assert!((cam3d.target.z - -45.25).abs() < 1e-6);
    assert!((cam3d.target.y - 72.0).abs() < 1e-6);

    let (center_back, zoom_back) = cam3d.to_2d_center_and_zoom(17.0);
    assert!((center_back.x - cam2d.center.x).abs() < 1e-6);
    assert!((center_back.y - cam2d.center.y).abs() < 1e-6);
    assert!((zoom_back - cam2d.zoom).abs() < 1e-6);

    let bbox = cam3d.visible_xz_bbox();
    assert!(bbox[0] < cam3d.target.x && bbox[2] > cam3d.target.x);
    assert!(bbox[1] < cam3d.target.z && bbox[3] > cam3d.target.z);

    // Distant view uses lowres only.
    let distant_plan = plan_visible_tiles(&cam3d, &MapSettings::default(), 100.0, 1500.0);
    assert!(distant_plan.hires.is_empty());
    assert!(!distant_plan.lowres.is_empty());

    // Close-up view loads hires tiles centered on camera target plus LOD 1 lowres tiles.
    let mut close_cam = cam3d;
    close_cam.distance = 180.0;
    let plan = plan_visible_tiles(&close_cam, &MapSettings::default(), 100.0, 1500.0);
    assert!(!plan.hires.is_empty());
    assert!(!plan.lowres.is_empty());
    assert_eq!(plan.lowres[0].lod, 1);
    assert_eq!(
        plan.hires[0],
        MapSettings::default().world_to_hires_tile(close_cam.target.x, close_cam.target.z)
    );
    assert!(plan.lowres.contains(&TileCoord::new(1, 0, -1)));
}

#[test]
fn triangulates_concave_polygon_and_picks_3d_overlays() {
    // L-shaped concave polygon (6 vertices -> 4 triangles)
    let ring = [
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 10.0),
        (10.0, 10.0),
        (10.0, 20.0),
        (0.0, 20.0),
    ];
    let tris = triangulate_polygon_xz(&ring);
    assert_eq!(tris.len(), 4);

    struct FlatGround(f64);
    impl HeightLookup for FlatGround {
        fn height_at(&self, _x: f64, _z: f64) -> Option<f64> {
            Some(self.0)
        }
    }

    let ground = FlatGround(70.0);
    assert_eq!(resolve_y(0.0, 0.0, 0.0, true, 1.5, &ground), 71.5);
    assert_eq!(resolve_y(85.0, 0.0, 0.0, true, 1.5, &ground), 86.5);

    let cam = BlueMapCamera {
        target: Vec3::new(10.0, 70.0, 10.0),
        distance: 80.0,
        ..Default::default()
    };
    let overlay = BlueMapOverlay {
        markers: vec![Marker3D {
            id: 101,
            pos: Vec3::new(10.0, 0.0, 10.0),
            snap_when_zero: true,
            color: 0xffbc53,
            label: Some("Spawn".into()),
            category: None,
            selected: false,
        }],
        lines: vec![Line3D {
            id: 202,
            points: vec![Vec3::new(0.0, 70.0, 0.0), Vec3::new(30.0, 70.0, 0.0)],
            snap_when_zero: false,
            color: 0x67c4ff,
            width: 3.0,
            label: None,
            selected: false,
        }],
        areas: vec![Area3D {
            id: 303,
            ring: ring.iter().map(|&(x, z)| Vec3::new(x, 0.0, z)).collect(),
            snap_when_zero: true,
            color: 0x66d8ae,
            label: None,
            selected: false,
        }],
    };

    let meshes = build_overlay_meshes(&overlay, cam.target, &ground);
    assert!(!meshes.triangles.is_empty());
    assert!(!meshes.lines.is_empty());

    let projected = project_markers(&cam, &overlay, &ground);
    assert_eq!(projected.len(), 1);
    let m = &projected[0];
    assert_eq!(
        hit_test(&cam, m.screen_x, m.screen_y, &overlay, &ground),
        Some(101)
    );
}

#[test]
fn pick_nearest_block_inside_translated_faces() {
    use catlas_bluemap::{Ray, math::PickMesh};
    let mesh = PickMesh::new(
        &[&[
            0., 60., 0., 0., 60., 4., 4., 60., 0., 0., 65., 0., 0., 65., 4., 4., 65., 0.,
        ]],
        3,
    );
    let offset = Vec3::new(-32., 0., 16.);
    let ray = Ray {
        origin: Vec3::new(-31.5, 70., 16.5),
        dir: -Vec3::UP,
    };
    assert_eq!(
        mesh.hit(&ray, offset, 100., |_| true),
        Some((5., Vec3::new(-32., 64., 16.)))
    );
    assert_eq!(
        mesh.hit(&ray, offset, 100., |p| p.y < 65.),
        Some((10., Vec3::new(-32., 59., 16.)))
    );
    assert_eq!(mesh.hit(&ray, offset, 4., |_| true), None);
    assert_eq!(mesh.hit(&ray, Vec3::ZERO, 100., |_| true), None);

    let wall = PickMesh::new(&[&[0., 0., 0., 0., 3., 0., 0., 0., 3.]], 3);
    let ray = Ray {
        origin: Vec3::new(3., 0.5, 0.5),
        dir: Vec3::new(-1., 0., 0.),
    };
    assert_eq!(
        wall.hit(&ray, Vec3::ZERO, 10., |_| true),
        Some((3., Vec3::new(-1., 0., 0.)))
    );
}
