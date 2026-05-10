CREATE TYPE jgraph_state AS ENUM (
    'running',
    'pausing',
    'paused',
    'failing',
    'failed',
    'succeeded'
);

CREATE TYPE job_state AS ENUM (
    'ready',
    'blocked',
    'running',
    'failed',
    'succeeded'
);

CREATE TYPE job_dependency_kind AS ENUM (
    'after',
    'afterok'
);

CREATE TABLE context (
    id                      UUID PRIMARY KEY,
    label                   TEXT NOT NULL,
    created_at              TIMESTAMPTZ NOT NULL
);

CREATE TABLE jgraph (
    id                      UUID PRIMARY KEY,
    context_id              UUID REFERENCES context(id) ON DELETE CASCADE,
    state                   jgraph_state NOT NULL,
    label                   TEXT NOT NULL,
    priority                BIGINT NOT NULL,
    default_image           TEXT NOT NULL,
    default_max_memory_mb   INTEGER NOT NULL,
    default_max_runtime_m   INTEGER NOT NULL,
    default_max_retries     INTEGER NOT NULL,
    max_job_reaps           INTEGER NOT NULL,
    created_at              TIMESTAMPTZ NOT NULL,
    completed_at            TIMESTAMPTZ
);

CREATE INDEX idx_jgraph_context ON jgraph(context_id);

-- For taking ready jobs, we're checking this often
CREATE INDEX idx_jgraph_state_running ON jgraph(id) WHERE state = 'running';

-- For metrics collection
CREATE INDEX idx_jgraph_state ON jgraph(state);

CREATE TABLE job (
    id                      UUID PRIMARY KEY,
    jgraph_id               UUID NOT NULL REFERENCES jgraph(id) ON DELETE CASCADE,
    parent_job_id           UUID REFERENCES job (id) ON DELETE SET NULL,
    state                   job_state NOT NULL,
    uid                     TEXT NOT NULL,
    label                   TEXT NOT NULL,
    split                   BOOLEAN NOT NULL,
    bin                     TEXT NOT NULL,
    image                   TEXT NOT NULL,
    max_memory_mb           INTEGER NOT NULL,
    max_runtime_m           INTEGER NOT NULL,
    next_max_memory_mb      INTEGER NOT NULL,
    next_max_runtime_m      INTEGER NOT NULL,
    max_reaps               INTEGER NOT NULL,
    max_retries             INTEGER NOT NULL,
    reaps_remaining         INTEGER NOT NULL,
    retries_remaining       INTEGER NOT NULL,
    last_runtime_ms         BIGINT,
    created_at              TIMESTAMPTZ NOT NULL,
    completed_at            TIMESTAMPTZ
);

CREATE INDEX idx_job_jgraph_state ON job(jgraph_id, state);

-- For metrics reporting from counts, we only really care about "active" jobs in that case
CREATE INDEX idx_job_active_state ON job(state) WHERE state NOT IN ('succeeded', 'failed');

CREATE TABLE job_dependency (
    job_id                  UUID NOT NULL REFERENCES job(id) ON DELETE CASCADE,
    depends_on_job_id       UUID NOT NULL REFERENCES job(id) ON DELETE CASCADE,
    kind                    job_dependency_kind NOT NULL,
    PRIMARY KEY(job_id, depends_on_job_id)
);

CREATE INDEX idx_job_dependency_depends_on ON job_dependency(depends_on_job_id);

CREATE TABLE ready_job (
    job_id                  UUID PRIMARY KEY REFERENCES job(id) ON DELETE CASCADE,
    jgraph_id               UUID NOT NULL REFERENCES jgraph(id) ON DELETE CASCADE,
    priority                BIGINT NOT NULL,
    queued_at               TIMESTAMPTZ NOT NULL,
    image                   TEXT NOT NULL,
    bin                     TEXT NOT NULL,
    split                   BOOLEAN NOT NULL,
    max_memory_mb           INTEGER NOT NULL,
    max_runtime_m           INTEGER NOT NULL
);

CREATE INDEX idx_ready_job_scheduler ON ready_job(priority DESC, queued_at ASC, max_memory_mb);
CREATE INDEX idx_ready_job_jgraph ON ready_job(jgraph_id);

CREATE TABLE running_job (
    id                      UUID PRIMARY KEY,
    job_id                  UUID NOT NULL REFERENCES job(id) ON DELETE CASCADE,
    jgraph_id               UUID NOT NULL REFERENCES jgraph(id) ON DELETE CASCADE,
    -- Intentionally not FK on worker, in case we have a take before heartbeat,
    -- or worker is deleted before this record is, etc.
    worker_id               UUID NOT NULL,
    last_heartbeat_at       TIMESTAMPTZ NOT NULL,
    started_at              TIMESTAMPTZ NOT NULL
);

