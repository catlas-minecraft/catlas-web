SELECT jsonb_build_object(
    'id', c.id, 'editorId', u.id, 'editor', u.username, 'comment', c.comment,
    'publishedAt', c.published_at, 'ordered', c.publication_order IS NOT NULL,
    'added', counts.added, 'modified', counts.modified, 'deleted', counts.deleted
) AS data
FROM (
    SELECT * FROM core.changesets WHERE world_id=$1 AND status='published'
      AND id < $2 ORDER BY id DESC LIMIT 50
) c JOIN core.users u ON u.id=c.created_by_user_id
CROSS JOIN LATERAL (
    SELECT count(*) FILTER (WHERE version=1 AND snapshot->>'deletedAt' IS NULL) added,
           count(*) FILTER (WHERE version>1 AND snapshot->>'deletedAt' IS NULL) modified,
           count(*) FILTER (WHERE snapshot->>'deletedAt' IS NOT NULL) deleted
    FROM history.entities WHERE changeset_id=c.id
) counts
ORDER BY c.id DESC
