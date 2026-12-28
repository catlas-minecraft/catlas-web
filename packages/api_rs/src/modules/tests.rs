use super::changesets::publication::publish_sync;
use super::changesets::upload::upload_sync;
use super::common::models::{
    EntityState, NewDraftMember, NewDraftNode, NewDraftRelation, NewDraftWay, NewDraftWayNode,
};
use super::common::queries::{create_way_typed, expected_version, proposed_version};
use super::common::types::{GeometryKind, Point, RelationMember, WayInput};
use super::common::validation::{validate_point, validate_tags, validate_way};
use super::viewport::queries::{bbox_geometry, parse_bbox, viewport_typed};
use crate::{
    database,
    schema::{core, draft, history},
};
use catlas_api_types::{
    ChangesetUploadCreate, ChangesetUploadCreateNode, ChangesetUploadCreateRelation,
    ChangesetUploadCreateWay, ChangesetUploadDeleteGroup, ChangesetUploadModify,
    ChangesetUploadRequest,
};
use diesel::{Connection, ExpressionMethods, QueryDsl, RunQueryDsl, insert_into};
use postgis_diesel::types::Point as PostgisPoint;

#[test]
fn validates_way_topology() {
    assert!(validate_way("line", &[1, 2]).is_ok());
    assert!(validate_way("line", &[1]).is_err());
    assert!(validate_way("area", &[1, 2, 3, 1]).is_ok());
    assert!(validate_way("area", &[1, 2, 1, 1]).is_err());
    assert!(validate_way("area", &[1, 2, 3]).is_err());
}

#[test]
fn rejects_non_finite_points_and_reserved_tags() {
    assert!(
        validate_point(&Point {
            x: 0.0,
            y: f64::NAN,
            z: 1.0
        })
        .is_err()
    );
    let mut tags = std::collections::BTreeMap::new();
    tags.insert("version".to_owned(), "user-value".to_owned());
    assert!(validate_tags(&tags).is_err());
}

#[test]
fn rejects_malformed_or_inverted_bboxes() {
    assert_eq!(parse_bbox("0,1,2,3"), Some([0.0, 1.0, 2.0, 3.0]));
    assert!(parse_bbox("0,bad,2,3").is_none());
    assert!(parse_bbox("0,1,2").is_none());
    assert!(parse_bbox("2,1,0,3").is_none());
}

#[test]
fn bbox_is_an_srid_zero_xz_polygon() {
    let polygon = bbox_geometry([1.0, 2.0, 3.0, 4.0]);
    assert_eq!(polygon.srid, Some(0));
    assert_eq!(polygon.rings[0][0], PostgisPoint::new(1.0, 2.0, Some(0)));
    assert_eq!(polygon.rings[0][2], PostgisPoint::new(3.0, 4.0, Some(0)));
    assert_eq!(polygon.rings[0].first(), polygon.rings[0].last());
}

#[test]
fn distinguishes_required_and_proposed_versions() {
    let published = EntityState {
        operation: "core".into(),
        base_version: None,
        current_version: Some(4),
    };
    assert_eq!(expected_version(&published).unwrap(), 4);
    assert_eq!(proposed_version(&published).unwrap(), 5);

    let staged = EntityState {
        operation: "update".into(),
        base_version: Some(4),
        current_version: Some(4),
    };
    assert_eq!(expected_version(&staged).unwrap(), 5);
    assert_eq!(proposed_version(&staged).unwrap(), 5);
}

