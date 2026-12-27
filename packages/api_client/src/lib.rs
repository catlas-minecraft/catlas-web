mod error;
pub mod routes;

pub use catlas_api_types::*;
pub use error::ApiError;

use reqwest::{Client, Method, Response};
use serde::{Serialize, de::DeserializeOwned};
use url::Url;

/// Response from a credential-free public endpoint that may be fulfilled by a PWA cache.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublicResponse<T> {
    pub data: T,
    pub offline: bool,
}

#[derive(Debug, Clone)]
pub struct CatlasApiClient {
    base_url: Url,
    client: Client,
}

impl CatlasApiClient {
    /// Creates a client pointing at an API root URL (for example, `http://127.0.0.1:3000/api`).
    pub fn new(api_base_url: impl AsRef<str>) -> Result<Self, ApiError> {
        Self::with_client(api_base_url, Client::new())
    }

    /// Creates a client from a web origin (for example, `https://catlas.example`), appending `/api`.
    pub fn from_origin(origin: impl AsRef<str>) -> Result<Self, ApiError> {
        let origin = origin.as_ref().trim_end_matches('/');
        Self::new(format!("{origin}/api"))
    }

    /// Creates a client with a caller-configured `reqwest::Client`.
    pub fn with_client(api_base_url: impl AsRef<str>, client: Client) -> Result<Self, ApiError> {
        let raw = api_base_url.as_ref().trim_end_matches('/');
        let base_url = Url::parse(&format!("{raw}/"))?;
        Ok(Self { base_url, client })
    }

    pub fn base_url(&self) -> &Url {
        &self.base_url
    }

    /// Returns the browser navigation URL for starting the OIDC login flow.
    pub fn oidc_login_url(&self, return_to: Option<&str>) -> String {
        let mut url = self.endpoint_url(&["auth", "oidc", "login"]);
        if let Some(target) = return_to {
            url.query_pairs_mut()
                .append_pair(routes::QUERY_RETURN_TO, target);
        }
        url.into()
    }

    // ---- Auth ----

    pub async fn auth_config(&self) -> Result<AuthConfigInfo, ApiError> {
        self.get_json(&["auth", "config"]).await
    }

    pub async fn session(&self) -> Result<SessionInfo, ApiError> {
        self.get_json(&["auth", "session"]).await
    }

    pub async fn create_dev_session(&self, input: &CreateSession) -> Result<SessionInfo, ApiError> {
        self.send_json(Method::POST, &["auth", "session"], Some(input))
            .await
    }

    pub async fn update_username(&self, input: &UpdateUsername) -> Result<SessionInfo, ApiError> {
        self.send_json(Method::PATCH, &["auth", "username"], Some(input))
            .await
    }

    pub async fn delete_session(&self) -> Result<(), ApiError> {
        self.send_empty(Method::DELETE, &["auth", "session"], None::<&()>)
            .await
    }

    // ---- Users ----

    pub async fn get_user(&self, user_id: &str) -> Result<User, ApiError> {
        self.get_json(&["users", user_id]).await
    }

    // ---- Worlds ----

    pub async fn list_worlds(&self) -> Result<Vec<World>, ApiError> {
        self.get_json(&["worlds"]).await
    }

    /// Credential-free world list read compatible with offline PWA Service Worker caching.
    pub async fn list_worlds_public(&self) -> Result<PublicResponse<Vec<World>>, ApiError> {
        self.get_public_json(&["worlds"]).await
    }

    pub async fn get_world(&self, world_slug: &str) -> Result<World, ApiError> {
        self.get_json(&["worlds", world_slug]).await
    }

    /// Credential-free world detail read compatible with offline PWA Service Worker caching.
    pub async fn get_world_public(
        &self,
        world_slug: &str,
    ) -> Result<PublicResponse<World>, ApiError> {
        self.get_public_json(&["worlds", world_slug]).await
    }

    pub async fn create_world(&self, input: &WorldInput) -> Result<World, ApiError> {
        self.send_json(Method::POST, &["worlds"], Some(input)).await
    }

    pub async fn update_world_config(
        &self,
        world_slug: &str,
        input: &WorldConfigUpdate,
    ) -> Result<World, ApiError> {
        self.send_json(Method::PATCH, &["worlds", world_slug], Some(input))
            .await
    }

    // ---- Viewport ----

    pub async fn viewport(
        &self,
        world_slug: &str,
        bbox: [f64; 4],
        include_relations: bool,
    ) -> Result<Viewport, ApiError> {
        let [min_x, min_z, max_x, max_z] = bbox;
        let bbox_value = format!("{min_x},{min_z},{max_x},{max_z}");
        let include_value = if include_relations { "true" } else { "false" };
        let mut url = self.endpoint_url(&["worlds", world_slug, "viewport"]);
        url.query_pairs_mut()
            .append_pair(routes::QUERY_BBOX, &bbox_value)
            .append_pair(routes::QUERY_INCLUDE_RELATIONS, include_value);
        let path = self.relative_label(&url);
        let response = self
            .execute(Method::GET, url, None::<&()>, false, &path)
            .await?;
        decode_json(response, &path).await
    }

