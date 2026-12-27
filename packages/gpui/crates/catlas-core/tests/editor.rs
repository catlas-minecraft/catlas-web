use catlas_core::*;
use serde_json::json;
fn point(x: f64, z: f64) -> Point3D {
    Point3D { x, y: 0., z }
}
fn line() -> Editor {
    let mut e = Editor::default();
    e.set_mode(Some(Kind::Line));
    for i in 0..3 {
        e.vertex(Vertex::New(point(i as f64, 3.)))
    }
    e.finish();
    e
}
fn remote(version: i32) -> Graph {
    let mut g = Graph::default();
    g.put(Entity {
        id: 1,
        version,
        ..Default::default()
    });
    g
}
#[test]
fn snap_matches_javascript_on_negative_ties() {
    assert_eq!(Snap::Half.point(point(-1.25, 0.25)), point(-1., 0.5));
    assert_eq!(Snap::Integer.point(point(-0.5, 1.5)), point(0., 2.));
    assert_eq!(Snap::Free.point(point(-0.2, 0.1)), point(-0.2, 0.1));
}
#[test]
fn close_ring_and_remove_invalid_parent() {
    let mut e = Editor::default();
    e.set_mode(Some(Kind::Area));
    for p in [point(0., 0.), point(1., 0.), point(1., 2.)] {
        e.vertex(Vertex::New(p))
    }
    e.finish();
    let id = e.selected.unwrap();
    assert_eq!(e.graph().0[&id].node_refs, [-1, -2, -3, -1]);
    assert!(e.graph().validate().is_empty());
    e.edit(|g| g.delete(Id::Node(-1)));
    assert!(!e.graph().0.contains_key(&id));
    assert!(e.can_undo());
    assert!(!e.can_redo());
    e.undo();
    e.undo();
    assert!(!e.dirty());
    assert!(!e.can_undo());
    assert!(e.can_redo());
    e.redo();
    assert!(e.dirty());
    assert!(e.can_undo());
    assert!(e.can_redo());
}
#[test]
fn split_join_keep_semantic_and_shared_vertices() {
    let mut e = line();
    let w = e.selected.unwrap();
    let id = e.alloc();
    e.edit(|g| g.split(w, -2, id));
    assert_eq!(e.graph().parents(-2).count(), 2);
    e.edit(|g| g.delete(w));
    assert!(e.graph().0.contains_key(&Id::Node(-2)));
    e.undo();
    e.edit(|g| g.join(w, Id::Way(id)));
    assert_eq!(e.graph().0[&w].node_refs, [-1, -2, -3]);
    e.edit(|g| {
        g.0.get_mut(&Id::Node(-2))
            .unwrap()
            .tags
            .insert("name".into(), "station".into());
        g.delete(w)
    });
    assert_eq!(e.graph().0.len(), 1);
}
#[test]
fn insert_is_one_undo_step() {
    let mut e = line();
    let w = e.selected.unwrap();
    e.insert(w, 1, point(0.5, 3.));
    assert_eq!(e.graph().0[&w].node_refs.len(), 4);
    e.undo();
    assert_eq!(e.graph().0[&w].node_refs.len(), 3);
    e.edit(|g| g.delete(w));
    e.redo();
    assert!(e.graph().0.is_empty())
}
#[test]
fn rebase_preserves_conflicting_local_edits_and_deletions() {
    let mut e = Editor::default();
    e.rebase(remote(3));
    e.move_node(1, point(1., 5.));
    let mut incoming = remote(4);
    incoming.put(Entity {
        id: 2,
        version: 1,
        ..Default::default()
    });
    e.rebase(incoming);
    assert_eq!(e.upload_request().modify.nodes[0].expected_version, 3);
    e.undo();
    assert!(e.graph().0.contains_key(&Id::Node(2)));
    assert!(!e.dirty());
    e.edit(|g| g.delete(Id::Node(1)));
    e.rebase(remote(4));
    assert_eq!(
        serde_json::to_value(e.upload_request().delete.nodes[0]).unwrap(),
        json!({"id":1,"expectedVersion":3})
    );
}
#[test]
fn remap_graph_and_history_after_publish() {
    let mut e = line();
    let payload = e.upload_request();
    assert_eq!(payload.create.ways[0].node_refs, vec![-1, -2, -3]);
    assert!(payload.delete.relations.is_empty());
    let roundtrip = serde_json::to_string(&e).unwrap();
    e = serde_json::from_str(&roundtrip).unwrap();
    let result = ChangesetUploadDiffResult {
        nodes: (1..=3)
            .map(|i| ChangesetUploadDiffEntry {
                old_id: -i,
                new_id: i,
                new_version: 1,
            })
            .collect(),
        ways: vec![ChangesetUploadDiffEntry {
            old_id: -4,
            new_id: 1,
            new_version: 2,
        }],
        relations: vec![],
    };
    e.published(result);
    e.undo();
    assert!(!e.dirty());
    assert_eq!(e.selected, Some(Id::Way(1)));
    assert_eq!(e.graph().0[&Id::Way(1)].node_refs, [1, 2, 3]);
    assert_eq!(e.graph().0[&Id::Node(1)].version, 1);
}
#[test]
fn presets_and_reserved_keys() {
    let mut n = Entity::default();
    n.tags.insert("name".into(), "駅".into());
    let f = FEATURES.iter().find(|f| f.id == "portal.nether").unwrap();
    n.assign(f);
    assert_eq!(n.feature().unwrap().id, f.id);
    assert_eq!(n.tags["name"], "駅");
    n.tags.insert("version".into(), "bad".into());
    let mut g = Graph::default();
    g.put(n);
    assert_eq!(g.validate().len(), 1);
}
#[test]
fn registry_categories_fields_search_and_colors() {
    assert_eq!(REGISTRY.default_locale, "ja");
    assert!(
        CATEGORIES
            .iter()
            .any(|c| c.id == "transport" && c.label("ja-JP") == "交通")
    );
    let rail = FEATURES.iter().find(|f| f.id == "transport.rail").unwrap();
    assert_eq!(rail.category, "transport");
    assert_eq!(rail.label("ja-JP"), "鉄道路線");
    assert_eq!(rail.label("en-US"), "Railway line");
    assert_eq!(rail.label("fr"), "鉄道路線");
    assert_eq!(rail.primary_tag_summary(), "railway=rail");
    let colour = rail
        .editor
        .fields
        .iter()
        .find(|f| f.tag == "colour")
        .unwrap();
    assert_eq!(colour.kind, FieldKind::Text);
    assert_eq!(colour.label("ja"), "路線色");
    assert_eq!(colour.placeholder("ja"), Some("例: #4A93FF"));

    let farm = FEATURES.iter().find(|f| f.id == "facility.farm").unwrap();
    let crop = farm.editor.fields.iter().find(|f| f.tag == "crop").unwrap();
    assert_eq!(crop.kind, FieldKind::Select);
    assert!(crop.allow_unset);
    assert_eq!(crop.label("ja"), "作物");
    assert!(
        crop.options
            .iter()
            .any(|o| o.value == "wheat" && o.label("ja") == "小麦")
    );

    let transport = CATEGORIES.iter().find(|c| c.id == "transport");
    assert!(rail.matches_query("", transport));
    assert!(rail.matches_query("鉄道", transport));
    assert!(rail.matches_query("RAILWAY=RAIL", transport));
    assert!(rail.matches_query("交通", transport));
    assert!(!rail.matches_query("ポータル", transport));

    assert_eq!(parse_hex_color("#4A93FF"), Some(0x4a93ff));
    assert_eq!(parse_hex_color(" #0f8 "), Some(0x00ff88));
    assert_eq!(parse_hex_color("4A93FF"), None);
    assert_eq!(parse_hex_color("#12345"), None);
    assert_eq!(parse_hex_color("#zzzzzz"), None);
}
#[test]
fn viewport_sorts_way_nodes() {
    let data = json!({
        "nodes": [],
        "ways": [{
            "id": 9,
            "version": 1,
            "geometryKind": "line",
            "tags": {},
            "isClosed": false,
            "deletedAt": null,
            "changesetId": 1
        }],
        "wayNodes": [
            {"wayId": 9, "seq": 2, "nodeId": 7, "changesetId": 1},
            {"wayId": 9, "seq": 1, "nodeId": 8, "changesetId": 1}
        ],
        "relations": [],
        "relationMembers": []
    });
    let graph = Graph::from(serde_json::from_value::<Viewport>(data).unwrap());
    assert_eq!(graph.0[&Id::Way(9)].node_refs, [8, 7]);
    assert_eq!(graph.validate().len(), 1);
}
#[test]
fn area_finishes_on_first_vertex_and_ignores_repeated_last() {
    let mut e = Editor::default();
    e.rebase(remote(1));
    e.set_mode(Some(Kind::Area));
    e.vertex(Vertex::Existing(1));
    e.vertex(Vertex::New(point(3., 0.)));
    e.vertex(Vertex::New(point(0., 5.)));
    e.vertex(Vertex::New(point(0., 5.)));
    assert_eq!(e.draft.len(), 3);
    e.vertex(Vertex::Existing(1));
    assert_eq!(e.graph().0[&e.selected.unwrap()].node_refs, [1, -1, -2, 1]);
    assert_eq!(e.upload_request().create.nodes.len(), 2);
}