#[test]
#[ignore = "requires TEST_DATABASE_URL"]
fn uploads_entities_with_local_references_and_rolls_back_as_one_transaction() {
    let database_url = crate::config::test_database_url();
    let pool = database::connect_and_migrate(database_url).expect("database setup failed");
    let mut connection = pool.get().expect("database connection failed");

    connection.test_transaction::<_, database::DatabaseError, _>(|connection| {
        let user_id = insert_into(core::users::table)
            .values((
                core::users::user_id.eq("bulk-upload-test"),
                core::users::username.eq("bulk-upload-test"),
            ))
            .returning(core::users::id)
            .get_result::<i64>(connection)?;
        let world_id = insert_into(core::worlds::table)
            .values((
                core::worlds::slug.eq("bulk-upload-test"),
                core::worlds::name.eq("Bulk Upload Test"),
                core::worlds::created_by_user_id.eq(user_id),
            ))
            .returning(core::worlds::id)
            .get_result::<i64>(connection)?;
        let changeset_id = insert_into(core::changesets::table)
            .values((
                core::changesets::status.eq("open"),
                core::changesets::created_by_user_id.eq(user_id),
                core::changesets::world_id.eq(world_id),
            ))
            .returning(core::changesets::id)
            .get_result::<i64>(connection)?;

        let result = upload_sync(
            connection,
            changeset_id,
            user_id,
            world_id,
            ChangesetUploadRequest {
                create: ChangesetUploadCreate {
                    nodes: vec![
                        ChangesetUploadCreateNode {
                            id: -1,
                            geom: Point {
                                x: 0.0,
                                y: 0.0,
                                z: 0.0,
                            },
                            tags: std::collections::BTreeMap::new(),
                        },
                        ChangesetUploadCreateNode {
                            id: -2,
                            geom: Point {
                                x: 1.0,
                                y: 0.0,
                                z: 1.0,
                            },
                            tags: std::collections::BTreeMap::new(),
                        },
                        ChangesetUploadCreateNode {
                            id: -3,
                            geom: Point {
                                x: 1.0,
                                y: 0.0,
                                z: 0.0,
                            },
                            tags: std::collections::BTreeMap::new(),
                        },
                    ],
                    ways: vec![
                        ChangesetUploadCreateWay {
                            id: -10,
                            geometry_kind: GeometryKind::Line,
                            node_refs: vec![-1, -2],
                            tags: std::collections::BTreeMap::new(),
                        },
                        ChangesetUploadCreateWay {
                            id: -20,
                            geometry_kind: GeometryKind::Area,
                            node_refs: vec![-1, -2, -3, -1],
                            tags: std::collections::BTreeMap::new(),
                        },
                    ],
                    relations: vec![ChangesetUploadCreateRelation {
                        id: -30,
                        relation_type: "multipolygon".into(),
                        members: vec![RelationMember {
                            member_type: "way".into(),
                            member_id: -20,
                            role: Some("outer".into()),
                        }],
                        tags: std::collections::BTreeMap::new(),
                    }],
                },
                modify: ChangesetUploadModify {
                    nodes: vec![],
                    ways: vec![],
                    relations: vec![],
                },
                delete: ChangesetUploadDeleteGroup {
                    nodes: vec![],
                    ways: vec![],
                    relations: vec![],
                },
            },
        )?;

        assert_eq!(result.nodes.len(), 3);
        assert_eq!(result.ways.len(), 2);
        assert_eq!(result.relations.len(), 1);
        let node_ids: std::collections::HashMap<_, _> = result
            .nodes
            .iter()
            .map(|entry| (entry.old_id, entry.new_id))
            .collect();
        let way_id = result.ways[0].new_id;
        let refs = draft::way_nodes::table
            .filter(draft::way_nodes::changeset_id.eq(changeset_id))
            .filter(draft::way_nodes::way_id.eq(way_id))
            .order_by(draft::way_nodes::seq)
            .select(draft::way_nodes::node_id)
            .load::<i64>(connection)?;
        assert_eq!(refs, vec![node_ids[&-1], node_ids[&-2]]);
        let area_way_id = result.ways[1].new_id;
        let relation_id = result.relations[0].new_id;
        let relation_member = draft::relation_members::table
            .filter(draft::relation_members::changeset_id.eq(changeset_id))
            .filter(draft::relation_members::relation_id.eq(relation_id))
            .select(draft::relation_members::member_id)
            .first::<i64>(connection)?;
        assert_eq!(relation_member, area_way_id);

        let failing_changeset_id = insert_into(core::changesets::table)
            .values((
                core::changesets::status.eq("open"),
                core::changesets::created_by_user_id.eq(user_id),
                core::changesets::world_id.eq(world_id),
            ))
            .returning(core::changesets::id)
            .get_result::<i64>(connection)?;
        let failure: Result<_, database::DatabaseError> = connection.transaction(|connection| {
            upload_sync(
                connection,
                failing_changeset_id,
                user_id,
                world_id,
                ChangesetUploadRequest {
                    create: ChangesetUploadCreate {
                        nodes: vec![ChangesetUploadCreateNode {
                            id: -3,
                            geom: Point {
                                x: 2.0,
                                y: 0.0,
                                z: 2.0,
                            },
                            tags: std::collections::BTreeMap::new(),
                        }],
                        ways: vec![ChangesetUploadCreateWay {
                            id: -11,
                            geometry_kind: GeometryKind::Line,
                            node_refs: vec![999, 999],
                            tags: std::collections::BTreeMap::new(),
                        }],
                        relations: vec![],
                    },
                    modify: ChangesetUploadModify {
                        nodes: vec![],
                        ways: vec![],
                        relations: vec![],
                    },
                    delete: ChangesetUploadDeleteGroup {
                        nodes: vec![],
                        ways: vec![],
                        relations: vec![],
                    },
                },
            )
        });
        assert!(failure.is_err());
        let staged_ids = draft::nodes::table
            .filter(draft::nodes::changeset_id.eq(failing_changeset_id))
            .select(draft::nodes::id)
            .load::<i64>(connection)?;
        assert!(staged_ids.is_empty());

        Ok(())
    });
}

