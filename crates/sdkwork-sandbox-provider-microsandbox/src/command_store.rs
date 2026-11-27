use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use base64::{engine::general_purpose::STANDARD, Engine as _};
use sdkwork_sandbox_provider_spi::{SandboxCommandExecutionError, SandboxCommandOutcome};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::persist::SandboxPersistenceError;

pub(crate) type CommandKey = (String, String, String);

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
enum CommandStatus {
    Running,
    Completed,
    Interrupted,
}

impl CommandStatus {
    fn as_str(self) -> &'static str {
        match self {
            Self::Running => "running",
            Self::Completed => "completed",
            Self::Interrupted => "interrupted",
        }
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct StoredOutcome {
    exit_code: Option<i32>,
    stdout: String,
    stderr: String,
    stdout_truncated: bool,
    stderr_truncated: bool,
}

impl StoredOutcome {
    fn from_outcome(outcome: &SandboxCommandOutcome) -> Self {
        Self {
            exit_code: outcome.sandbox_exit_code,
            stdout: STANDARD.encode(&outcome.sandbox_stdout),
            stderr: STANDARD.encode(&outcome.sandbox_stderr),
            stdout_truncated: outcome.sandbox_stdout_truncated,
            stderr_truncated: outcome.sandbox_stderr_truncated,
        }
    }

    fn to_outcome(&self) -> Result<SandboxCommandOutcome, SandboxPersistenceError> {
        Ok(SandboxCommandOutcome {
            sandbox_exit_code: self.exit_code,
            sandbox_stdout: STANDARD
                .decode(&self.stdout)
                .map_err(|_| SandboxPersistenceError::Corrupt)?,
            sandbox_stderr: STANDARD
                .decode(&self.stderr)
                .map_err(|_| SandboxPersistenceError::Corrupt)?,
            sandbox_stdout_truncated: self.stdout_truncated,
            sandbox_stderr_truncated: self.stderr_truncated,
        })
    }
}

#[derive(Clone, Serialize, Deserialize)]
struct StoredCommand {
    key: CommandKey,
    fingerprint: String,
    status: CommandStatus,
    outcome: Option<StoredOutcome>,
    updated_ms: u64,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum CommandBeginResult {
    Replay(SandboxCommandOutcome),
    Started,
    InProgress,
    Unavailable,
    Conflict,
}

pub(crate) struct CommandStore {
    directory: PathBuf,
    records: Mutex<BTreeMap<CommandKey, StoredCommand>>,
    limit: usize,
}

impl CommandStore {
    pub(crate) fn open(directory: &Path, limit: usize) -> Result<Self, SandboxPersistenceError> {
        fs::create_dir_all(directory).map_err(|_| SandboxPersistenceError::Io)?;
        let mut records = load_commands(directory)?;
        if records.len() > limit.saturating_add(1) {
            return Err(SandboxPersistenceError::TooLarge);
        }
        while records.len() > limit {
            let oldest = oldest_terminal(&records).ok_or(SandboxPersistenceError::TooLarge)?;
            remove_command_files(directory, &oldest)?;
            records.remove(&oldest);
        }
        for record in records.values_mut() {
            if record.status == CommandStatus::Running {
                record.status = CommandStatus::Interrupted;
                record.outcome = None;
            }
        }
        Ok(Self {
            directory: directory.to_path_buf(),
            records: Mutex::new(records),
            limit,
        })
    }

    #[cfg(test)]
    pub(crate) fn lookup(
        &self,
        key: &CommandKey,
        fingerprint: &str,
    ) -> Result<Option<CommandBeginResult>, SandboxPersistenceError> {
        let records = self
            .records
            .lock()
            .map_err(|_| SandboxPersistenceError::Internal)?;
        let Some(existing) = records.get(key) else {
            return Ok(None);
        };
        if existing.fingerprint != fingerprint {
            return Ok(Some(CommandBeginResult::Conflict));
        }
        let result = match existing.status {
            CommandStatus::Completed => CommandBeginResult::Replay(
                existing
                    .outcome
                    .as_ref()
                    .ok_or(SandboxPersistenceError::Corrupt)?
                    .to_outcome()?,
            ),
            CommandStatus::Running => CommandBeginResult::InProgress,
            CommandStatus::Interrupted => CommandBeginResult::Unavailable,
        };
        Ok(Some(result))
    }

