DROP FUNCTION history.version_at;
DROP VIEW history.edges, history.entities;
DROP INDEX history.node_changes, history.way_changes, history.relation_changes,
           history.way_parents, history.relation_parents;
ALTER TABLE core.changesets DROP COLUMN publication_order;
DROP SEQUENCE history.publication_seq;
