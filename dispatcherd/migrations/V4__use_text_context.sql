-- The original schema had a context object. This was a nuisance: should they expire?
-- Who owns them? Now the context is implicit. A jgraph always has one. If no jgraphs
-- have a value, it simply no longer exists.

-- Drop old view that depends on context table
DROP VIEW ui_jgraph_table_rows;

-- Add new context text column with default
ALTER TABLE jgraph ADD COLUMN context TEXT NOT NULL DEFAULT 'default';

-- Backfill from context table
UPDATE jgraph SET context = c.label FROM context c WHERE c.id = jgraph.context_id;

-- Prevent empty strings
ALTER TABLE jgraph ADD CONSTRAINT context_not_empty CHECK (context <> '');

-- Drop old foreign key column and index
DROP INDEX idx_jgraph_context;
ALTER TABLE jgraph DROP COLUMN context_id;

-- Drop context table
DROP TABLE context;

-- Add new index on text context
CREATE INDEX idx_jgraph_context ON jgraph(context);

-- Recreate view without context join
CREATE VIEW ui_jgraph_table_rows AS
SELECT g.id, g.label, g.context, g.state, g.priority, g.created_at,
       COUNT(*) FILTER (WHERE j.state = 'ready') AS ready,
       COUNT(*) FILTER (WHERE j.state = 'running') AS running,
       COUNT(*) FILTER (WHERE j.state = 'blocked') AS blocked,
       COUNT(*) FILTER (WHERE j.state = 'failed') AS failed,
       COUNT(*) FILTER (WHERE j.state = 'succeeded') AS succeeded
  FROM jgraph g
  LEFT JOIN job j ON j.jgraph_id = g.id
 GROUP BY g.id;