#[test]
#[ignore = "requires TEST_DATABASE_URL"]
fn publishes_and_queries_a_spatial_graph() {
    let database_url = crate::config::test_database_url();
    let pool = database::connect_and_migrate(database_url).expect("database setup failed");
    let mut connection = pool.get().expect("database connection failed");

    connection.test_transaction::<_, database::DatabaseError, _>(|connection| {
        let user_id = insert_into(core::users::table)
            .values((
                core::users::user_id.eq("integration-test"),
                core::users::username.eq("integration-test"),
            ))
            .returning(core::users::id)
            .get_result::<i64>(connection)?;
        let world_id = insert_into(core::worlds::table)
            .values((
                core::worlds::slug.eq("integration-test"),
                core::worlds::name.eq("Integration Test"),
                core::worlds::created_by_user_id.eq(user_id),
            ))
            .returning(core::worlds::id)
            .get_result::<i64>(connection)?;
        let changeset_id = insert_into(core::changesets::table)
            .values((
                core::changesets::status.eq("open"),
                core::changesets::created_by_user_id.eq(user_id),
                core::changesets::world_id.eq(world_id),
            ))
            .returning(core::changesets::id)
            .get_result::<i64>(connection)?;

        let mut node_ids = Vec::new();
        for (x, z) in [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)] {
            let node_id = diesel::select(diesel::dsl::sql::<diesel::sql_types::BigInt>(
                "nextval('core.node_id_seq'::regclass)",
            ))
            .get_result::<i64>(connection)?;
            insert_into(draft::nodes::table)
                .values(NewDraftNode {
                    changeset_id,
                    id: node_id,
                    operation: "create",
                    base_version: None,
                    mc_x: Some(x),
                    mc_y: Some(0.0),
                    mc_z: Some(z),
                    tags: Some(serde_json::json!({})),
                    staged_by_user_id: user_id,
                })
                .execute(connection)?;
            node_ids.push(node_id);
        }

        let way_id = diesel::select(diesel::dsl::sql::<diesel::sql_types::BigInt>(
            "nextval('core.way_id_seq'::regclass)",
        ))
        .get_result::<i64>(connection)?;
        insert_into(draft::ways::table)
            .values(NewDraftWay {
                changeset_id,
                id: way_id,
                operation: "create",
                base_version: None,
                geometry_kind: Some("area"),
                is_closed: Some(true),
                tags: Some(serde_json::json!({})),
                staged_by_user_id: user_id,
            })
            .execute(connection)?;
        let ring = [
            node_ids[0],
            node_ids[1],
            node_ids[2],
            node_ids[3],
            node_ids[0],
        ];
        insert_into(draft::way_nodes::table)
            .values(
                ring.into_iter()
                    .enumerate()
                    .map(|(seq, node_id)| NewDraftWayNode {
                        changeset_id,
                        way_id,
                        seq: seq as i32,
                        node_id,
                    })
                    .collect::<Vec<_>>(),
            )
            .execute(connection)?;

        let relation_id = diesel::select(diesel::dsl::sql::<diesel::sql_types::BigInt>(
            "nextval('core.relation_id_seq'::regclass)",
        ))
        .get_result::<i64>(connection)?;
        insert_into(draft::relations::table)
            .values(NewDraftRelation {
                changeset_id,
                id: relation_id,
                operation: "create",
                base_version: None,
                relation_type: Some("multipolygon"),
                tags: Some(serde_json::json!({})),
                staged_by_user_id: user_id,
            })
            .execute(connection)?;
        insert_into(draft::relation_members::table)
            .values(NewDraftMember {
                changeset_id,
                relation_id,
                seq: 0,
                member_type: "way",
                member_id: way_id,
                role: Some("outer"),
            })
            .execute(connection)?;

        let world_id = core::changesets::table
            .filter(core::changesets::id.eq(changeset_id))
            .select(core::changesets::world_id)
            .first::<i64>(connection)?;
        let published = publish_sync(connection, changeset_id, user_id, world_id)?;
        assert_eq!(published.status, "published");

        for actor_ids in core::nodes::table
            .select((
                core::nodes::created_by_user_id,
                core::nodes::updated_by_user_id,
            ))
            .load::<(i64, i64)>(connection)?
            .into_iter()
            .chain(
                core::ways::table
                    .select((
                        core::ways::created_by_user_id,
                        core::ways::updated_by_user_id,
                    ))
                    .load::<(i64, i64)>(connection)?,
            )
            .chain(
                core::relations::table
                    .select((
                        core::relations::created_by_user_id,
                        core::relations::updated_by_user_id,
                    ))
                    .load::<(i64, i64)>(connection)?,
            )
        {
            assert_eq!(actor_ids, (user_id, user_id));
        }
        let snapshots = history::node_versions::table
            .filter(history::node_versions::changeset_id.eq(changeset_id))
            .select(history::node_versions::snapshot)
            .load::<serde_json::Value>(connection)?;
        assert!(!snapshots.is_empty());
        for snapshot in snapshots {
            assert_eq!(snapshot["createdByUserId"], user_id);
            assert_eq!(snapshot["updatedByUserId"], user_id);
            assert!(snapshot.get("createdBy").is_none());
            assert!(snapshot.get("updatedBy").is_none());
        }

        let viewport = viewport_typed(connection, world_id, [-1.0, -1.0, 11.0, 11.0], true)?;
        assert_eq!(viewport.nodes.len(), 4);
        assert_eq!(viewport.ways.len(), 1);
        assert_eq!(viewport.way_nodes.len(), 5);
        assert_eq!(viewport.relations.len(), 1);
        assert_eq!(viewport.relation_members.len(), 1);
        assert!(viewport.ways[0].deleted_at.is_null());
        assert_eq!(viewport.ways[0].changeset_id, changeset_id);
        use super::changesets::history::{diff, summary};
        let initial = diff(connection, world_id, changeset_id)?;
        assert_eq!(initial.len(), 6);
        assert!(initial.iter().all(|e| e.direct && e.after));
        assert_eq!(summary(connection, world_id, None)?[0].added, 6);

        // These share transaction timestamps and are published in reverse ID order.
        let open = |c: &mut database::DatabaseConnection| {
            insert_into(core::changesets::table)
                .values((
                    core::changesets::status.eq("open"),
                    core::changesets::created_by_user_id.eq(user_id),
                    core::changesets::world_id.eq(world_id),
                ))
                .returning(core::changesets::id)
                .get_result::<i64>(c)
        };
        let last = open(connection)?;
        let moved = open(connection)?;
        assert!(diff(connection, world_id, last).is_err());
        assert_eq!(summary(connection, world_id, None)?.len(), 1);
        let move_node = |c: &mut database::DatabaseConnection,
                         id,
                         version,
                         x|
         -> Result<(), database::DatabaseError> {
            insert_into(draft::nodes::table)
                .values(NewDraftNode {
                    changeset_id: id,
                    id: node_ids[0],
                    operation: "update",
                    base_version: Some(version),
                    mc_x: Some(x),
                    mc_y: Some(0.),
                    mc_z: Some(0.),
                    tags: Some(serde_json::json!({"name":format!("version {}",version+1)})),
                    staged_by_user_id: user_id,
                })
                .execute(c)?;
            publish_sync(c, id, user_id, world_id)?;
            Ok(())
        };
        move_node(connection, moved, 1, 2.)?;
        let second = diff(connection, world_id, moved)?;
        assert_eq!(second.len(), 12);
        for e in &second {
            match e.kind.as_str() {
                "node" if e.id == node_ids[0] => {
                    assert!(e.direct);
                    assert_eq!(e.geom.unwrap().x, if e.after { 2. } else { 0. });
                    if e.after {
                        assert_eq!(e.tags["name"], "version 2");
                    }
                }
                "way" => {
                    assert!(e.affected && !e.direct);
                    assert_eq!(
                        e.members.iter().map(|m| m.member_id).collect::<Vec<_>>(),
                        ring
                    );
                }
                "relation" => {
                    assert!(e.affected && !e.direct);
                    assert_eq!(e.members[0].role.as_deref(), Some("outer"));
                }
                _ => assert!(!e.affected),
            }
        }
        move_node(connection, last, 2, 4.)?;
        assert_eq!(diff(connection, world_id, moved)?, second);
        assert_eq!(diff(connection, world_id, changeset_id)?, initial);
        assert_eq!(summary(connection, world_id, None)?[0].modified, 1);
        assert_eq!(summary(connection, world_id, Some(moved))?[0].id, last);

        let delete = open(connection)?;
        insert_into(draft::relations::table)
            .values(NewDraftRelation {
                changeset_id: delete,
                id: relation_id,
                operation: "delete",
                base_version: Some(1),
                relation_type: None,
                tags: None,
                staged_by_user_id: user_id,
            })
            .execute(connection)?;
        publish_sync(connection, delete, user_id, world_id)?;
        let removed = diff(connection, world_id, delete)?;
        assert_eq!(summary(connection, world_id, None)?[0].deleted, 1);
        assert_eq!(removed.len(), 6);
        assert!(removed.iter().all(|e| !e.after));
        assert_eq!(
            removed
                .iter()
                .find(|e| e.kind == "node" && e.id == node_ids[0])
                .unwrap()
                .geom
                .unwrap()
                .x,
            4.
        );
        assert_eq!(diff(connection, world_id, moved)?, second);

        // Legacy publications have reliable per-entity versions, but the
        // relation deletion cannot order the three edits of its first vertex.
        diesel::update(core::changesets::table.filter(core::changesets::world_id.eq(world_id)))
            .set(core::changesets::publication_order.eq(None::<i64>))
            .execute(connection)?;
        let legacy = diff(connection, world_id, delete)?;
        assert!(
            !legacy
                .iter()
                .any(|e| e.kind == "node" && e.id == node_ids[0])
        );
        assert!(
            legacy
                .iter()
                .any(|e| e.kind == "way" && e.members.len() == 5)
        );
        let legacy_move = diff(connection, world_id, moved)?;
        assert_eq!(legacy_move.len(), 2);
        assert_eq!(legacy_move[0].geom.unwrap().x, 0.);
        assert_eq!(legacy_move[1].geom.unwrap().x, 2.);

        Ok(())
    });
}