CREATE INDEX idx_running_job_heartbeat ON running_job(last_heartbeat_at);
CREATE INDEX idx_running_job_worker ON running_job(worker_id);
CREATE INDEX idx_running_job_job ON running_job(job_id);
CREATE INDEX idx_running_job_jgraph ON running_job(jgraph_id);

-- NOTE: The id here is transferred from the running job for convenience
CREATE TABLE job_attempt(
    id                      UUID PRIMARY KEY,
    job_id                  UUID NOT NULL REFERENCES job(id) ON DELETE CASCADE,
    jgraph_id               UUID NOT NULL REFERENCES jgraph(id) ON DELETE CASCADE,
    -- Intentionally not FK on worker, in case we have a take before heartbeat,
    -- or worker is deleted before this record is, etc.
    worker_id               UUID NOT NULL,
    started_at              TIMESTAMPTZ NOT NULL,
    completed_at            TIMESTAMPTZ NOT NULL,
    success                 BOOLEAN NOT NULL,
    runtime_ms              BIGINT,
    memory_peak_bytes       BIGINT,
    failure_reason          JSONB,
    stdout_zst_path         TEXT,
    stderr_zst_path         TEXT,
    stderr_tail             TEXT
);

CREATE INDEX idx_job_attempt_job ON job_attempt(job_id);
CREATE INDEX idx_job_attempt_jgraph ON job_attempt(jgraph_id);
CREATE INDEX idx_job_attempt_success ON job_attempt(success);
CREATE INDEX idx_job_attempt_completed_at ON job_attempt(completed_at); -- for dashboard snapshot

CREATE TABLE idempotency (
    -- FUTURE: Scope to tenant/user/etc.
    key                     TEXT PRIMARY KEY,
    request_hash            BYTEA NOT NULL,
    response_status         INTEGER NOT NULL,
    response_body           BYTEA NOT NULL,
    created_at              TIMESTAMPTZ NOT NULL,
    expires_at              TIMESTAMPTZ NOT NULL
);

CREATE INDEX idx_idempotency_expiry ON idempotency(expires_at);

CREATE TABLE worker (
    id                      UUID PRIMARY KEY,
    ephemeral               BOOLEAN NOT NULL,
    hostname                TEXT,
    os_version              TEXT,
    cpu_total               BIGINT,
    memory_total_b          BIGINT,
    swap_total_b            BIGINT,
    cpu_used_pct            REAL,
    memory_used_b           BIGINT,
    swap_used_b             BIGINT,
    --mem_reservation_b     BIGINT,
    --cpu_reservation       BIGINT,
    started_at              TIMESTAMPTZ NOT NULL, -- When the worker was started (an uptime)
    first_heartbeat_at      TIMESTAMPTZ NOT NULL, -- When we first observed it via heartbeat
    last_heartbeat_at       TIMESTAMPTZ NOT NULL
);

-- Help clean up dead tuples more efficiently for hot tables
ALTER TABLE ready_job SET (
  autovacuum_vacuum_scale_factor = 0.01,
  autovacuum_vacuum_threshold = 100,
  autovacuum_analyze_scale_factor = 0.01,
  autovacuum_vacuum_cost_delay = 0
);

ALTER TABLE running_job SET (
  autovacuum_vacuum_scale_factor = 0.01,
  autovacuum_vacuum_threshold = 50,
  autovacuum_vacuum_cost_delay = 0
);

ALTER TABLE job SET (
  autovacuum_vacuum_scale_factor = 0.02,
  autovacuum_vacuum_threshold = 1000,
  autovacuum_vacuum_cost_delay = 0
);

-- UI views

CREATE VIEW ui_jgraph_table_rows AS
SELECT g.id, g.label, g.state, g.priority, g.created_at,
       c.id AS context_id, c.label AS context_label,
       COUNT(*) FILTER (WHERE j.state = 'ready') AS ready,
       COUNT(*) FILTER (WHERE j.state = 'running') AS running,
       COUNT(*) FILTER (WHERE j.state = 'blocked') AS blocked,
       COUNT(*) FILTER (WHERE j.state = 'failed') AS failed,
       COUNT(*) FILTER (WHERE j.state = 'succeeded') AS succeeded
  FROM jgraph g
  LEFT JOIN context c ON c.id = g.context_id
  LEFT JOIN job j ON j.jgraph_id = g.id
 GROUP BY g.id, c.id;
