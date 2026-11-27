use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use serde::{Deserialize, Serialize};

use crate::persist::{
    load_latest, load_latest_fail_closed, SandboxPersistenceError, SnapshotWriter,
};

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum BindingStatus {
    Allocated,
    Running,
    Stopped,
    Destroyed,
    Quarantined,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct BindingRecord {
    pub tenant_id: String,
    pub workspace_id: String,
    pub session_id: String,
    pub sandbox_id: String,
    pub runtime_binding_id: String,
    pub allocation_reference: String,
    pub fencing_token: u64,
    pub name: String,
    pub upstream_id: Option<String>,
    pub status: BindingStatus,
    pub host_workspace: PathBuf,
    pub workspace_readonly: bool,
    pub image: String,
    pub cpus: u8,
    pub memory_mib: u32,
    pub guest_user: String,
    pub guest_workspace: String,
    pub executable_registry: BTreeMap<String, String>,
    pub allowed_environment: BTreeSet<String>,
}

impl fmt::Debug for BindingRecord {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("BindingRecord")
            .field("fencing_token", &self.fencing_token)
            .field("status", &self.status)
            .field("workspace_readonly", &self.workspace_readonly)
            .field("tenant_id", &"[REDACTED]")
            .field("workspace_id", &"[REDACTED]")
            .field("session_id", &"[REDACTED]")
            .field("sandbox_id", &"[REDACTED]")
            .field("runtime_binding_id", &"[REDACTED]")
            .field("name", &"[REDACTED]")
            .field("upstream_id", &"[REDACTED]")
            .field("host_workspace", &"[REDACTED]")
            .finish_non_exhaustive()
    }
}

pub(crate) struct BindingStore {
    writer: SnapshotWriter,
    records: Mutex<BTreeMap<String, BindingRecord>>,
    max_bindings: usize,
}

impl BindingStore {
    pub(crate) fn open(
        directory: &std::path::Path,
        max_bindings: usize,
    ) -> Result<Self, SandboxPersistenceError> {
        let writer = SnapshotWriter::open(directory, "bindings")?;
        let records = load_latest::<BTreeMap<String, BindingRecord>>(directory, "bindings")?
            .unwrap_or_default();
        if records.len() > max_bindings {
            return Err(SandboxPersistenceError::TooLarge);
        }
        Ok(Self {
            writer,
            records: Mutex::new(records),
            max_bindings,
        })
    }

    pub(crate) fn get(&self, name: &str) -> Result<Option<BindingRecord>, SandboxPersistenceError> {
        Ok(self
            .records
            .lock()
            .map_err(|_| SandboxPersistenceError::Internal)?
            .get(name)
            .cloned())
    }

    pub(crate) fn upsert(&self, record: BindingRecord) -> Result<(), SandboxPersistenceError> {
        let mut records = self
            .records
            .lock()
            .map_err(|_| SandboxPersistenceError::Internal)?;
        if !records.contains_key(&record.name) && records.len() >= self.max_bindings {
            return Err(SandboxPersistenceError::TooLarge);
        }
        let mut next = records.clone();
        next.insert(record.name.clone(), record);
        self.writer.write(&next)?;
        *records = next;
        Ok(())
    }