    pub(crate) fn begin(
        &self,
        key: &CommandKey,
        fingerprint: &str,
    ) -> Result<CommandBeginResult, SandboxPersistenceError> {
        let mut records = self
            .records
            .lock()
            .map_err(|_| SandboxPersistenceError::Internal)?;
        if let Some(existing) = records.get(key) {
            if existing.fingerprint != fingerprint {
                return Ok(CommandBeginResult::Conflict);
            }
            return match existing.status {
                CommandStatus::Completed => existing
                    .outcome
                    .as_ref()
                    .ok_or(SandboxPersistenceError::Corrupt)?
                    .to_outcome()
                    .map(CommandBeginResult::Replay),
                CommandStatus::Running => Ok(CommandBeginResult::InProgress),
                CommandStatus::Interrupted => Ok(CommandBeginResult::Unavailable),
            };
        }
        let evict = if records.len() >= self.limit {
            let oldest = oldest_terminal(&records).ok_or(SandboxPersistenceError::TooLarge)?;
            Some(oldest)
        } else {
            None
        };
        let record = StoredCommand {
            key: key.clone(),
            fingerprint: fingerprint.to_owned(),
            status: CommandStatus::Running,
            outcome: None,
            updated_ms: unix_milliseconds(),
        };
        // Publish the new marker first so a crash during eviction leaves a
        // recoverable limit+1 state with the new command still identifiable.
        write_command(&self.directory, &record)?;
        if let Some(oldest) = evict {
            remove_command_files(&self.directory, &oldest)?;
            records.remove(&oldest);
        }
        records.insert(key.clone(), record);
        Ok(CommandBeginResult::Started)
    }

    pub(crate) fn complete(
        &self,
        key: &CommandKey,
        outcome: &SandboxCommandOutcome,
    ) -> Result<(), SandboxPersistenceError> {
        let mut records = self
            .records
            .lock()
            .map_err(|_| SandboxPersistenceError::Internal)?;
        let record = records
            .get_mut(key)
            .ok_or(SandboxPersistenceError::Corrupt)?;
        if record.status != CommandStatus::Running {
            return Err(SandboxPersistenceError::Corrupt);
        }
        let mut completed = record.clone();
        completed.status = CommandStatus::Completed;
        completed.outcome = Some(StoredOutcome::from_outcome(outcome));
        completed.updated_ms = unix_milliseconds();
        write_command(&self.directory, &completed)?;
        *record = completed;
        Ok(())
    }

    pub(crate) fn interrupt(&self, key: &CommandKey) -> Result<(), SandboxPersistenceError> {
        let mut records = self
            .records
            .lock()
            .map_err(|_| SandboxPersistenceError::Internal)?;
        let record = records
            .get_mut(key)
            .ok_or(SandboxPersistenceError::Corrupt)?;
        if record.status != CommandStatus::Running {
            return Ok(());
        }
        let mut interrupted = record.clone();
        interrupted.status = CommandStatus::Interrupted;
        interrupted.outcome = None;
        interrupted.updated_ms = unix_milliseconds();
        write_command(&self.directory, &interrupted)?;
        *record = interrupted;
        Ok(())
    }
}

fn command_stem(key: &CommandKey) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"sdkwork-microsandbox-command-v1");
    for field in [&key.0, &key.1, &key.2] {
        hasher.update((field.len() as u64).to_be_bytes());
        hasher.update(field.as_bytes());
    }
    format!("{:x}", hasher.finalize())
}

fn command_path(directory: &Path, key: &CommandKey, status: CommandStatus) -> PathBuf {
    directory.join(format!(
        "command-{}.{}.json",
        command_stem(key),
        status.as_str()
    ))
}

fn write_command(directory: &Path, record: &StoredCommand) -> Result<(), SandboxPersistenceError> {
    let path = command_path(directory, &record.key, record.status);
    if path.exists() {
        return Err(SandboxPersistenceError::Corrupt);
    }
    let bytes = serde_json::to_vec(record).map_err(|_| SandboxPersistenceError::Serialization)?;
    if bytes.len() as u64 > 128 * 1024 * 1024 {
        return Err(SandboxPersistenceError::TooLarge);
    }
    // A leading dot keeps incomplete writes outside the command record namespace.
    let temporary_path = directory.join(format!(
        ".command-{}.{}.{}.tmp",
        command_stem(&record.key),
        record.status.as_str(),
        uuid::Uuid::new_v4()
    ));
    let mut file = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temporary_path)
        .map_err(|_| SandboxPersistenceError::Io)?;
    let result = (|| {
        file.write_all(&bytes)
            .map_err(|_| SandboxPersistenceError::Io)?;
        file.sync_all().map_err(|_| SandboxPersistenceError::Io)?;
        drop(file);
        fs::rename(&temporary_path, &path).map_err(|_| SandboxPersistenceError::Io)?;
        sync_directory(directory)
    })();
    if result.is_err() {
        // Best-effort cleanup must not hide the original publication failure.
        if let Err(error) = fs::remove_file(&temporary_path) {
            if error.kind() != std::io::ErrorKind::NotFound {
                tracing::warn!(%error, "could not prune an incomplete command record write");
            }
        }
    }
    result
}