#[test]
fn draft_preview_uses_current_preset_and_matches_finished_geometry() {
    let mut e = Editor::default();
    for kind in [Kind::Node, Kind::Line] {
        e.set_mode(Some(kind));
        assert_eq!(e.draw_snap(), Some(Snap::Half));
    }
    e.set_mode(Some(Kind::Area));
    let first = Vertex::New(point(-1.35, 0.4));
    e.vertex(first);
    assert_eq!(
        e.vertex_point(first, e.draw_snap().unwrap()),
        Some(point(-1., 0.))
    );
    e.preset = Some(
        FEATURES
            .iter()
            .position(|f| f.id == "building.generic")
            .unwrap(),
    );
    let preview = e.vertex_point(e.draft[0], e.draw_snap().unwrap()).unwrap();
    assert_eq!(preview, point(-1.5, 0.5));
    e.vertex(Vertex::New(point(4., 1.)));
    e.vertex(Vertex::New(point(-1.4, 0.45)));
    assert_eq!(e.draft.len(), 2);
    e.vertex(Vertex::New(point(4., 5.)));
    e.vertex(Vertex::New(point(-1.4, 0.45)));
    assert_eq!(e.graph().0[&Id::Node(-1)].geom, preview);
    assert_eq!(
        e.graph().0[&e.selected.unwrap()].node_refs,
        [-1, -2, -3, -1]
    );
    assert_eq!(e.graph().0.len(), 4);
    e.undo();
    assert!(!e.dirty());
}

