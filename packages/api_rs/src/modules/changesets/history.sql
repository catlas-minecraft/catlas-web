-- Walk up only through active parent versions, then down through their
-- dependencies. UNION deduplicates shared members and stops relation cycles.
WITH RECURSIVE target AS (
    SELECT publication_order AS boundary FROM core.changesets
    WHERE world_id = $1 AND id = $2 AND status = 'published'
), affected(kind, id) AS (
    SELECT kind, id FROM history.entities WHERE changeset_id = $2
    UNION
    SELECT e.kind, e.id FROM affected a
    JOIN history.edges e ON e.child = a.kind AND e.ref = a.id
    JOIN history.entities p ON (p.kind,p.id,p.version)=(e.kind,e.id,e.version)
    CROSS JOIN target t
    WHERE t.boundary IS NOT NULL AND p.snapshot->>'deletedAt' IS NULL
      AND e.version = history.version_at($1,$2,t.boundary,e.kind,e.id,true)
), graph(kind,id,after_edit,version) AS (
    SELECT a.kind,a.id,side,history.version_at($1,$2,t.boundary,a.kind,a.id,side)
    FROM affected a CROSS JOIN target t CROSS JOIN (VALUES (true),(false)) sides(side)
    UNION
    SELECT e.child,e.ref,g.after_edit,history.version_at($1,$2,t.boundary,e.child,e.ref,g.after_edit)
    FROM graph g JOIN history.entities v USING(kind,id,version)
    JOIN history.edges e USING(kind,id,version) CROSS JOIN target t
    WHERE v.snapshot->>'deletedAt' IS NULL
)
SELECT jsonb_build_object(
    'kind',g.kind,'id',g.id,'after',g.after_edit,'version',g.version,
    'direct',EXISTS (SELECT 1 FROM history.entities d WHERE d.changeset_id=$2 AND d.kind=g.kind AND d.id=g.id),
    'affected',a.id IS NOT NULL,
    'geom',v.snapshot->'geom','tags',coalesce(v.snapshot->'tags','{}'),
    'shape',coalesce(v.snapshot->>'geometryKind',v.snapshot->>'relationType'),
    'members',coalesce((SELECT jsonb_agg(jsonb_build_object(
        'memberType',e.child,'memberId',e.ref,'role',e.role) ORDER BY e.seq)
        FROM history.edges e WHERE (e.kind,e.id,e.version)=(g.kind,g.id,g.version)), '[]')
) AS data
FROM graph g JOIN history.entities v USING(kind,id,version)
LEFT JOIN affected a USING(kind,id)
WHERE v.snapshot->>'deletedAt' IS NULL
ORDER BY g.kind,g.id,g.after_edit
