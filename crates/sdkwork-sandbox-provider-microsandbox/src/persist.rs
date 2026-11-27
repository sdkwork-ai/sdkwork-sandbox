use std::error::Error;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde::de::DeserializeOwned;
use serde::Serialize;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SandboxPersistenceError {
    Io,
    Serialization,
    Corrupt,
    TooLarge,
    GenerationExhausted,
    Internal,
}

impl std::fmt::Display for SandboxPersistenceError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter.write_str(match self {
            Self::Io => "provider-private state I/O failed",
            Self::Serialization => "provider-private state serialization failed",
            Self::Corrupt => "provider-private state is corrupt",
            Self::TooLarge => "provider-private state exceeds its bound",
            Self::GenerationExhausted => "provider-private state generation is exhausted",
            Self::Internal => "provider-private state lock failed",
        })
    }
}

impl Error for SandboxPersistenceError {}

const MAX_SNAPSHOT_BYTES: u64 = 64 * 1024 * 1024;
const RETAINED_SNAPSHOTS: usize = 2;

pub(crate) struct SnapshotWriter {
    directory: PathBuf,
    prefix: &'static str,
    generation: AtomicU64,
}

impl SnapshotWriter {
    pub(crate) fn open(
        directory: &Path,
        prefix: &'static str,
    ) -> Result<Self, SandboxPersistenceError> {
        fs::create_dir_all(directory).map_err(|_| SandboxPersistenceError::Io)?;
        let generation = scan_snapshots(directory, prefix)
            .map_err(|_| SandboxPersistenceError::Corrupt)?
            .into_iter()
            .map(|snapshot| snapshot.generation)
            .max()
            .unwrap_or(0);
        Ok(Self {
            directory: directory.to_path_buf(),
            prefix,
            generation: AtomicU64::new(generation),
        })
    }

    fn next_generation(&self) -> Result<u64, SandboxPersistenceError> {
        let mut current = self.generation.load(Ordering::SeqCst);
        loop {
            let next = current
                .checked_add(1)
                .ok_or(SandboxPersistenceError::GenerationExhausted)?;
            match self.generation.compare_exchange(
                current,
                next,
                Ordering::SeqCst,
                Ordering::SeqCst,
            ) {
                Ok(_) => return Ok(next),
                Err(observed) => current = observed,
            }
        }
    }

    pub(crate) fn write<T: Serialize>(&self, value: &T) -> Result<(), SandboxPersistenceError> {
        let bytes =
            serde_json::to_vec(value).map_err(|_| SandboxPersistenceError::Serialization)?;
        if bytes.len() as u64 > MAX_SNAPSHOT_BYTES {
            return Err(SandboxPersistenceError::TooLarge);
        }
        let generation = self.next_generation()?;
        let path = self.directory.join(format!(
            "{}-{generation:020}-{}.json",
            self.prefix,
            uuid::Uuid::new_v4()
        ));
        let mut snapshots = scan_snapshots(&self.directory, self.prefix)?;
        snapshots.sort_by(|left, right| {
            right
                .generation
                .cmp(&left.generation)
                .then_with(|| right.path.cmp(&left.path))
        });
        let stale = snapshots
            .into_iter()
            .skip(RETAINED_SNAPSHOTS - 1)
            .collect::<Vec<_>>();

        publish_snapshot(&self.directory, &path, &bytes)?;

        for stale in stale {
            if let Err(error) = fs::remove_file(&stale.path) {
                tracing::warn!(error = %error, "could not prune an old provider-private snapshot");
            }
        }
        Ok(())
    }
}

fn publish_snapshot(
    directory: &Path,
    path: &Path,
    bytes: &[u8],
) -> Result<(), SandboxPersistenceError> {
    let mut temporary_name = path.as_os_str().to_os_string();
    temporary_name.push(".tmp");
    let temporary_path = PathBuf::from(temporary_name);
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary_path)
        .map_err(|_| SandboxPersistenceError::Io)?;
    let result = (|| {
        file.write_all(bytes)
            .map_err(|_| SandboxPersistenceError::Io)?;
        file.sync_all().map_err(|_| SandboxPersistenceError::Io)?;
        drop(file);
        fs::rename(&temporary_path, path).map_err(|_| SandboxPersistenceError::Io)?;
        sync_directory(directory)
    })();
    if result.is_err() {
        cleanup_temporary_snapshot(&temporary_path);
    }
    result
}

fn cleanup_temporary_snapshot(path: &Path) {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            tracing::warn!(error = %error, "could not remove an unpublished provider-private snapshot");
        }
    }
}

