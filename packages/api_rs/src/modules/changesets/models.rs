use crate::modules::common::types::User;
pub use catlas_api_types::{
    Changeset, ChangesetInput, ChangesetStatus, ChangesetUploadDiffEntry,
    ChangesetUploadDiffResult, ChangesetUploadRequest,
};

pub(crate) struct ChangesetRow {
    pub(crate) id: i64,
    pub(crate) status: String,
    pub(crate) comment: Option<String>,
    pub(crate) created_by_user_id: i64,
    pub(crate) created_by_user_id_public: String,
    pub(crate) created_by_username: String,
    pub(crate) created_at: chrono::DateTime<chrono::Utc>,
    pub(crate) published_at: Option<chrono::DateTime<chrono::Utc>>,
}

impl From<ChangesetRow> for Changeset {
    fn from(row: ChangesetRow) -> Self {
        Self {
            id: row.id,
            status: match row.status.as_str() {
                "open" => ChangesetStatus::Open,
                "published" => ChangesetStatus::Published,
                "abandoned" => ChangesetStatus::Abandoned,
                status => unreachable!("invalid changeset status from database: {status}"),
            },
            comment: row.comment.into(),
            created_by: User {
                id: row.created_by_user_id,
                user_id: row.created_by_user_id_public,
                username: row.created_by_username,
            },
            created_at: row.created_at,
            published_at: row.published_at.into(),
        }
    }
}
