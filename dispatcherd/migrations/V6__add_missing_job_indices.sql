-- This was a missing FK index, made deletions do a full seq scan
CREATE INDEX idx_job_jgraph ON job(jgraph_id);
