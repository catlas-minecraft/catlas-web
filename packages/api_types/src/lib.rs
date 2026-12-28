pub mod auth;
pub mod changesets;
pub mod common;
pub mod nullable;
pub mod viewport;
pub mod worlds;

pub use auth::{AuthConfigInfo, CreateSession, SessionInfo, UpdateUsername};
pub use changesets::{
    Changeset, ChangesetInput, ChangesetStatus, ChangesetUploadCreate, ChangesetUploadCreateNode,
    ChangesetUploadCreateRelation, ChangesetUploadCreateWay, ChangesetUploadDeleteEntity,
    ChangesetUploadDeleteGroup, ChangesetUploadDiffEntry, ChangesetUploadDiffResult,
    ChangesetUploadModify, ChangesetUploadModifyNode, ChangesetUploadModifyRelation,
    ChangesetUploadModifyWay, ChangesetUploadRequest, HistoryEntity, HistoryEntry,
};
pub use common::{
    DeleteInput, GeometryKind, IdVersion, Node, NodeInput, NodePatch, Point, Relation,
    RelationInput, RelationMember, RelationPatch, User, Way, WayInput, WayPatch,
};
pub use nullable::Nullable;
pub use viewport::{
    Viewport, ViewportNode, ViewportRelation, ViewportRelationMember, ViewportWay, ViewportWayNode,
};
pub use worlds::{World, WorldConfigUpdate, WorldInput};

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::TimeZone;
    use std::collections::BTreeMap;

    #[test]
    fn serializes_camel_case_and_nullable_consistently() {
        let created_at = chrono::Utc.with_ymd_and_hms(2026, 1, 2, 3, 4, 5).unwrap();
        let world = World {
            id: 1,
            slug: "alpha".into(),
            name: "Alpha".into(),
            config_url: None,
            bluemap_url: None,
            bluemap_map: None,
            created_at,
            created_by: User {
                id: 7,
                user_id: "alice".into(),
                username: "Alice".into(),
            },
        };
        let value = serde_json::to_value(&world).unwrap();
        assert!(value["configUrl"].is_null());
        assert_eq!(value["createdBy"]["userId"], "alice");
        let decoded: World = serde_json::from_value(value).unwrap();
        assert_eq!(decoded, world);
        let omitted: World = serde_json::from_value(serde_json::json!({
            "id": 1,
            "slug": "alpha",
            "name": "Alpha",
            "createdAt": created_at,
            "createdBy": { "id": 7, "userId": "alice", "username": "Alice" }
        }))
        .unwrap();
        assert_eq!(omitted, world);

        let empty_session = SessionInfo {
            user: Nullable(None),
            username_setup_pending: false,
        };
        let session_value = serde_json::to_value(&empty_session).unwrap();
        assert_eq!(
            session_value,
            serde_json::json!({ "user": null, "usernameSetupPending": false })
        );
        assert_eq!(
            serde_json::from_value::<SessionInfo>(session_value).unwrap(),
            empty_session
        );

        let changeset = Changeset {
            id: 12,
            status: ChangesetStatus::Published,
            comment: Nullable(Some("Add station".into())),
            created_by: User {
                id: 7,
                user_id: "alice".into(),
                username: "Alice".into(),
            },
            created_at,
            published_at: Nullable(None),
        };
        let cs_value = serde_json::to_value(&changeset).unwrap();
        assert_eq!(cs_value["status"], "published");
        assert!(cs_value["publishedAt"].is_null());
        assert_eq!(
            serde_json::from_value::<Changeset>(cs_value).unwrap(),
            changeset
        );

        let way = Way {
            id: 5,
            version: 2,
            geometry_kind: GeometryKind::Area,
            node_refs: vec![1, 2, 3, 1],
            tags: BTreeMap::from([("building".into(), "yes".into())]),
        };
        let way_value = serde_json::to_value(&way).unwrap();
        assert_eq!(way_value["geometryKind"], "area");
        assert_eq!(way_value["nodeRefs"], serde_json::json!([1, 2, 3, 1]));
        assert_eq!(serde_json::from_value::<Way>(way_value).unwrap(), way);
    }
}
