# Catlas Geospatial API

This document is the contract for the Rust API in `packages/api_rs`. The API
is rooted at `/api`; the retired TypeScript API is not a compatibility target.

## Session

`GET`, `DELETE /api/auth/session`, and `GET /api/auth/config` manage and inspect
the current Poem `MemoryStorage` cookie session. Sessions store only the
internal numeric user ID; `GET` resolves it to a user (or returns `user: null`
when stale). Sessions are lost on restart while the API uses in-memory storage.

`GET /api/auth/oidc/login` starts a generic OpenID Connect Authorization Code flow
with PKCE. `GET /api/auth/oidc/callback` validates the provider response, including
state, nonce, PKCE, issuer, audience, signature, and expiration, then stores the
resolved internal user ID in the existing session. OIDC is enabled when its
required environment variables are configured. `OIDC_AUDIENCE` can trust an
additional ID token audience while the client ID audience remains required. The
`(issuer, subject)` pair is
stored in `core.oidc_user_identities`; email and other profile data are not
stored. The callback redirects to the configured frontend URL. The optional
`returnTo` login parameter can specify a path on that frontend, including
a map position fragment such as `/worlds/world#17/10/5`. Encode the fragment
delimiter as `%23` in the login query.

`POST /api/auth/session` is a development-only login. It accepts
`{ "userId": string }`, where the public ID is 1–128 lowercase ASCII letters,
digits, `_`, or `-`. It creates or reuses that user ID without changing an
existing display username, and returns
`{ "user": { "id": number, "userId": string, "username": string }, "usernameSetupPending": boolean }`.
The endpoint is disabled when `DEV_AUTH_ENABLED=false` and is disabled by
default in release builds.

World, viewport, and entity reads are public. World, changeset, and entity
writes require a session. Any authenticated user may edit any world, but a
changeset may only be mutated, published, or abandoned by its creator.

`GET /api/auth/session` and development login report `usernameSetupPending`.
It is true for new accounts until the user saves or skips, and false for
existing accounts and anonymous sessions. OIDC supplies the initial display
name only. Signing in again preserves the stored name.

`PATCH /api/auth/username` updates only the signed-in user's display name.
Send `{"username":"つとりんご"}` to save or `{"username":null}` to keep the
current name. Both clear the prompt and return the updated session. Names
may repeat and must contain 1–64 Unicode scalar values after trimming, with
no control characters. Missing or invalid input returns `400`, and a missing
or expired session returns `401`. Public IDs remain unchanged.

`GET /api/users/{userId}` is an unauthenticated public lookup. It returns the
same user object (without `createdAt`) or `404` when the public ID is unknown.

## Worlds

A world is an independent namespace for changesets and geospatial entities.
It has an internal numeric ID, an immutable public `slug`, a display `name`, a
creator, and a creation timestamp. Slugs are 1–64 lowercase ASCII letters or
digits separated by single hyphens and are used in API and editor URLs.

`GET /api/worlds` and `GET /api/worlds/{worldSlug}` are public. Authenticated
users create worlds with `POST /api/worlds` and
`{ "slug": "alpha", "name": "Alpha", "configUrl": "/tiles/alpha/world.json", "bluemapUrl": "/bluemap", "bluemapMap": "world" }`
(`bluemapUrl` and `bluemapMap` are optional).
The creator can update the public HTTP(S) URL or root-relative path with
`PATCH /api/worlds/{worldSlug}` using any subset of `configUrl`, `bluemapUrl`,
and `bluemapMap` (pass an empty string for `bluemapUrl` or `bluemapMap` to clear
the override). Existing worlds have no background until configured. Register URLs
after migration. Clients resolve `tiles.path` and `bluemap.url` in `world.json`
relative to the fetched document; API `bluemapUrl` / `bluemapMap` fields take
precedence over `world.json`'s `bluemap` object when set. Cross-origin hosts must
allow CORS for both files.

## Coordinates

Coordinates use X/Y/Z, with XZ as the ground plane and Y as height. Nodes store
`mc_x`, `mc_y`, and `mc_z`; PostGIS search geometry is `(mc_x, mc_z)` with SRID 0. The viewport `bbox` is `minX,minZ,maxX,maxZ`.

## Published And Draft Data

`core` contains only published entity state. `history` contains the resulting
snapshot for every published version. `derived` contains rebuildable PostGIS
geometry for published ways and multipolygon relations.

Open changesets write complete proposed parent states to `draft.nodes`,
`draft.ways`, and `draft.relations`. A parent mutation is `create`, `update`,
or `delete`; updates and deletes retain the published `base_version`. Draft
ways and relations own complete ordered child lists in `draft.way_nodes` and
`draft.relation_members`.

Entity and changeset IDs remain globally allocated. Entity IDs are allocated
from the core sequences when draft creates are staged, allowing draft-created
ways to reference draft-created nodes. Gaps left by abandoned changesets are
expected. An entity and every entity reference must belong to its changeset's
world.

## Endpoints