#[test]
#[ignore = "requires TEST_DATABASE_URL"]
fn isolates_two_worlds_and_rejects_cross_world_references() {
    let database_url = crate::config::test_database_url();
    let pool = database::connect_and_migrate(database_url).expect("database setup failed");
    let mut connection = pool.get().expect("database connection failed");

    connection.test_transaction::<_, database::DatabaseError, _>(|connection| {
        let user_id = insert_into(core::users::table)
            .values((
                core::users::user_id.eq("world-isolation-test"),
                core::users::username.eq("world-isolation-test"),
            ))
            .returning(core::users::id)
            .get_result::<i64>(connection)?;
        let world_a = insert_into(core::worlds::table)
            .values((
                core::worlds::slug.eq("isolation-a"),
                core::worlds::name.eq("Isolation A"),
                core::worlds::created_by_user_id.eq(user_id),
            ))
            .returning(core::worlds::id)
            .get_result::<i64>(connection)?;
        let world_b = insert_into(core::worlds::table)
            .values((
                core::worlds::slug.eq("isolation-b"),
                core::worlds::name.eq("Isolation B"),
                core::worlds::created_by_user_id.eq(user_id),
            ))
            .returning(core::worlds::id)
            .get_result::<i64>(connection)?;

        let publish_node = |connection: &mut database::DatabaseConnection,
                            world_id: i64|
         -> Result<(i64, i64), database::DatabaseError> {
            let changeset_id = insert_into(core::changesets::table)
                .values((
                    core::changesets::status.eq("open"),
                    core::changesets::created_by_user_id.eq(user_id),
                    core::changesets::world_id.eq(world_id),
                ))
                .returning(core::changesets::id)
                .get_result::<i64>(connection)?;
            let node_id = diesel::select(diesel::dsl::sql::<diesel::sql_types::BigInt>(
                "nextval('core.node_id_seq'::regclass)",
            ))
            .get_result::<i64>(connection)?;
            insert_into(draft::nodes::table)
                .values(NewDraftNode {
                    changeset_id,
                    id: node_id,
                    operation: "create",
                    base_version: None,
                    mc_x: Some(1.0),
                    mc_y: Some(0.0),
                    mc_z: Some(1.0),
                    tags: Some(serde_json::json!({})),
                    staged_by_user_id: user_id,
                })
                .execute(connection)?;
            publish_sync(connection, changeset_id, user_id, world_id)?;
            Ok((changeset_id, node_id))
        };

        let (published_a, node_a) = publish_node(connection, world_a)?;
        let (_, node_b) = publish_node(connection, world_b)?;
        assert!(super::changesets::history::diff(connection, world_b, published_a).is_err());
        let viewport_a = viewport_typed(connection, world_a, [0.0, 0.0, 2.0, 2.0], false)?;
        let viewport_b = viewport_typed(connection, world_b, [0.0, 0.0, 2.0, 2.0], false)?;
        assert_eq!(
            viewport_a
                .nodes
                .iter()
                .map(|node| node.id)
                .collect::<Vec<_>>(),
            vec![node_a]
        );
        assert_eq!(
            viewport_b
                .nodes
                .iter()
                .map(|node| node.id)
                .collect::<Vec<_>>(),
            vec![node_b]
        );

        let cross_world_changeset = insert_into(core::changesets::table)
            .values((
                core::changesets::status.eq("open"),
                core::changesets::created_by_user_id.eq(user_id),
                core::changesets::world_id.eq(world_b),
            ))
            .returning(core::changesets::id)
            .get_result::<i64>(connection)?;
        let result = create_way_typed(
            connection,
            WayInput {
                changeset_id: cross_world_changeset,
                geometry_kind: GeometryKind::Line,
                node_refs: vec![node_a, node_a],
                tags: std::collections::BTreeMap::new(),
            },
            user_id,
            world_b,
        );
        assert!(result.is_err());
        Ok(())
    });
}

