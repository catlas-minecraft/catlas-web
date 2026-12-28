#[path = "../src/history_graph.rs"]
mod history_graph;
use catlas_api_client::HistoryEntity;
use history_graph::changes;
use serde_json::json;

fn graph() -> Vec<HistoryEntity> {
    let mut rows = vec![];
    for after in [false, true] {
        for (kind, id, members) in [
            ("node", 1, json!([])),
            ("node", 2, json!([])),
            (
                "way",
                1,
                json!([{"memberType":"node","memberId":2},{"memberType":"node","memberId":1}]),
            ),
            (
                "relation",
                1,
                json!([{"memberType":"way","memberId":1,"role":"outer"}]),
            ),
        ] {
            let changed = kind == "node" && id == 1;
            rows.push(serde_json::from_value(json!({
                "kind":kind,"id":id,"after":after,"version":if changed && after{2}else{1},
                "direct":changed,"affected":id==1,"members":members,"tags":{},
                "geom":(kind=="node").then(||json!({"x":if changed && after{10}else{id},"y":0,"z":0}))
            })).unwrap());
        }
    }
    rows
}

#[test]
fn node_motion_changes_parent_paths_but_tag_edits_do_not() {
    let mut rows = graph();
    let result = changes(&rows);
    assert_eq!(result.len(), 3);
    for change in result.iter().filter(|c| !c.entity().direct) {
        assert_eq!(change.action(), "~ Reshaped");
        let before = &change.before.as_ref().unwrap().paths[0];
        let after = &change.after.as_ref().unwrap().paths[0];
        assert_eq!((before[0].x, before[1].x), (2., 1.));
        assert_eq!((after[0].x, after[1].x), (2., 10.));
    }
    for r in &mut rows {
        if r.after && r.direct {
            r.geom.as_mut().unwrap().x = 1.;
            r.tags.insert("name".into(), "Renamed".into());
        }
    }
    assert_eq!(changes(&rows).len(), 1);
}

#[test]
fn missing_reference_never_uses_the_other_side() {
    let mut rows = graph();
    rows.retain(|r| !(r.after && r.id == 2));
    let result = changes(&rows);
    for change in result.iter().filter(|c| !c.entity().direct) {
        let after = change.after.as_ref().unwrap();
        assert!(after.incomplete && after.paths.is_empty());
        assert!(!change.before.as_ref().unwrap().incomplete);
    }
    rows.retain(|r| !r.after);
    assert_eq!(changes(&rows)[0].action(), "- Deleted");
    for r in &mut rows {
        r.after = true;
    }
    assert_eq!(changes(&rows)[0].action(), "+ Added");
}