    // ---- Changesets ----
    pub async fn history(
        &self,
        world_slug: &str,
        before: Option<i64>,
    ) -> Result<Vec<HistoryEntry>, ApiError> {
        let mut url = self.endpoint_url(&["worlds", world_slug, "history"]);
        if let Some(id) = before {
            url.query_pairs_mut().append_pair("before", &id.to_string());
        }
        let path = self.relative_label(&url);
        let response = self
            .execute(Method::GET, url, None::<&()>, false, &path)
            .await?;
        decode_json(response, &path).await
    }

    pub async fn changeset_diff(
        &self,
        world_slug: &str,
        id: i64,
    ) -> Result<Vec<HistoryEntity>, ApiError> {
        self.get_json(&["worlds", world_slug, "changesets", &id.to_string(), "diff"])
            .await
    }

    pub async fn list_changesets(&self, world_slug: &str) -> Result<Vec<Changeset>, ApiError> {
        self.get_json(&["worlds", world_slug, "changesets"]).await
    }

    pub async fn create_changeset(
        &self,
        world_slug: &str,
        input: &ChangesetInput,
    ) -> Result<Changeset, ApiError> {
        self.send_json(
            Method::POST,
            &["worlds", world_slug, "changesets"],
            Some(input),
        )
        .await
    }

    pub async fn upload_changeset(
        &self,
        world_slug: &str,
        changeset_id: i64,
        input: &ChangesetUploadRequest,
    ) -> Result<ChangesetUploadDiffResult, ApiError> {
        let id = changeset_id.to_string();
        self.send_json(
            Method::POST,
            &["worlds", world_slug, "changesets", &id, "upload"],
            Some(input),
        )
        .await
    }

    pub async fn publish_changeset(
        &self,
        world_slug: &str,
        changeset_id: i64,
    ) -> Result<Changeset, ApiError> {
        let id = changeset_id.to_string();
        self.send_json(
            Method::POST,
            &["worlds", world_slug, "changesets", &id, "publish"],
            None::<&()>,
        )
        .await
    }

    pub async fn abandon_changeset(
        &self,
        world_slug: &str,
        changeset_id: i64,
    ) -> Result<(), ApiError> {
        let id = changeset_id.to_string();
        self.send_empty(
            Method::POST,
            &["worlds", world_slug, "changesets", &id, "abandon"],
            None::<&()>,
        )
        .await
    }

    // ---- Nodes ----

    pub async fn get_node(&self, world_slug: &str, id: i64) -> Result<Node, ApiError> {
        let id = id.to_string();
        self.get_json(&["worlds", world_slug, "nodes", &id]).await
    }

    pub async fn create_node(
        &self,
        world_slug: &str,
        input: &NodeInput,
    ) -> Result<IdVersion, ApiError> {
        self.send_json(Method::POST, &["worlds", world_slug, "nodes"], Some(input))
            .await
    }

    pub async fn patch_node(
        &self,
        world_slug: &str,
        id: i64,
        input: &NodePatch,
    ) -> Result<IdVersion, ApiError> {
        let id = id.to_string();
        self.send_json(
            Method::PATCH,
            &["worlds", world_slug, "nodes", &id],
            Some(input),
        )
        .await
    }

    pub async fn delete_node(
        &self,
        world_slug: &str,
        id: i64,
        input: &DeleteInput,
    ) -> Result<(), ApiError> {
        let id = id.to_string();
        self.send_empty(
            Method::DELETE,
            &["worlds", world_slug, "nodes", &id],
            Some(input),
        )
        .await
    }

    // ---- Ways ----

    pub async fn get_way(&self, world_slug: &str, id: i64) -> Result<Way, ApiError> {
        let id = id.to_string();
        self.get_json(&["worlds", world_slug, "ways", &id]).await
    }

    pub async fn create_way(
        &self,
        world_slug: &str,
        input: &WayInput,
    ) -> Result<IdVersion, ApiError> {
        self.send_json(Method::POST, &["worlds", world_slug, "ways"], Some(input))
            .await
    }

    pub async fn patch_way(
        &self,
        world_slug: &str,
        id: i64,
        input: &WayPatch,
    ) -> Result<IdVersion, ApiError> {
        let id = id.to_string();
        self.send_json(
            Method::PATCH,
            &["worlds", world_slug, "ways", &id],
            Some(input),
        )
        .await
    }

    pub async fn delete_way(
        &self,
        world_slug: &str,
        id: i64,
        input: &DeleteInput,
    ) -> Result<(), ApiError> {
        let id = id.to_string();
        self.send_empty(
            Method::DELETE,
            &["worlds", world_slug, "ways", &id],
            Some(input),
        )
        .await
    }

    // ---- Relations ----

    pub async fn get_relation(&self, world_slug: &str, id: i64) -> Result<Relation, ApiError> {
        let id = id.to_string();
        self.get_json(&["worlds", world_slug, "relations", &id])
            .await
    }

