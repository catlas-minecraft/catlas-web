#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct RouteSpec {
    pub method: &'static str,
    pub path: &'static str,
}

impl RouteSpec {
    pub const fn new(method: &'static str, path: &'static str) -> Self {
        Self { method, path }
    }
}

/// All HTTP endpoints handled by `CatlasApiClient`.
pub const CLIENT_ROUTES: &[RouteSpec] = &[
    RouteSpec::new("get", "/auth/config"),
    RouteSpec::new("patch", "/auth/username"),
    RouteSpec::new("get", "/auth/session"),
    RouteSpec::new("post", "/auth/session"),
    RouteSpec::new("delete", "/auth/session"),
    RouteSpec::new("get", "/users/{userId}"),
    RouteSpec::new("get", "/worlds"),
    RouteSpec::new("post", "/worlds"),
    RouteSpec::new("get", "/worlds/{worldSlug}"),
    RouteSpec::new("patch", "/worlds/{worldSlug}"),
    RouteSpec::new("get", "/worlds/{worldSlug}/viewport"),
    RouteSpec::new("get", "/worlds/{worldSlug}/changesets"),
    RouteSpec::new("get", "/worlds/{worldSlug}/history"),
    RouteSpec::new("get", "/worlds/{worldSlug}/changesets/{id}/diff"),
    RouteSpec::new("post", "/worlds/{worldSlug}/changesets"),
    RouteSpec::new("post", "/worlds/{worldSlug}/changesets/{id}/upload"),
    RouteSpec::new("post", "/worlds/{worldSlug}/changesets/{id}/publish"),
    RouteSpec::new("post", "/worlds/{worldSlug}/changesets/{id}/abandon"),
    RouteSpec::new("get", "/worlds/{worldSlug}/nodes/{id}"),
    RouteSpec::new("post", "/worlds/{worldSlug}/nodes"),
    RouteSpec::new("patch", "/worlds/{worldSlug}/nodes/{id}"),
    RouteSpec::new("delete", "/worlds/{worldSlug}/nodes/{id}"),
    RouteSpec::new("get", "/worlds/{worldSlug}/ways/{id}"),
    RouteSpec::new("post", "/worlds/{worldSlug}/ways"),
    RouteSpec::new("patch", "/worlds/{worldSlug}/ways/{id}"),
    RouteSpec::new("delete", "/worlds/{worldSlug}/ways/{id}"),
    RouteSpec::new("get", "/worlds/{worldSlug}/relations/{id}"),
    RouteSpec::new("post", "/worlds/{worldSlug}/relations"),
    RouteSpec::new("patch", "/worlds/{worldSlug}/relations/{id}"),
    RouteSpec::new("delete", "/worlds/{worldSlug}/relations/{id}"),
];

/// Browser navigation / OIDC callback routes that are not JSON XHR calls.
pub const BROWSER_REDIRECT_ROUTES: &[RouteSpec] = &[
    RouteSpec::new("get", "/auth/oidc/login"),
    RouteSpec::new("get", "/auth/oidc/callback"),
];

pub const QUERY_BBOX: &str = "bbox";
pub const QUERY_INCLUDE_RELATIONS: &str = "includeRelations";
pub const QUERY_RETURN_TO: &str = "returnTo";
pub const HEADER_OFFLINE: &str = "x-catlas-offline";
