-- Assigned under the per-world publish lock. now() predates the lock, and
-- changeset IDs reflect creation. Leave ambiguous pre-migration order NULL.
CREATE SEQUENCE history.publication_seq;
ALTER TABLE core.changesets ADD COLUMN publication_order bigint UNIQUE;
CREATE INDEX node_changes ON history.node_versions (changeset_id);
CREATE INDEX way_changes ON history.way_versions (changeset_id);
CREATE INDEX relation_changes ON history.relation_versions (changeset_id);
CREATE INDEX way_parents ON history.way_node_versions (((snapshot->>'nodeId')::bigint));
CREATE INDEX relation_parents ON history.relation_member_versions
    ((snapshot->>'memberType'), ((snapshot->>'memberId')::bigint));

CREATE VIEW history.entities AS
SELECT 'node'::text kind, node_id id, version, changeset_id, snapshot FROM history.node_versions
UNION ALL SELECT 'way', way_id, version, changeset_id, snapshot FROM history.way_versions
UNION ALL SELECT 'relation', relation_id, version, changeset_id, snapshot FROM history.relation_versions;

CREATE VIEW history.edges AS
SELECT 'way'::text kind, way_id id, parent_version version, seq,
       'node'::text child, (snapshot->>'nodeId')::bigint ref, NULL::text role
FROM history.way_node_versions
UNION ALL
SELECT 'relation', relation_id, parent_version, seq, snapshot->>'memberType',
       (snapshot->>'memberId')::bigint, snapshot->>'role'
FROM history.relation_member_versions;

-- For legacy publications a directly edited entity has a reliable version
-- boundary. An unchanged referenced child is unambiguous only if there is
-- exactly one legacy version (the reference establishes its existence).
CREATE FUNCTION history.version_at(w bigint, target bigint, boundary bigint,
                                   k text, entity bigint, after_edit boolean)
RETURNS integer LANGUAGE sql STABLE AS $$
    SELECT CASE WHEN boundary IS NOT NULL THEN
        max(v.version) FILTER (WHERE c.publication_order IS NULL
            OR c.publication_order < boundary OR (after_edit AND c.id = target))
        WHEN bool_or(c.id = target) THEN
            max(v.version) FILTER (WHERE c.id = target) - (NOT after_edit)::int
        WHEN count(*) FILTER (WHERE c.publication_order IS NULL) = 1 THEN
            max(v.version) FILTER (WHERE c.publication_order IS NULL)
        END
    FROM history.entities v JOIN core.changesets c ON c.id = v.changeset_id
    WHERE v.kind = k AND v.id = entity AND c.world_id = w AND c.status = 'published'
$$;
