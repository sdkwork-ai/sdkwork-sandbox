-- sdkwork:migration
-- id: 0003_sandbox_instance_runtime_kind
-- engine: postgres
-- module: sdkwork-sandbox
-- purpose: Bounded reversal of 0003. The added column carries no authoritative
--   state of its own: it is derived from sandbox_instance_minimum_assurance for
--   pre-existing rows and re-derivable from the same assurance for new ones, so
--   dropping it loses no independent data and is safe to reverse.
-- reversible: true
-- rollback: down-migration
-- transactional: true
-- lock: lightweight
-- lock_timeout: 2s
-- statement_timeout: 30s

BEGIN;

ALTER TABLE sandbox_instance
    DROP CONSTRAINT IF EXISTS ck_sandbox_instance_runtime_kind;

ALTER TABLE sandbox_instance
    DROP COLUMN IF EXISTS sandbox_instance_runtime_kind;

COMMIT;
