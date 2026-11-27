-- sdkwork:migration
-- id: 0003_sandbox_instance_runtime_kind
-- engine: postgres
-- module: sdkwork-sandbox
-- purpose: Record the runtime engine a Sandbox Instance is provisioned on.
--   The registry previously carried only `sandbox_instance_minimum_assurance`,
--   which answers "how strong is the isolation boundary" but not "what runs the
--   workload". Docker and Firecracker, or Kata and QEMU, can share an assurance
--   tier while being completely different products to provision, size, bill and
--   support, so the console could not distinguish them. This adds an orthogonal
--   `sandbox_instance_runtime_kind` column with the engine vocabulary
--   (sandbox | docker | gvisor | kata | firecracker | qemu).
--   Backfill is expand-phase and non-guessing: every pre-existing row was
--   provisioned by the only provider that existed (Firecracker for a KVM
--   boundary, the local host-user provider below it), so the column is derived
--   from the row's own assurance ladder rather than defaulted to a neutral
--   value. Afterwards the column is NOT NULL with no DEFAULT, so every new row
--   must state its engine explicitly and cannot inherit one by accident.
-- reversible: true
-- rollback: down-migration
-- transactional: true
-- lock: lightweight
-- lock_timeout: 2s
-- statement_timeout: 30s
-- rewrite: none
-- replication_wal: bounded ADD COLUMN plus a one-time bounded UPDATE of existing
--   registry rows; no index rebuild and no full-table rewrite
-- backfill: sandbox_instance_runtime_kind is derived per row from
--   sandbox_instance_minimum_assurance (see the CASE below); new rows are
--   supplied by the application and the NOT NULL constraint is what enforces it
-- observability: verify with
--   SELECT sandbox_instance_runtime_kind, count(*) FROM sandbox_instance
--   GROUP BY 1;
-- cancellation: cancel before COMMIT; the ADD COLUMN and the backfill UPDATE
--   roll back together because the migration is transactional
-- recovery: fix forward with a new migration; the column is additive and no
--   existing column is dropped or retyped
-- contract_version: 0.1.0

BEGIN;

ALTER TABLE sandbox_instance
    ADD COLUMN IF NOT EXISTS sandbox_instance_runtime_kind TEXT;

-- Backfill from the assurance each row already declares. The mapping mirrors
-- `SandboxRuntimeKind::isolation_assurance` in sdkwork-sandbox-provider-spi:
--   host_user          -> sandbox      (process boundary, no engine)
--   container          -> docker       (shared host kernel)
--   user_space_kernel  -> gvisor       (user-space kernel)
--   micro_vm           -> firecracker  (the only microVM provider that shipped)
--   dedicated_vm       -> qemu         (full hardware VM)
UPDATE sandbox_instance
SET sandbox_instance_runtime_kind = CASE sandbox_instance_minimum_assurance
        WHEN 'host_user' THEN 'sandbox'
        WHEN 'container' THEN 'docker'
        WHEN 'user_space_kernel' THEN 'gvisor'
        WHEN 'micro_vm' THEN 'firecracker'
        WHEN 'dedicated_vm' THEN 'qemu'
    END
WHERE sandbox_instance_runtime_kind IS NULL;

ALTER TABLE sandbox_instance
    ALTER COLUMN sandbox_instance_runtime_kind SET NOT NULL;

ALTER TABLE sandbox_instance
    DROP CONSTRAINT IF EXISTS ck_sandbox_instance_runtime_kind;

ALTER TABLE sandbox_instance
    ADD CONSTRAINT ck_sandbox_instance_runtime_kind CHECK (
        sandbox_instance_runtime_kind IN (
            'sandbox',
            'docker',
            'gvisor',
            'kata',
            'firecracker',
            'qemu'
        )
    );

COMMENT ON COLUMN sandbox_instance.sandbox_instance_runtime_kind IS
    'Runtime engine the instance is provisioned on: sandbox (process boundary) | docker (shared host kernel) | gvisor (user-space kernel) | kata and firecracker (microVM) | qemu (full hardware VM). Orthogonal to sandbox_instance_minimum_assurance, which records the isolation strength the engine must provide.';

COMMIT;