#[cfg(unix)]
fn sync_directory(path: &Path) -> Result<(), SandboxPersistenceError> {
    std::fs::File::open(path)
        .and_then(|directory| directory.sync_all())
        .map_err(|_| SandboxPersistenceError::Io)
}

#[cfg(not(unix))]
fn sync_directory(_path: &Path) -> Result<(), SandboxPersistenceError> {
    Ok(())
}

fn oldest_terminal(records: &BTreeMap<CommandKey, StoredCommand>) -> Option<CommandKey> {
    records
        .iter()
        .filter(|(_, record)| {
            matches!(
                record.status,
                CommandStatus::Completed | CommandStatus::Interrupted
            )
        })
        .min_by_key(|(_, record)| record.updated_ms)
        .map(|(key, _)| key.clone())
}

fn remove_command_files(directory: &Path, key: &CommandKey) -> Result<(), SandboxPersistenceError> {
    // Remove the running marker first: every crash prefix then leaves either a
    // terminal record that recovery can evict or no record at all.
    for status in [
        CommandStatus::Running,
        CommandStatus::Completed,
        CommandStatus::Interrupted,
    ] {
        let path = command_path(directory, key, status);
        if path.exists() {
            fs::remove_file(path).map_err(|_| SandboxPersistenceError::Io)?;
        }
    }
    sync_directory(directory)
}

fn load_commands(
    directory: &Path,
) -> Result<BTreeMap<CommandKey, StoredCommand>, SandboxPersistenceError> {
    let mut records = BTreeMap::new();
    for entry in fs::read_dir(directory).map_err(|_| SandboxPersistenceError::Io)? {
        let entry = entry.map_err(|_| SandboxPersistenceError::Io)?;
        if !entry
            .file_type()
            .map_err(|_| SandboxPersistenceError::Io)?
            .is_file()
        {
            continue;
        }
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            return Err(SandboxPersistenceError::Corrupt);
        };
        let Some(rest) = name.strip_prefix("command-") else {
            continue;
        };
        let Some((stem, status_name)) = rest.split_once('.') else {
            return Err(SandboxPersistenceError::Corrupt);
        };
        let status = match status_name {
            "running.json" => CommandStatus::Running,
            "completed.json" => CommandStatus::Completed,
            "interrupted.json" => CommandStatus::Interrupted,
            _ => return Err(SandboxPersistenceError::Corrupt),
        };
        if stem.len() != 64 || !stem.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(SandboxPersistenceError::Corrupt);
        }
        let metadata = entry.metadata().map_err(|_| SandboxPersistenceError::Io)?;
        if metadata.len() > 128 * 1024 * 1024 {
            return Err(SandboxPersistenceError::TooLarge);
        }
        let bytes = fs::read(entry.path()).map_err(|_| SandboxPersistenceError::Io)?;
        let stored: StoredCommand =
            serde_json::from_slice(&bytes).map_err(|_| SandboxPersistenceError::Corrupt)?;
        if command_stem(&stored.key) != stem {
            return Err(SandboxPersistenceError::Corrupt);
        }
        if stored.status != status {
            return Err(SandboxPersistenceError::Corrupt);
        }
        let replace = records
            .get(&stored.key)
            .is_none_or(|existing: &StoredCommand| {
                status_rank(stored.status) > status_rank(existing.status)
            });
        if replace {
            records.insert(stored.key.clone(), stored);
        }
    }
    Ok(records)
}

fn status_rank(status: CommandStatus) -> u8 {
    match status {
        CommandStatus::Running => 0,
        CommandStatus::Interrupted => 1,
        CommandStatus::Completed => 2,
    }
}

fn unix_milliseconds() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis()
        .min(u64::MAX as u128) as u64
}

pub(crate) fn map_begin_result(
    result: CommandBeginResult,
) -> Result<Option<SandboxCommandOutcome>, SandboxCommandExecutionError> {
    match result {
        CommandBeginResult::Replay(outcome) => Ok(Some(outcome)),
        CommandBeginResult::Started => Ok(None),
        CommandBeginResult::InProgress => Err(SandboxCommandExecutionError::OperationInProgress),
        CommandBeginResult::Unavailable => Err(SandboxCommandExecutionError::ResultUnavailable),
        CommandBeginResult::Conflict => Err(SandboxCommandExecutionError::IdempotencyConflict),
    }
}