#[test]
fn openapi_and_serde_json_representations_match() {
    use catlas_api_types::*;
    use chrono::TimeZone;
    use poem_openapi::types::{ParseFromJSON, ToJSON};
    use std::collections::BTreeMap;

    fn normalize_rfc3339_utc(value: &mut serde_json::Value) {
        match value {
            serde_json::Value::String(text) => {
                if let Some(prefix) = text.strip_suffix("+00:00")
                    && chrono::DateTime::parse_from_rfc3339(text).is_ok()
                {
                    *text = format!("{prefix}Z");
                }
            }
            serde_json::Value::Array(items) => {
                for item in items {
                    normalize_rfc3339_utc(item);
                }
            }
            serde_json::Value::Object(map) => {
                for val in map.values_mut() {
                    normalize_rfc3339_utc(val);
                }
            }
            _ => {}
        }
    }

    fn assert_parity<T>(value: &T)
    where
        T: serde::Serialize
            + serde::de::DeserializeOwned
            + ToJSON
            + ParseFromJSON
            + PartialEq
            + std::fmt::Debug,
    {
        let serde_json = serde_json::to_value(value).expect("serde serialize");
        let oai_json = value.to_json().expect("oai serialize");
        let mut normalized_serde = serde_json.clone();
        let mut normalized_oai = oai_json.clone();
        normalize_rfc3339_utc(&mut normalized_serde);
        normalize_rfc3339_utc(&mut normalized_oai);
        assert_eq!(
            normalized_serde,
            normalized_oai,
            "JSON mismatch for {}",
            std::any::type_name::<T>()
        );
        let parsed_oai = T::parse_from_json(Some(serde_json)).expect("oai parse");
        assert_eq!(&parsed_oai, value);
        let parsed_serde: T = serde_json::from_value(oai_json).expect("serde deserialize");
        assert_eq!(&parsed_serde, value);
    }

    let ts = chrono::Utc.with_ymd_and_hms(2026, 3, 4, 5, 6, 7).unwrap();
    let user = User {
        id: 7,
        user_id: "alice".into(),
        username: "Alice".into(),
    };
    let point = Point {
        x: 1.5,
        y: 64.0,
        z: -2.25,
    };
    let tags = BTreeMap::from([("name".into(), "Station".into())]);
    let member = RelationMember {
        member_type: "way".into(),
        member_id: 10,
        role: Some("outer".into()),
    };
    let member_no_role = RelationMember {
        member_type: "way".into(),
        member_id: 11,
        role: None,
    };

    assert_parity(&AuthConfigInfo {
        oidc_enabled: true,
        developer_auth_enabled: false,
    });
    assert_parity(&CreateSession {
        user_id: "dev_user".into(),
    });
    assert_parity(&SessionInfo {
        username_setup_pending: false,
        user: Nullable(None),
    });
    assert_parity(&SessionInfo {
        username_setup_pending: false,
        user: Nullable(Some(user.clone())),
    });
    assert_parity(&user);
    assert_parity(&point);
    assert_parity(&Node {
        id: 1,
        version: 2,
        geom: point,
        tags: tags.clone(),
    });
    assert_parity(&Way {
        id: 2,
        version: 3,
        geometry_kind: GeometryKind::Area,
        node_refs: vec![1, 2, 3, 1],
        tags: tags.clone(),
    });
    assert_parity(&Relation {
        id: 3,
        version: 1,
        relation_type: "multipolygon".into(),
        tags: tags.clone(),
    });
    assert_parity(&NodeInput {
        changeset_id: 4,
        geom: point,
        tags: tags.clone(),
    });
    assert_parity(&NodePatch {
        changeset_id: 4,
        expected_version: 2,
        geom: point,
        tags: tags.clone(),
    });
    assert_parity(&WayInput {
        changeset_id: 4,
        geometry_kind: GeometryKind::Line,
        node_refs: vec![1, 2],
        tags: tags.clone(),
    });
    assert_parity(&WayPatch {
        changeset_id: 4,
        expected_version: 3,
        geometry_kind: GeometryKind::Area,
        node_refs: vec![1, 2, 3, 1],
        tags: tags.clone(),
    });
    assert_parity(&member);
    assert_parity(&member_no_role);
    assert_parity(&RelationInput {
        changeset_id: 4,
        relation_type: "multipolygon".into(),
        members: vec![member.clone(), member_no_role.clone()],
        tags: tags.clone(),
    });
    assert_parity(&RelationPatch {
        changeset_id: 4,
        expected_version: 1,
        relation_type: "multipolygon".into(),
        members: vec![member.clone()],
        tags: tags.clone(),
    });
    assert_parity(&DeleteInput {
        changeset_id: 4,
        expected_version: 2,
    });
    assert_parity(&IdVersion { id: 9, version: 4 });
    assert_parity(&World {
        id: 1,
        slug: "alpha".into(),
        name: "Alpha".into(),
        config_url: Some("/tiles/alpha/world.json".into()),
        bluemap_url: Some("/bluemap".into()),
        bluemap_map: Some("world".into()),
        created_at: ts,
        created_by: user.clone(),
    });
    assert_parity(&World {
        id: 2,
        slug: "beta".into(),
        name: "Beta".into(),
        config_url: None,
        bluemap_url: None,
        bluemap_map: None,
        created_at: ts,
        created_by: user.clone(),
    });
    assert_parity(&WorldInput {
        slug: "alpha".into(),
        name: "Alpha".into(),
        config_url: "/tiles/alpha/world.json".into(),
        bluemap_url: Some("/bluemap".into()),
        bluemap_map: Some("world".into()),
    });
    assert_parity(&WorldConfigUpdate {
        config_url: Some("https://example.org/world.json".into()),
        bluemap_url: Some("/bluemap".into()),
        bluemap_map: Some("world".into()),
    });
    assert_parity(&Viewport {
        nodes: vec![ViewportNode {
            id: 1,
            version: 1,
            geom: point,
            tags: tags.clone(),
            deleted_at: Nullable(None),
            changeset_id: 4,
        }],
        ways: vec![ViewportWay {
            id: 2,
            version: 1,
            geometry_kind: GeometryKind::Line,
            tags: tags.clone(),
            is_closed: false,
            deleted_at: Nullable(Some(ts)),
            changeset_id: 4,
        }],
        way_nodes: vec![ViewportWayNode {
            way_id: 2,
            seq: 0,
            node_id: 1,
            changeset_id: 4,
        }],
        relations: vec![ViewportRelation {
            id: 3,
            version: 1,
            relation_type: "multipolygon".into(),
            tags: tags.clone(),
            deleted_at: Nullable(None),
            changeset_id: 4,
        }],
        relation_members: vec![ViewportRelationMember {
            relation_id: 3,
            seq: 0,
            member_type: "way".into(),
            member_id: 2,
            role: Nullable(Some("outer".into())),
            changeset_id: 4,
        }],
    });
    assert_parity(&ChangesetInput {
        comment: Some("update".into()),
    });
    assert_parity(&ChangesetInput { comment: None });
    assert_parity(&Changeset {
        id: 4,
        status: ChangesetStatus::Open,
        comment: Nullable(None),
        created_by: user.clone(),
        created_at: ts,
        published_at: Nullable(None),
    });
    assert_parity(&Changeset {
        id: 5,
        status: ChangesetStatus::Published,
        comment: Nullable(Some("done".into())),
        created_by: user,
        created_at: ts,
        published_at: Nullable(Some(ts)),
    });
    assert_parity(&ChangesetUploadRequest {
        create: ChangesetUploadCreate {
            nodes: vec![ChangesetUploadCreateNode {
                id: -1,
                geom: point,
                tags: tags.clone(),
            }],
            ways: vec![ChangesetUploadCreateWay {
                id: -2,
                geometry_kind: GeometryKind::Line,
                node_refs: vec![-1, 1],
                tags: tags.clone(),
            }],
            relations: vec![ChangesetUploadCreateRelation {
                id: -3,
                relation_type: "multipolygon".into(),
                members: vec![member.clone()],
                tags: tags.clone(),
            }],
        },
        modify: ChangesetUploadModify {
            nodes: vec![ChangesetUploadModifyNode {
                id: 1,
                expected_version: 1,
                geom: point,
                tags: tags.clone(),
            }],
            ways: vec![ChangesetUploadModifyWay {
                id: 2,
                expected_version: 1,
                geometry_kind: GeometryKind::Area,
                node_refs: vec![1, 2, 3, 1],
                tags: tags.clone(),
            }],
            relations: vec![ChangesetUploadModifyRelation {
                id: 3,
                expected_version: 1,
                relation_type: "multipolygon".into(),
                members: vec![member],
                tags,
            }],
        },
        delete: ChangesetUploadDeleteGroup {
            nodes: vec![ChangesetUploadDeleteEntity {
                id: 10,
                expected_version: 1,
            }],
            ways: vec![ChangesetUploadDeleteEntity {
                id: 11,
                expected_version: 2,
            }],
            relations: vec![ChangesetUploadDeleteEntity {
                id: 12,
                expected_version: 3,
            }],
        },
    });
    assert_parity(&ChangesetUploadDiffResult {
        nodes: vec![ChangesetUploadDiffEntry {
            old_id: -1,
            new_id: 100,
            new_version: 1,
        }],
        ways: vec![],
        relations: vec![],
    });
}