#[test]
fn drag_snap_matches_drop_for_shared_vertices_and_midpoints() {
    let mut e = line();
    let w = e.selected.unwrap();
    assert_eq!(e.drag_snap(w), Some(Snap::Half));
    assert_eq!(e.drag_snap(Id::Node(-1)), Some(Snap::Half));
    e.set_mode(Some(Kind::Area));
    e.vertex(Vertex::Existing(-1));
    e.vertex(Vertex::New(point(8., 3.)));
    e.vertex(Vertex::New(point(8., 8.)));
    e.finish();
    let area = e.selected.unwrap();
    let p = Point3D {
        x: -1.35,
        y: 4.25,
        z: 0.55,
    };
    let shared = e.drag_snap(Id::Node(-1)).unwrap();
    assert_eq!(shared, Snap::Integer);
    e.move_node(-1, p);
    assert_eq!(
        e.graph().0[&Id::Node(-1)].geom,
        Point3D {
            y: p.y,
            ..shared.point(p)
        }
    );
    for owner in [area, w] {
        let preview = e.drag_snap(owner).unwrap().point(p);
        e.insert(owner, 1, p);
        assert_eq!(e.graph().0[&e.selected.unwrap()].geom, preview);
    }
}

#[test]
fn context_line_actions_preserve_selected_tags_and_history() {
    let mut e = line();
    let a = e.selected.unwrap();
    let id = e.alloc();
    let b = Id::Way(id);
    assert!(!e.graph().can_split(a, -1));
    assert!(!e.graph().can_split(a, -3));
    assert!(e.graph().can_split(a, -2));
    e.edit(|g| g.split(a, -2, id));
    assert!(e.graph().can_join(a, b));
    assert!(!e.graph().can_join(a, a));
    e.edit(|g| {
        g.0.get_mut(&b)
            .unwrap()
            .tags
            .insert("name".into(), "Other".into());
    });
    let tags = e.graph().0[&a].tags.clone();
    e.edit(|g| g.join(a, b));
    assert_eq!(e.graph().0[&a].tags, tags);
    assert!(!e.graph().0.contains_key(&b));
    e.undo();
    assert_eq!(e.graph().0[&b].tags["name"], "Other");
    e.redo();
    assert_eq!(e.graph().0[&a].node_refs, [-1, -2, -3]);
}

#[test]
fn snapshot_restores_timeline_and_drawing() {
    let mut e = line();
    e.rebase(remote(3));
    e.move_node(1, point(12., 8.));
    e.edit(|g| g.delete(Id::Way(-4)));
    e.undo();
    e.set_mode(Some(Kind::Area));
    e.preset = Some(0);
    e.vertex(Vertex::Existing(1));
    e.vertex(Vertex::New(point(7., 8.)));
    let raw = serde_json::to_string(&e.snapshot()).unwrap();
    let mut restored = serde_json::from_str::<EditorSnapshot>(&raw)
        .unwrap()
        .restore()
        .unwrap();
    assert_eq!(
        serde_json::to_value(&e).unwrap(),
        serde_json::to_value(&restored).unwrap()
    );
    restored.rebase(remote(4));
    assert_eq!(
        restored.upload_request().modify.nodes[0].expected_version,
        3
    );
    restored.redo();
    assert!(!restored.graph().0.contains_key(&Id::Way(-4)));
    restored.undo();
    restored.undo();
    assert_eq!(restored.graph().0[&Id::Node(1)].geom, Point3D::default());
    assert_eq!(restored.alloc(), -5);
}

#[test]
fn snapshot_preserves_redo_only_drafts_and_rejects_bad_history() {
    let mut editor = line();
    editor.undo();
    assert!(!editor.dirty());
    let mut encoded = serde_json::to_value(editor.snapshot()).unwrap();
    let mut restored = serde_json::from_value::<EditorSnapshot>(encoded.clone())
        .unwrap()
        .restore()
        .unwrap();
    assert!(!restored.dirty());
    restored.redo();
    assert_eq!(restored.graph(), line().graph());
    encoded["cursor"] = json!(100);
    assert!(
        serde_json::from_value::<EditorSnapshot>(encoded)
            .unwrap()
            .restore()
            .is_none()
    );
}
