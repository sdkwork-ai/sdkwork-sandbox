use std::collections::{BTreeMap, BTreeSet};

use sdkwork_sandbox_provider_spi::{SandboxCommandExecutionError, SandboxCommandExecutionRequest};

use crate::config::{
    is_environment_name, is_normalized_absolute_guest_path, is_protected_environment_name,
    is_safe_guest_name, is_sensitive_environment_name,
};
use crate::SandboxMicrosandboxExec;

pub(crate) const MAX_ARGUMENTS: usize = 128;
pub(crate) const MAX_ARGUMENT_BYTES: usize = 4_096;
pub(crate) const MAX_ENVIRONMENT_ENTRIES: usize = 64;
pub(crate) const MAX_ENVIRONMENT_NAME_BYTES: usize = 64;
pub(crate) const MAX_ENVIRONMENT_VALUE_BYTES: usize = 1_024;

pub(crate) struct SandboxCommandPolicy {
    pub executable_registry: BTreeMap<String, String>,
    pub allowed_environment: BTreeSet<String>,
    pub guest_user: String,
    pub guest_workspace: String,
}
pub(crate) fn admit_sandbox_command(
    request: &SandboxCommandExecutionRequest,
    policy: &SandboxCommandPolicy,
) -> Result<SandboxMicrosandboxExec, SandboxCommandExecutionError> {
    request
        .sandbox_command_limits
        .validate()
        .map_err(|_| SandboxCommandExecutionError::InvalidRequest)?;
    if !is_safe_guest_name(&request.sandbox_executable) {
        return Err(SandboxCommandExecutionError::InvalidRequest);
    }
    let executable = policy
        .executable_registry
        .get(&request.sandbox_executable)
        .ok_or(SandboxCommandExecutionError::CommandNotFound)?
        .clone();
    if !is_normalized_absolute_guest_path(&executable)
        || executable.starts_with(&format!(
            "{}/",
            policy.guest_workspace.trim_end_matches('/')
        ))
    {
        return Err(SandboxCommandExecutionError::PolicyDenied);
    }
    if request.sandbox_arguments.len() > MAX_ARGUMENTS
        || request
            .sandbox_arguments
            .iter()
            .any(|argument| argument.len() > MAX_ARGUMENT_BYTES || has_forbidden_byte(argument))
    {
        return Err(SandboxCommandExecutionError::InvalidRequest);
    }
    let guest_working_directory =
        guest_working_directory(&request.sandbox_working_directory, &policy.guest_workspace)?;
    if request.sandbox_environment.len() > MAX_ENVIRONMENT_ENTRIES {
        return Err(SandboxCommandExecutionError::InvalidRequest);
    }
    let mut environment = BTreeMap::from([
        ("HOME".to_owned(), "/tmp".to_owned()),
        ("PATH".to_owned(), "/usr/bin:/bin".to_owned()),
    ]);
    for (name, value) in &request.sandbox_environment {
        if name.len() > MAX_ENVIRONMENT_NAME_BYTES
            || value.len() > MAX_ENVIRONMENT_VALUE_BYTES
            || has_forbidden_byte(name)
            || has_forbidden_byte(value)
            || !is_environment_name(name)
        {
            return Err(SandboxCommandExecutionError::InvalidRequest);
        }
        if is_protected_environment_name(name) {
            return Err(SandboxCommandExecutionError::PolicyDenied);
        }
        if is_sensitive_environment_name(name) {
            return Err(SandboxCommandExecutionError::PolicyDenied);
        }
        if !policy.allowed_environment.contains(name) {
            return Err(SandboxCommandExecutionError::PolicyDenied);
        }
        environment.insert(name.clone(), value.clone());
    }
    Ok(SandboxMicrosandboxExec {
        executable,
        arguments: request.sandbox_arguments.clone(),
        working_directory: guest_working_directory,
        user: policy.guest_user.clone(),
        environment,
        timeout: std::time::Duration::from_millis(
            request.sandbox_command_limits.sandbox_timeout_ms,
        ),
        max_process_count: u64::from(request.sandbox_command_limits.sandbox_max_process_count),
    })
}

