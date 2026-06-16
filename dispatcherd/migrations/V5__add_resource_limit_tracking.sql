-- Use a default at first to update existing data
ALTER TABLE running_job ADD COLUMN max_memory_mb INTEGER NOT NULL DEFAULT -1;
ALTER TABLE running_job ADD COLUMN max_runtime_m INTEGER NOT NULL DEFAULT -1;

ALTER TABLE job_attempt ADD COLUMN max_memory_mb INTEGER NOT NULL DEFAULT -1;
ALTER TABLE job_attempt ADD COLUMN max_runtime_m INTEGER NOT NULL DEFAULT -1;

-- Go ahead and drop the defaults, we'll deploy this on an idle system
ALTER TABLE running_job ALTER COLUMN max_memory_mb DROP DEFAULT;
ALTER TABLE running_job ALTER COLUMN max_runtime_m DROP DEFAULT;

ALTER TABLE job_attempt ALTER COLUMN max_memory_mb DROP DEFAULT;
ALTER TABLE job_attempt ALTER COLUMN max_runtime_m DROP DEFAULT;