    pub(crate) fn remove(&self, name: &str) -> Result<(), SandboxPersistenceError> {
        let mut records = self
            .records
            .lock()
            .map_err(|_| SandboxPersistenceError::Internal)?;
        if !records.contains_key(name) {
            return Ok(());
        }
        let mut next = records.clone();
        next.remove(name);
        self.writer.write(&next)?;
        *records = next;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum BindingOperationError {
    Conflict,
    Unavailable,
}

#[derive(Default)]
pub(crate) struct BindingOperationRegistry {
    inflight: Mutex<BTreeSet<String>>,
    unavailable: AtomicBool,
}

pub(crate) struct BindingOperationGuard {
    registry: Arc<BindingOperationRegistry>,
    name: String,
}

impl Drop for BindingOperationGuard {
    fn drop(&mut self) {
        self.registry
            .inflight
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .remove(&self.name);
    }
}

impl BindingOperationRegistry {
    pub(crate) fn enter(
        self: &Arc<Self>,
        name: &str,
        allow_unavailable: bool,
    ) -> Result<BindingOperationGuard, BindingOperationError> {
        if !allow_unavailable && self.unavailable.load(Ordering::Acquire) {
            return Err(BindingOperationError::Unavailable);
        }
        let mut inflight = self
            .inflight
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        if !inflight.insert(name.to_owned()) {
            return Err(BindingOperationError::Conflict);
        }
        Ok(BindingOperationGuard {
            registry: Arc::clone(self),
            name: name.to_owned(),
        })
    }

    pub(crate) fn mark_unavailable(&self) {
        self.unavailable.store(true, Ordering::Release);
    }

    pub(crate) fn is_unavailable(&self) -> bool {
        self.unavailable.load(Ordering::Acquire)
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct FencingRecord {
    token: u64,
}

pub(crate) struct FencingStore {
    writer: SnapshotWriter,
    records: Mutex<BTreeMap<String, FencingRecord>>,
    poisoned: AtomicBool,
}

impl FencingStore {
    pub(crate) fn open(directory: &std::path::Path) -> Result<Self, SandboxPersistenceError> {
        let writer = SnapshotWriter::open(directory, "fencing")?;
        let records =
            load_latest_fail_closed::<BTreeMap<String, FencingRecord>>(directory, "fencing")?
                .unwrap_or_default();
        Ok(Self {
            writer,
            records: Mutex::new(records),
            poisoned: AtomicBool::new(false),
        })
    }

    pub(crate) fn observe(&self, name: &str, token: u64) -> Result<(), SandboxFencingError> {
        if self.poisoned.load(Ordering::Acquire) {
            return Err(SandboxFencingError::Store);
        }
        let mut records = self
            .records
            .lock()
            .map_err(|_| SandboxFencingError::Store)?;
        if records.get(name).is_some_and(|record| record.token > token) {
            return Err(SandboxFencingError::Stale);
        }
        let mut next = records.clone();
        if next.len() >= 4_096 && !next.contains_key(name) {
            self.poisoned.store(true, Ordering::Release);
            return Err(SandboxFencingError::Store);
        }
        next.insert(name.to_owned(), FencingRecord { token });
        if self.writer.write(&next).is_err() {
            self.poisoned.store(true, Ordering::Release);
            return Err(SandboxFencingError::Store);
        }
        *records = next;
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum SandboxFencingError {
    Stale,
    Store,
}

#[cfg(test)]
mod tests {
    use super::{FencingStore, SandboxFencingError};
    use crate::persist::{scan_snapshots, SandboxPersistenceError};

    #[test]
    fn corrupt_latest_fencing_snapshot_fails_closed() {
        let temp = tempfile::tempdir().expect("tempdir");
        {
            let store = FencingStore::open(temp.path()).expect("open");
            store.observe("binding", 9).expect("observe");
        }
        let mut snapshots = scan_snapshots(temp.path(), "fencing").expect("snapshots");
        snapshots.sort_by(|left, right| {
            left.generation
                .cmp(&right.generation)
                .then_with(|| left.path.cmp(&right.path))
        });
        std::fs::write(snapshots.last().expect("latest").path.clone(), b"{")
            .expect("corrupt latest");
        assert!(matches!(
            FencingStore::open(temp.path()),
            Err(SandboxPersistenceError::Corrupt)
        ));
    }

    #[test]
    fn fencing_rejects_lower_tokens_after_restart() {
        let temp = tempfile::tempdir().expect("tempdir");
        {
            let store = FencingStore::open(temp.path()).expect("open");
            store.observe("binding", 9).expect("observe");
        }
        let store = FencingStore::open(temp.path()).expect("reopen");
        assert_eq!(store.observe("binding", 8), Err(SandboxFencingError::Stale));
    }

    #[test]
    fn uncertain_fencing_write_poisons_all_future_observations() {
        let temp = tempfile::tempdir().expect("tempdir");
        let store = FencingStore::open(temp.path()).expect("open");
        store
            .poisoned
            .store(true, std::sync::atomic::Ordering::Release);
        assert!(matches!(
            store.observe("binding", 100),
            Err(SandboxFencingError::Store)
        ));
        assert!(matches!(
            store.observe("binding", 1),
            Err(SandboxFencingError::Store)
        ));
    }
}