#[cfg(unix)]
fn sync_directory(path: &Path) -> Result<(), SandboxPersistenceError> {
    File::open(path)
        .and_then(|directory| directory.sync_all())
        .map_err(|_| SandboxPersistenceError::Io)
}

#[cfg(not(unix))]
fn sync_directory(_path: &Path) -> Result<(), SandboxPersistenceError> {
    Ok(())
}

pub(crate) fn load_latest<T: DeserializeOwned>(
    directory: &Path,
    prefix: &'static str,
) -> Result<Option<T>, SandboxPersistenceError> {
    if !directory.exists() {
        return Ok(None);
    }
    let mut snapshots = scan_snapshots(directory, prefix)?;
    if snapshots.is_empty() {
        return Ok(None);
    }
    snapshots.sort_by(|left, right| {
        right
            .generation
            .cmp(&left.generation)
            .then_with(|| right.path.cmp(&left.path))
    });
    for snapshot in snapshots {
        match read_snapshot(&snapshot.path) {
            Ok(Some(value)) => return Ok(Some(value)),
            Ok(None) => {}
            Err(SandboxPersistenceError::Corrupt | SandboxPersistenceError::TooLarge) => {}
            Err(error) => return Err(error),
        }
    }
    Err(SandboxPersistenceError::Corrupt)
}

pub(crate) fn load_latest_fail_closed<T: DeserializeOwned>(
    directory: &Path,
    prefix: &'static str,
) -> Result<Option<T>, SandboxPersistenceError> {
    if !directory.exists() {
        return Ok(None);
    }
    let mut snapshots = scan_snapshots(directory, prefix)?;
    snapshots.sort_by(|left, right| {
        right
            .generation
            .cmp(&left.generation)
            .then_with(|| right.path.cmp(&left.path))
    });
    let Some(snapshot) = snapshots.first() else {
        return Ok(None);
    };
    read_snapshot(&snapshot.path)
}

fn read_snapshot<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, SandboxPersistenceError> {
    let metadata = match fs::metadata(path) {
        Ok(metadata) => metadata,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(SandboxPersistenceError::Io),
    };
    if metadata.len() > MAX_SNAPSHOT_BYTES {
        return Err(SandboxPersistenceError::TooLarge);
    }
    let file = match File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err(SandboxPersistenceError::Io),
    };
    let mut bytes = Vec::new();
    if let Err(error) = file
        .take(MAX_SNAPSHOT_BYTES.saturating_add(1))
        .read_to_end(&mut bytes)
    {
        if error.kind() == io::ErrorKind::NotFound {
            return Ok(None);
        }
        return Err(SandboxPersistenceError::Io);
    }
    if bytes.len() as u64 > MAX_SNAPSHOT_BYTES {
        return Err(SandboxPersistenceError::TooLarge);
    }
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|_| SandboxPersistenceError::Corrupt)
}

struct SnapshotPath {
    path: PathBuf,
    generation: u64,
}

fn scan_snapshots(
    directory: &Path,
    prefix: &'static str,
) -> Result<Vec<SnapshotPath>, SandboxPersistenceError> {
    let entries = fs::read_dir(directory).map_err(|_| SandboxPersistenceError::Io)?;
    let mut snapshots = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|_| SandboxPersistenceError::Io)?;
        if !entry
            .file_type()
            .map_err(|_| SandboxPersistenceError::Io)?
            .is_file()
        {
            continue;
        }
        let Some(name) = entry.file_name().into_string().ok() else {
            continue;
        };
        let Some(rest) = name.strip_prefix(&format!("{prefix}-")) else {
            continue;
        };
        let Some(rest) = rest.strip_suffix(".json") else {
            continue;
        };
        let Some((generation, unique)) = rest.split_once('-') else {
            return Err(SandboxPersistenceError::Corrupt);
        };
        if generation.len() != 20
            || !generation.bytes().all(|byte| byte.is_ascii_digit())
            || uuid::Uuid::parse_str(unique).is_err()
        {
            return Err(SandboxPersistenceError::Corrupt);
        }
        snapshots.push(SnapshotPath {
            path: entry.path(),
            generation: generation
                .parse()
                .map_err(|_| SandboxPersistenceError::Corrupt)?,
        });
    }
    Ok(snapshots)
}

#[cfg(test)]
mod tests {
    use super::{
        load_latest, publish_snapshot, scan_snapshots, SandboxPersistenceError, SnapshotWriter,
    };
    use std::collections::BTreeMap;
    use std::fs;