- `GET /api/worlds`
- `GET /api/worlds/{worldSlug}`
- `POST /api/worlds`
- `PATCH /api/worlds/{worldSlug}`
- `GET /api/worlds/{worldSlug}/viewport`
- `GET /api/worlds/{worldSlug}/changesets`
- `GET /api/worlds/{worldSlug}/history?before={id}`
- `GET /api/worlds/{worldSlug}/changesets/{id}/diff`
- `POST /api/worlds/{worldSlug}/changesets`
- `POST /api/worlds/{worldSlug}/changesets/{id}/upload`
- `POST /api/worlds/{worldSlug}/changesets/{id}/publish`
- `POST /api/worlds/{worldSlug}/changesets/{id}/abandon`
- `GET /api/worlds/{worldSlug}/nodes/{id}`
- `POST /api/worlds/{worldSlug}/nodes`
- `PATCH /api/worlds/{worldSlug}/nodes/{id}`
- `DELETE /api/worlds/{worldSlug}/nodes/{id}`
- `GET /api/worlds/{worldSlug}/ways/{id}`
- `POST /api/worlds/{worldSlug}/ways`
- `PATCH /api/worlds/{worldSlug}/ways/{id}`
- `DELETE /api/worlds/{worldSlug}/ways/{id}`
- `GET /api/worlds/{worldSlug}/relations/{id}`
- `POST /api/worlds/{worldSlug}/relations`
- `PATCH /api/worlds/{worldSlug}/relations/{id}`
- `DELETE /api/worlds/{worldSlug}/relations/{id}`

JSON fields use camelCase. Entity mutations include `changesetId`; patches and
deletes also include `expectedVersion`. Node geometry is `{x,y,z}`. Ways use an
ordered `nodeRefs` array. Relations currently support strict multipolygons made
from area ways with `outer`, `inner`, or null roles.

The public history endpoint returns up to 50 published entries in descending ID
order. The optional exclusive `before` cursor is the last ID on the previous
page. Counts include only directly versioned entities. The diff endpoint returns
404 for unpublished or out-of-world IDs. Its flat graph is keyed by
`(kind, id, after)`. Each row represents a live version on that side. Added
entities lack a before row and deleted entities lack an after row. Ordered
`members` reference other rows on the same side. A `direct` row was versioned
by this publication. An `affected` row is a direct edit or a candidate parent
whose resolved paths should be compared. Other rows supply geometry only.

Publication assigns a sequence number under the world lock. ID order and
transaction timestamps do not establish publication order. For legacy entries
(`ordered: false`), only direct edits and uniquely resolvable dependencies
are included. Missing references indicate incomplete geometry. Never substitute
current coordinates or join across a missing vertex.

![Published changes in the map viewer using sample data](changeset-viewer.png)

The changeset upload endpoint uses the changeset path parameter instead of
including `changesetId` in each item.

`POST /api/worlds/{worldSlug}/changesets/{id}/upload` stages a complete batch of
entity operations for an open changeset. Its body contains `create`, `modify`,
and `delete` groups, each with `nodes`, `ways`, and `relations` arrays. Create
entries include a negative client-local `id`; references to those IDs are
resolved to the allocated entity IDs before the draft rows are written. The
response contains `oldId`, `newId`, and `newVersion` entries for created and
modified entities grouped by entity type.

The batch is applied in one transaction. Nodes are created before ways, ways
before relations, and deletes are applied in the reverse dependency order.
Validation or database failure rolls back every operation in the batch. Upload
does not publish the changeset; clients must call the publish endpoint
separately. Uploads are not idempotent: retrying a committed create batch
allocates new entity IDs. The editor does not automatically retry an upload and
abandons the changeset when the operation fails.

Nodes and ways have no dedicated semantic type field. Their meaning and other
application-specific metadata are represented by tags.

## Publication

Publication is a single database transaction:

1. Lock and verify the open changeset and owner.
2. Serialize publication within the world and recheck all base versions.
3. Validate the world's final core-plus-draft graph and geometry.
4. Apply parent and ordered child state to core.
5. Increment each changed entity once and record resulting history snapshots.
6. Rebuild XZ way and multipolygon relation geometry.
7. Mark the changeset published and remove its draft rows.

Any failure rolls back all core, history, derived, status, and draft changes.
Abandoning an open changeset removes its drafts without touching published
state.

## Validation

- Coordinates and bbox values must be finite.
- Tags are string maps and may not contain reserved structural keys.
- Lines require at least two distinct nodes.
- Areas require a closed ring with at least three distinct nodes.
- Active ways and relations may reference only effective active entities.
- Changesets, entities, way nodes, and relation members may not cross worlds.
- Deletion is rejected while an effective active parent still references the
  entity.
- Multipolygons require at least one outer area way and valid member roles.
- Public reads never inspect draft rows and exclude logically deleted entities.

## Operations

The API binds to `HOST` and `PORT`, defaulting to `127.0.0.1:3000`. OpenAPI is
available at `/api/openapi.json` and Scalar documentation at `/docs`.