#[cfg(test)]
mod tests {
    use super::{
        command_path, write_command, CommandBeginResult, CommandStatus, CommandStore,
        StoredCommand, StoredOutcome,
    };
    use crate::persist::SandboxPersistenceError;
    use sdkwork_sandbox_provider_spi::SandboxCommandOutcome;

    fn outcome() -> SandboxCommandOutcome {
        SandboxCommandOutcome {
            sandbox_exit_code: Some(0),
            sandbox_stdout: b"ok".to_vec(),
            sandbox_stderr: Vec::new(),
            sandbox_stdout_truncated: false,
            sandbox_stderr_truncated: false,
        }
    }

    #[test]
    fn history_limit_evicts_oldest_terminal_including_interrupted() {
        let temp = tempfile::tempdir().expect("tempdir");
        let first = (
            "tenant".to_owned(),
            "provider".to_owned(),
            "first".to_owned(),
        );
        let second = (
            "tenant".to_owned(),
            "provider".to_owned(),
            "second".to_owned(),
        );
        let third = (
            "tenant".to_owned(),
            "provider".to_owned(),
            "third".to_owned(),
        );
        let store = CommandStore::open(temp.path(), 2).expect("open");
        store.begin(&first, "fingerprint").expect("begin first");
        store.interrupt(&first).expect("interrupt first");
        store.begin(&second, "fingerprint").expect("begin second");
        store
            .complete(&second, &outcome())
            .expect("complete second");
        assert_eq!(
            store.begin(&third, "fingerprint").expect("begin third"),
            CommandBeginResult::Started
        );
        assert_eq!(store.lookup(&first, "fingerprint"), Ok(None));
        assert_eq!(
            store.lookup(&second, "fingerprint"),
            Ok(Some(CommandBeginResult::Replay(outcome())))
        );
        assert_eq!(
            store.lookup(&third, "fingerprint"),
            Ok(Some(CommandBeginResult::InProgress))
        );
    }

    #[test]
    fn history_limit_never_evicts_running_records() {
        let temp = tempfile::tempdir().expect("tempdir");
        let first = (
            "tenant".to_owned(),
            "provider".to_owned(),
            "first".to_owned(),
        );
        let second = (
            "tenant".to_owned(),
            "provider".to_owned(),
            "second".to_owned(),
        );
        let store = CommandStore::open(temp.path(), 1).expect("open");
        store.begin(&first, "fingerprint").expect("begin first");
        assert_eq!(
            store.begin(&second, "fingerprint"),
            Err(SandboxPersistenceError::TooLarge)
        );
        assert_eq!(
            store.lookup(&first, "fingerprint"),
            Ok(Some(CommandBeginResult::InProgress))
        );
        assert_eq!(store.lookup(&second, "fingerprint"), Ok(None));
    }

    #[test]
    fn open_recovers_limit_plus_one_all_terminal_records() {
        let temp = tempfile::tempdir().expect("tempdir");
        let first = (
            "tenant".to_owned(),
            "provider".to_owned(),
            "first".to_owned(),
        );
        let second = (
            "tenant".to_owned(),
            "provider".to_owned(),
            "second".to_owned(),
        );
        for (key, status, updated_ms) in [
            (first.clone(), CommandStatus::Interrupted, 1),
            (second.clone(), CommandStatus::Completed, 2),
        ] {
            write_command(
                temp.path(),
                &StoredCommand {
                    key,
                    fingerprint: "fingerprint".to_owned(),
                    status,
                    outcome: (status == CommandStatus::Completed)
                        .then(|| StoredOutcome::from_outcome(&outcome())),
                    updated_ms,
                },
            )
            .expect("seed terminal record");
        }
        let restarted = CommandStore::open(temp.path(), 1).expect("recover capacity");
        assert_eq!(restarted.lookup(&first, "fingerprint"), Ok(None));
        assert_eq!(
            restarted.lookup(&second, "fingerprint"),
            Ok(Some(CommandBeginResult::Replay(outcome())))
        );
    }