    #[test]
    fn latest_valid_snapshot_survives_restart_and_old_snapshots_are_pruned() {
        let temp = tempfile::tempdir().expect("tempdir");
        let writer = SnapshotWriter::open(temp.path(), "bindings").expect("writer");
        writer.write(&BTreeMap::from([("a", 1)])).expect("write 1");
        writer.write(&BTreeMap::from([("a", 2)])).expect("write 2");
        writer.write(&BTreeMap::from([("a", 3)])).expect("write 3");
        let loaded: BTreeMap<String, u32> = load_latest(temp.path(), "bindings")
            .expect("load")
            .expect("snapshot");
        assert_eq!(loaded["a"], 3);
        assert_eq!(std::fs::read_dir(temp.path()).expect("entries").count(), 2);
    }

    #[test]
    fn latest_corrupt_snapshot_falls_back_to_valid_predecessor() {
        let temp = tempfile::tempdir().expect("tempdir");
        let writer = SnapshotWriter::open(temp.path(), "bindings").expect("writer");
        writer.write(&BTreeMap::from([("a", 1)])).expect("write 1");
        writer.write(&BTreeMap::from([("a", 2)])).expect("write 2");
        let mut snapshots = scan_snapshots(temp.path(), "bindings").expect("snapshots");
        snapshots.sort_by(|left, right| {
            left.generation
                .cmp(&right.generation)
                .then_with(|| left.path.cmp(&right.path))
        });
        let predecessor = snapshots.first().expect("predecessor").path.clone();
        let latest = snapshots.last().expect("latest").path.clone();
        fs::write(&latest, b"{\"a\":").expect("corrupt latest");

        let loaded: BTreeMap<String, u32> = load_latest(temp.path(), "bindings")
            .expect("load predecessor")
            .expect("snapshot");
        assert_eq!(loaded["a"], 1);

        fs::write(&predecessor, b"{\"a\":").expect("corrupt predecessor");
        assert_eq!(
            load_latest::<BTreeMap<String, u32>>(temp.path(), "bindings"),
            Err(SandboxPersistenceError::Corrupt)
        );
    }

    #[test]
    fn unpublished_snapshot_temporary_file_does_not_affect_latest_selection() {
        let temp = tempfile::tempdir().expect("tempdir");
        let writer = SnapshotWriter::open(temp.path(), "bindings").expect("writer");
        writer.write(&BTreeMap::from([("a", 1)])).expect("write");
        let unpublished = temp.path().join(format!(
            "bindings-{:020}-{}.json.tmp",
            u64::MAX,
            uuid::Uuid::new_v4()
        ));
        fs::write(&unpublished, br#"{"a":999}"#).expect("unpublished temporary");

        let loaded: BTreeMap<String, u32> = load_latest(temp.path(), "bindings")
            .expect("load")
            .expect("snapshot");
        assert_eq!(loaded["a"], 1);

        let writer = SnapshotWriter::open(temp.path(), "bindings").expect("reopen");
        writer
            .write(&BTreeMap::from([("a", 2)]))
            .expect("write after reopen");
        let loaded: BTreeMap<String, u32> = load_latest(temp.path(), "bindings")
            .expect("reload")
            .expect("snapshot");
        assert_eq!(loaded["a"], 2);
    }

    #[test]
    fn failed_snapshot_publish_removes_only_its_temporary_file() {
        let temp = tempfile::tempdir().expect("tempdir");
        let final_path =
            temp.path()
                .join(format!("bindings-{:020}-{}.json", 1, uuid::Uuid::new_v4()));
        fs::create_dir(&final_path).expect("blocking destination");
        let mut temporary_name = final_path.as_os_str().to_os_string();
        temporary_name.push(".tmp");
        let temporary_path = std::path::PathBuf::from(temporary_name);
        let unrelated = temp.path().join("unrelated.tmp");
        fs::write(&unrelated, b"keep").expect("unrelated file");

        assert_eq!(
            publish_snapshot(temp.path(), &final_path, b"{}"),
            Err(SandboxPersistenceError::Io)
        );
        assert!(!temporary_path.exists());
        assert!(final_path.is_dir());
        assert_eq!(fs::read(&unrelated).expect("unrelated contents"), b"keep");
    }

    #[test]
    fn malformed_snapshot_filename_remains_corrupt() {
        let temp = tempfile::tempdir().expect("tempdir");
        fs::write(temp.path().join("bindings-invalid.json"), b"{}")
            .expect("malformed snapshot name");

        assert!(matches!(
            scan_snapshots(temp.path(), "bindings"),
            Err(SandboxPersistenceError::Corrupt)
        ));
    }
}
