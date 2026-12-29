-- sdkwork:migration
-- id: 0004_sandbox_instance_compute_binding
-- engine: postgres
-- module: sandbox
-- purpose: Record the optional Compute-owned instance reference bound to a Sandbox Instance
-- reversible: true
-- rollback: down-migration
-- transactional: true
-- lock: lightweight
-- lock_timeout: 2s
-- statement_timeout: 30s
-- rewrite: none
-- replication_wal: bounded ADD COLUMN plus partial index on an existing registry table
-- backfill: compute_instance_id stays NULL for rows provisioned before Compute binding; new rows supply the reference through the application
-- observability: verify with SELECT count(*) FROM sandbox_instance WHERE compute_instance_id IS NOT NULL
-- cancellation: cancel before COMMIT; the additive column and index roll back together
-- recovery: fix forward with a new migration; the column is additive and nullable
-- contract_version: 0.1.0

BEGIN;

ALTER TABLE sandbox_instance
    ADD COLUMN IF NOT EXISTS compute_instance_id TEXT;

ALTER TABLE sandbox_instance
    DROP CONSTRAINT IF EXISTS ck_sandbox_instance_compute_instance_id;

ALTER TABLE sandbox_instance
    ADD CONSTRAINT ck_sandbox_instance_compute_instance_id CHECK (
        compute_instance_id IS NULL OR char_length(compute_instance_id) BETWEEN 1 AND 128
    );

CREATE INDEX IF NOT EXISTS idx_sandbox_instance_compute_instance
    ON sandbox_instance (tenant_id, compute_instance_id)
    WHERE compute_instance_id IS NOT NULL;

COMMENT ON COLUMN sandbox_instance.compute_instance_id IS
    'Optional Compute-owned compute_instance_id reference; the sandbox persists only the reference and never duplicates Compute instance state.';

COMMIT;
