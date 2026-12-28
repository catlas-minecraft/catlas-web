use crate::User;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(poem_openapi::Object))]
#[cfg_attr(feature = "openapi", oai(rename_all = "camelCase"))]
pub struct World {
    pub id: i64,
    pub slug: String,
    pub name: String,
    #[serde(default)]
    pub config_url: Option<String>,
    #[serde(default)]
    pub bluemap_url: Option<String>,
    #[serde(default)]
    pub bluemap_map: Option<String>,
    pub created_at: DateTime<Utc>,
    pub created_by: User,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
#[cfg_attr(feature = "openapi", derive(poem_openapi::Object))]
#[cfg_attr(feature = "openapi", oai(rename_all = "camelCase"))]
pub struct WorldInput {
    pub slug: String,
    pub name: String,
    pub config_url: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bluemap_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bluemap_map: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
#[cfg_attr(feature = "openapi", derive(poem_openapi::Object))]
#[cfg_attr(
    feature = "openapi",
    oai(rename_all = "camelCase", deny_unknown_fields)
)]
pub struct WorldConfigUpdate {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub config_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bluemap_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bluemap_map: Option<String>,
}
