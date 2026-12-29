-- sdkwork:migration
-- id: 0004_sandbox_instance_compute_binding
-- engine: postgres
-- module: sandbox
-- purpose: Remove the optional Compute-owned instance reference from Sandbox Instance
-- reversible: false
-- rollback: forward-fix
-- transactional: true
-- lock: lightweight
-- lock_timeout: 2s
-- statement_timeout: 30s
-- rewrite: none
-- replication_wal: bounded DROP COLUMN on an existing registry table
-- backfill: none
-- observability: none
-- cancellation: cancel before COMMIT
-- recovery: fix forward by restoring the Additive column
-- contract_version: 0.1.0

BEGIN;

DROP INDEX IF EXISTS idx_sandbox_instance_compute_instance;

ALTER TABLE sandbox_instance
    DROP CONSTRAINT IF EXISTS ck_sandbox_instance_compute_instance_id;

ALTER TABLE sandbox_instance
    DROP COLUMN IF EXISTS compute_instance_id;

COMMIT;