    #[test]
    fn failed_status_publication_does_not_update_memory() {
        let temp = tempfile::tempdir().expect("tempdir");
        let key = (
            "tenant".to_owned(),
            "provider".to_owned(),
            "operation".to_owned(),
        );
        let store = CommandStore::open(temp.path(), 1).expect("open");
        std::fs::create_dir(command_path(temp.path(), &key, CommandStatus::Running))
            .expect("block running publication");
        assert_eq!(
            store.begin(&key, "fingerprint"),
            Err(SandboxPersistenceError::Corrupt)
        );
        assert_eq!(store.lookup(&key, "fingerprint"), Ok(None));
        std::fs::remove_dir(command_path(temp.path(), &key, CommandStatus::Running))
            .expect("unblock running publication");
        store.begin(&key, "fingerprint").expect("begin");
        std::fs::create_dir(command_path(temp.path(), &key, CommandStatus::Completed))
            .expect("block completed publication");
        assert_eq!(
            store.complete(&key, &outcome()),
            Err(SandboxPersistenceError::Corrupt)
        );
        assert_eq!(
            store.lookup(&key, "fingerprint"),
            Ok(Some(CommandBeginResult::InProgress))
        );
        std::fs::remove_dir(command_path(temp.path(), &key, CommandStatus::Completed))
            .expect("unblock completed publication");
        std::fs::create_dir(command_path(temp.path(), &key, CommandStatus::Interrupted))
            .expect("block interrupted publication");
        assert_eq!(store.interrupt(&key), Err(SandboxPersistenceError::Corrupt));
        assert_eq!(
            store.lookup(&key, "fingerprint"),
            Ok(Some(CommandBeginResult::InProgress))
        );
    }

    #[test]
    fn open_rejects_excess_records_when_no_terminal_can_be_removed() {
        let temp = tempfile::tempdir().expect("tempdir");
        for operation in ["first", "second"] {
            write_command(
                temp.path(),
                &StoredCommand {
                    key: (
                        "tenant".to_owned(),
                        "provider".to_owned(),
                        operation.to_owned(),
                    ),
                    fingerprint: "fingerprint".to_owned(),
                    status: CommandStatus::Running,
                    outcome: None,
                    updated_ms: 1,
                },
            )
            .expect("seed running record");
        }
        assert!(matches!(
            CommandStore::open(temp.path(), 1),
            Err(SandboxPersistenceError::TooLarge)
        ));
    }

    #[test]
    fn restart_preserves_crash_marker_before_evicting_oldest_terminal() {
        let temp = tempfile::tempdir().expect("tempdir");
        let first = (
            "tenant".to_owned(),
            "provider".to_owned(),
            "first".to_owned(),
        );
        let second = (
            "tenant".to_owned(),
            "provider".to_owned(),
            "second".to_owned(),
        );
        {
            let store = CommandStore::open(temp.path(), 1).expect("open");
            store.begin(&first, "fingerprint").expect("begin");
            store.complete(&first, &outcome()).expect("complete");
            write_command(
                temp.path(),
                &StoredCommand {
                    key: second.clone(),
                    fingerprint: "fingerprint".to_owned(),
                    status: CommandStatus::Running,
                    outcome: None,
                    updated_ms: 0,
                },
            )
            .expect("simulate crash after durable marker");
        }
        let restarted = CommandStore::open(temp.path(), 1).expect("recover capacity");
        assert_eq!(
            restarted
                .begin(&second, "fingerprint")
                .expect("unavailable"),
            CommandBeginResult::Unavailable
        );
        assert_eq!(restarted.lookup(&first, "fingerprint"), Ok(None));
    }

    #[test]
    fn replay_conflict_and_restart_interruption_are_distinct() {
        let temp = tempfile::tempdir().expect("tempdir");
        let key = (
            "tenant".to_owned(),
            "provider".to_owned(),
            "operation".to_owned(),
        );
        {
            let store = CommandStore::open(temp.path(), 8).expect("open");
            assert_eq!(
                store.begin(&key, "fingerprint").expect("begin"),
                CommandBeginResult::Started
            );
            assert_eq!(
                store.begin(&key, "fingerprint").expect("begin"),
                CommandBeginResult::InProgress
            );
            assert_eq!(
                store.begin(&key, "different").expect("begin"),
                CommandBeginResult::Conflict
            );
            store.complete(&key, &outcome()).expect("complete");
            assert_eq!(
                store.begin(&key, "fingerprint").expect("replay"),
                CommandBeginResult::Replay(outcome())
            );
        }
        let restarted = CommandStore::open(temp.path(), 8).expect("reopen");
        assert_eq!(
            restarted.begin(&key, "fingerprint").expect("replay"),
            CommandBeginResult::Replay(outcome())
        );
        let interrupted_key = (
            "tenant".to_owned(),
            "provider".to_owned(),
            "other".to_owned(),
        );
        restarted
            .begin(&interrupted_key, "fingerprint")
            .expect("begin interrupted");
        drop(restarted);
        let restarted = CommandStore::open(temp.path(), 8).expect("reopen interrupted");
        assert_eq!(
            restarted
                .begin(&interrupted_key, "fingerprint")
                .expect("unavailable"),
            CommandBeginResult::Unavailable
        );
    }
}