#[test]
fn openapi_spec_matches_client_routes_and_query_params() {
    use catlas_api_client::routes;
    use std::collections::BTreeSet;

    let spec: serde_json::Value =
        serde_json::from_str(&crate::openapi_service().spec()).expect("valid openapi spec");
    let paths = spec["paths"].as_object().expect("openapi paths object");

    let mut actual_routes = BTreeSet::new();
    for (path, methods) in paths {
        for (method, _) in methods.as_object().expect("path item object") {
            if matches!(
                method.as_str(),
                "get" | "post" | "put" | "patch" | "delete" | "head" | "options"
            ) {
                actual_routes.insert((method.clone(), path.clone()));
            }
        }
    }

    let expected_routes: BTreeSet<(String, String)> = routes::CLIENT_ROUTES
        .iter()
        .chain(routes::BROWSER_REDIRECT_ROUTES.iter())
        .map(|route| (route.method.to_owned(), route.path.to_owned()))
        .collect();

    assert_eq!(actual_routes, expected_routes);

    let query_names = |path: &str, method: &str| -> BTreeSet<String> {
        paths[path][method]["parameters"]
            .as_array()
            .expect("parameters array")
            .iter()
            .filter(|param| param["in"] == "query")
            .map(|param| param["name"].as_str().expect("param name").to_owned())
            .collect()
    };

    assert_eq!(
        query_names("/worlds/{worldSlug}/viewport", "get"),
        BTreeSet::from([
            routes::QUERY_BBOX.to_owned(),
            routes::QUERY_INCLUDE_RELATIONS.to_owned(),
        ])
    );
    assert!(
        query_names("/auth/oidc/login", "get").contains(routes::QUERY_RETURN_TO),
        "OIDC login endpoint must expose returnTo query param"
    );
}

