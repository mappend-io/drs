-- System-wide switch for handing out jobs. While disabled, take requests find no job, as if
-- the ready queue were empty; running jobs continue and their results are still accepted.
-- Always exactly one row.
CREATE TABLE queue_control (
    id                      BOOLEAN PRIMARY KEY DEFAULT TRUE CHECK (id),
    enabled                 BOOLEAN NOT NULL,
    updated_at              TIMESTAMPTZ NOT NULL
);

INSERT INTO queue_control (enabled, updated_at) VALUES (TRUE, now());
