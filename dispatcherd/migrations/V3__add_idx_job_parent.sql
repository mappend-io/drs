-- This was a missing FK index, made deletions do a full seq scan
CREATE INDEX idx_job_parent ON job(parent_job_id);
