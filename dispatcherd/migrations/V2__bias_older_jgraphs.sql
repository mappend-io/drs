-- Use jgraph ids to break priority ties, prefer earlier ids (UUIDv7)
DROP INDEX IF EXISTS idx_ready_job_scheduler;
CREATE INDEX idx_ready_job_scheduler ON ready_job(priority DESC, jgraph_id ASC, queued_at ASC, max_memory_mb);