    pub async fn create_relation(
        &self,
        world_slug: &str,
        input: &RelationInput,
    ) -> Result<IdVersion, ApiError> {
        self.send_json(
            Method::POST,
            &["worlds", world_slug, "relations"],
            Some(input),
        )
        .await
    }

    pub async fn patch_relation(
        &self,
        world_slug: &str,
        id: i64,
        input: &RelationPatch,
    ) -> Result<IdVersion, ApiError> {
        let id = id.to_string();
        self.send_json(
            Method::PATCH,
            &["worlds", world_slug, "relations", &id],
            Some(input),
        )
        .await
    }

    pub async fn delete_relation(
        &self,
        world_slug: &str,
        id: i64,
        input: &DeleteInput,
    ) -> Result<(), ApiError> {
        let id = id.to_string();
        self.send_empty(
            Method::DELETE,
            &["worlds", world_slug, "relations", &id],
            Some(input),
        )
        .await
    }

    // ---- Internal helpers ----

    fn endpoint_url(&self, segments: &[&str]) -> Url {
        let mut url = self.base_url.clone();
        if let Ok(mut path) = url.path_segments_mut() {
            path.pop_if_empty();
            for segment in segments {
                path.push(segment);
            }
        }
        url
    }

    fn relative_label(&self, url: &Url) -> String {
        let base_path = self.base_url.path();
        let trimmed = url
            .path()
            .strip_prefix(base_path)
            .unwrap_or_else(|| url.path().trim_start_matches('/'));
        match url.query() {
            Some(query) => format!("{trimmed}?{query}"),
            None => trimmed.to_owned(),
        }
    }

    async fn get_json<T: DeserializeOwned>(&self, segments: &[&str]) -> Result<T, ApiError> {
        self.send_json(Method::GET, segments, None::<&()>).await
    }

    async fn get_public_json<T: DeserializeOwned>(
        &self,
        segments: &[&str],
    ) -> Result<PublicResponse<T>, ApiError> {
        let url = self.endpoint_url(segments);
        let path = self.relative_label(&url);
        let response = self
            .execute(Method::GET, url, None::<&()>, true, &path)
            .await?;
        let offline = response.headers().contains_key(routes::HEADER_OFFLINE);
        let data = decode_json(response, &path).await?;
        Ok(PublicResponse { data, offline })
    }

    async fn send_json<B: Serialize + ?Sized, T: DeserializeOwned>(
        &self,
        method: Method,
        segments: &[&str],
        body: Option<&B>,
    ) -> Result<T, ApiError> {
        let url = self.endpoint_url(segments);
        let path = self.relative_label(&url);
        let response = self.execute(method, url, body, false, &path).await?;
        decode_json(response, &path).await
    }

    async fn send_empty<B: Serialize + ?Sized>(
        &self,
        method: Method,
        segments: &[&str],
        body: Option<&B>,
    ) -> Result<(), ApiError> {
        let url = self.endpoint_url(segments);
        let path = self.relative_label(&url);
        let _ = self.execute(method, url, body, false, &path).await?;
        Ok(())
    }

    async fn execute<B: Serialize + ?Sized>(
        &self,
        method: Method,
        url: Url,
        body: Option<&B>,
        omit_credentials: bool,
        path: &str,
    ) -> Result<Response, ApiError> {
        let mut builder = self.client.request(method, url);
        #[cfg(target_arch = "wasm32")]
        if omit_credentials {
            builder = builder.fetch_credentials_omit();
        }
        #[cfg(not(target_arch = "wasm32"))]
        let _ = omit_credentials;

        if let Some(payload) = body {
            builder = builder.json(payload);
        }
        let response = builder.send().await?;
        if !response.status().is_success() {
            let status = response.status().as_u16();
            let offline = response.headers().contains_key(routes::HEADER_OFFLINE);
            let text = response.text().await.unwrap_or_default();
            return Err(ApiError::Http {
                status,
                path: path.to_owned(),
                message: text.chars().take(160).collect(),
                offline,
            });
        }
        Ok(response)
    }
}

async fn decode_json<T: DeserializeOwned>(response: Response, path: &str) -> Result<T, ApiError> {
    let text = response.text().await?;
    serde_json::from_str(&text).map_err(|source| ApiError::Decode {
        path: path.to_owned(),
        source,
    })
}

#[cfg(test)]
mod tests {
    use super::CatlasApiClient;

    #[test]
    fn builds_normalized_urls_and_encodes_login_return_to() {
        let client = CatlasApiClient::from_origin("https://catlas.example/").unwrap();
        assert_eq!(client.base_url().as_str(), "https://catlas.example/api/");
        assert_eq!(
            client.oidc_login_url(Some("/worlds/alpha#17/10/5")),
            "https://catlas.example/api/auth/oidc/login?returnTo=%2Fworlds%2Falpha%2317%2F10%2F5"
        );
        assert_eq!(
            client.oidc_login_url(None),
            "https://catlas.example/api/auth/oidc/login"
        );
        assert_eq!(
            client
                .endpoint_url(&["worlds", "alpha", "viewport"])
                .as_str(),
            "https://catlas.example/api/worlds/alpha/viewport"
        );
    }
}