#[tokio::test]
async fn client_communicates_with_local_poem_server() {
    use catlas_api_client::{AuthConfigInfo, CatlasApiClient};
    use poem::{
        EndpointExt, Route, Server,
        listener::{Acceptor, Listener, TcpListener},
        session::{CookieConfig, MemoryStorage, ServerSession},
    };

    let auth_state = crate::modules::auth::AuthState::from_config(&crate::config::AuthConfig {
        developer_auth_enabled: true,
        oidc_issuer_url: None,
        oidc_client_id: None,
        oidc_client_secret: None,
        oidc_redirect_uri: None,
        oidc_audience: None,
        oidc_post_login_redirect_uri: "http://127.0.0.1:5173/".into(),
        oidc_scopes: vec![],
    })
    .await
    .expect("auth state");

    let app = Route::new()
        .nest("/api", crate::openapi_service())
        .with(ServerSession::new(
            CookieConfig::default().secure(false),
            MemoryStorage::new(),
        ))
        .data(auth_state);

    let acceptor = TcpListener::bind("127.0.0.1:0")
        .into_acceptor()
        .await
        .expect("bind test listener");
    let addr = acceptor.local_addr()[0].clone();
    let origin = format!("http://{addr}").replace("socket://", "");

    let server = tokio::spawn(async move {
        let _ = Server::new_with_acceptor(acceptor).run(app).await;
    });

    let client = CatlasApiClient::from_origin(&origin).expect("build client");
    let config = client.auth_config().await.expect("GET /api/auth/config");
    assert_eq!(
        config,
        AuthConfigInfo {
            oidc_enabled: false,
            developer_auth_enabled: true,
        }
    );
    client
        .delete_session()
        .await
        .expect("DELETE /api/auth/session");

    server.abort();
}

