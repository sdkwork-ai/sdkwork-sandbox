use std::fs::{File, OpenOptions};
use std::path::Path;

use fs2::FileExt;

use crate::persist::SandboxPersistenceError;

pub(crate) struct RuntimeRootLock {
    _file: File,
}

impl RuntimeRootLock {
    pub(crate) fn acquire(runtime_root: &Path) -> Result<Self, SandboxPersistenceError> {
        let file = OpenOptions::new()
            .create(true)
            .read(true)
            .write(true)
            .open(runtime_root.join("sdkwork-state.lock"))
            .map_err(|_| SandboxPersistenceError::Io)?;
        file.try_lock_exclusive()
            .map_err(|_| SandboxPersistenceError::Internal)?;
        Ok(Self { _file: file })
    }
}