fn guest_working_directory(
    logical_path: &str,
    guest_workspace: &str,
) -> Result<String, SandboxCommandExecutionError> {
    if logical_path.len() > 512 || has_forbidden_byte(logical_path) {
        return Err(SandboxCommandExecutionError::InvalidRequest);
    }
    if logical_path == "." {
        return Ok(guest_workspace.to_owned());
    }
    if logical_path.starts_with(['/', '\\'])
        || logical_path.split(['/', '\\']).any(|segment| {
            segment.is_empty()
                || matches!(segment, "." | "..")
                || segment.ends_with(['.', ' '])
                || segment.contains(':')
                || segment.chars().any(char::is_control)
        })
    {
        return Err(SandboxCommandExecutionError::PolicyDenied);
    }
    Ok(format!(
        "{}/{}",
        guest_workspace.trim_end_matches('/'),
        logical_path
    ))
}

fn has_forbidden_byte(value: &str) -> bool {
    value.bytes().any(|byte| matches!(byte, 0 | b'\r' | b'\n'))
}

#[cfg(test)]
mod tests {
    use super::{admit_sandbox_command, SandboxCommandPolicy};
    use sdkwork_sandbox_provider_spi::{SandboxCommandExecutionRequest, SandboxCommandLimits};
    use std::collections::{BTreeMap, BTreeSet};

    fn request() -> SandboxCommandExecutionRequest {
        SandboxCommandExecutionRequest {
            sandbox_tenant_id: "tenant".to_owned(),
            sandbox_provider_id: "microsandbox".to_owned(),
            sandbox_workspace_id: "workspace".to_owned(),
            sandbox_session_id: "session".to_owned(),
            sandbox_id: "sandbox".to_owned(),
            sandbox_runtime_binding_id: "binding".to_owned(),
            sandbox_fencing_token: 1,
            sandbox_command_operation_id: "operation".to_owned(),
            sandbox_executable: "python".to_owned(),
            sandbox_arguments: vec!["-c".to_owned(), "print('ok')".to_owned()],
            sandbox_working_directory: "src".to_owned(),
            sandbox_environment: BTreeMap::from([("LANG".to_owned(), "C".to_owned())]),
            sandbox_command_limits: SandboxCommandLimits {
                sandbox_timeout_ms: 1_000,
                sandbox_stdout_byte_limit: 1_024,
                sandbox_stderr_byte_limit: 1_024,
                sandbox_cleanup_timeout_ms: 1_000,
                sandbox_max_process_count: 8,
            },
        }
    }

    fn policy() -> SandboxCommandPolicy {
        SandboxCommandPolicy {
            executable_registry: BTreeMap::from([(
                "python".to_owned(),
                "/usr/bin/python3".to_owned(),
            )]),
            allowed_environment: BTreeSet::from(["LANG".to_owned()]),
            guest_user: "1000".to_owned(),
            guest_workspace: "/workspace".to_owned(),
        }
    }

    #[test]
    fn resolves_registry_path_and_preserves_argv() {
        let admitted = admit_sandbox_command(&request(), &policy()).expect("admitted");
        assert_eq!(admitted.executable, "/usr/bin/python3");
        assert_eq!(admitted.arguments, ["-c", "print('ok')"]);
        assert_eq!(admitted.working_directory, "/workspace/src");
        assert_eq!(admitted.environment["PATH"], "/usr/bin:/bin");
        assert_eq!(admitted.environment["LANG"], "C");
        assert_eq!(admitted.max_process_count, 8);
        assert_eq!(admitted.timeout, std::time::Duration::from_secs(1));
    }

    #[test]
    fn rejects_shell_traversal_and_environment_override() {
        let mut shell = request();
        shell.sandbox_executable = "sh -c id".to_owned();
        assert!(admit_sandbox_command(&shell, &policy()).is_err());
        let mut traversal = request();
        traversal.sandbox_working_directory = "../escape".to_owned();
        assert!(admit_sandbox_command(&traversal, &policy()).is_err());
        let mut environment = request();
        environment.sandbox_environment = BTreeMap::from([("PATH".to_owned(), "/tmp".to_owned())]);
        assert!(admit_sandbox_command(&environment, &policy()).is_err());
        let mut secret = request();
        secret.sandbox_environment = BTreeMap::from([("API_KEY".to_owned(), "value".to_owned())]);
        assert!(admit_sandbox_command(&secret, &policy()).is_err());
    }
}