#[test]
fn display_name_validation() {
    use catlas_api_types::UpdateUsername;
    assert!(UpdateUsername::valid_name(&"駅".repeat(64)));
    for invalid in ["", "  ", "a\nb", "\tcat", &"駅".repeat(65)] {
        assert!(!UpdateUsername::valid_name(invalid));
    }
}

#[tokio::test]
#[ignore = "requires TEST_DATABASE_URL"]
async fn username_setup_and_rename() {
    use poem::{
        EndpointExt, Route,
        http::StatusCode,
        session::{CookieConfig, MemoryStorage, ServerSession},
        test::TestClient,
    };
    use serde_json::json;
    let pool = database::connect_and_migrate(crate::config::test_database_url()).unwrap();
    let client = TestClient::new(
        Route::new()
            .nest("/api", crate::openapi_service())
            .with(ServerSession::new(
                CookieConfig::default(),
                MemoryStorage::new(),
            ))
            .data(pool)
            .data(super::auth::AuthState::for_tests()),
    );
    let path = "/api/auth/username";
    client
        .patch(path)
        .body_json(&json!({"username":"a"}))
        .send()
        .await
        .assert_status(StatusCode::UNAUTHORIZED);
    for skip in [true, false] {
        let public_id = uuid::Uuid::new_v4().to_string();
        let login = json!({"userId":public_id});
        let response = client
            .post("/api/auth/session")
            .body_json(&login)
            .send()
            .await;
        let cookie = response.0.headers()["set-cookie"]
            .to_str()
            .unwrap()
            .split(';')
            .next()
            .unwrap()
            .to_owned();
        let mut expected = response
            .0
            .into_body()
            .into_json::<serde_json::Value>()
            .await
            .unwrap();
        assert_eq!(expected["usernameSetupPending"], true);
        for invalid in [
            json!({}),
            json!({"username":" "}),
            json!({"username":"test","userId":"other"}),
        ] {
            client
                .patch(path)
                .header("cookie", &cookie)
                .body_json(&invalid)
                .send()
                .await
                .assert_status(StatusCode::BAD_REQUEST);
        }
        expected["usernameSetupPending"] = json!(false);
        for value in [if skip { None } else { Some(" 地図 ") }, Some("同名")] {
            if let Some(name) = value {
                expected["user"]["username"] = json!(name.trim());
            }
            client
                .patch(path)
                .header("cookie", &cookie)
                .body_json(&json!({"username":value}))
                .send()
                .await
                .assert_json(expected.clone())
                .await;
            client
                .get("/api/auth/session")
                .header("cookie", &cookie)
                .send()
                .await
                .assert_json(expected.clone())
                .await;
        }
        client
            .post("/api/auth/session")
            .body_json(&login)
            .send()
            .await
            .assert_json(expected.clone())
            .await;
        client
            .get(format!("/api/users/{public_id}"))
            .send()
            .await
            .assert_json(expected["user"].clone())
            .await;
    }
}
