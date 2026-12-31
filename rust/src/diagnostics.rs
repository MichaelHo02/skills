// Source: src/diagnostics.ts
use thiserror::Error;

#[derive(Debug, Clone, Error)]
#[error("[{code}] {message}")]
pub struct SkillsError {
    pub code: String,
    pub message: String,
}

impl SkillsError {
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
        }
    }

    pub fn unknown_command(command: &str) -> Self {
        Self::new(
            "SKILLS_UNKNOWN_COMMAND",
            format!("Unknown command: {command}"),
        )
    }

    pub fn unknown_option(option: &str) -> Self {
        Self::new("SKILLS_UNKNOWN_OPTION", format!("Unknown option: {option}"))
    }

    pub fn missing_option_value(option: &str, expected: &str) -> Self {
        Self::new(
            "SKILLS_MISSING_OPTION_VALUE",
            format!("Option {option} requires {expected}"),
        )
    }

    pub fn invalid_option_value(option: &str, expected: &str) -> Self {
        Self::new(
            "SKILLS_INVALID_OPTION_VALUE",
            format!("Invalid value for {option}: expected {expected}"),
        )
    }

    pub fn invalid_agents(invalid: &[String], valid: &[&str]) -> Self {
        Self::new(
            "SKILLS_INVALID_AGENTS",
            format!(
                "Invalid agent(s): {}. Valid agents: {}",
                invalid.join(", "),
                valid.join(", ")
            ),
        )
    }

    pub fn unsafe_subpath(subpath: &str) -> Self {
        Self::new(
            "SKILLS_UNSAFE_SUBPATH",
            format!("Unsafe subpath: {subpath} (must not contain '..')"),
        )
    }

    pub fn invalid_local_lock(path: &str, reason: &str) -> Self {
        Self::new(
            "SKILLS_INVALID_LOCAL_LOCK",
            format!("Invalid skills-lock.json at {path}: {reason}"),
        )
    }

    pub fn invalid_global_lock(path: &str, reason: &str) -> Self {
        Self::new(
            "SKILLS_INVALID_GLOBAL_LOCK",
            format!("Invalid global skill lock at {path}: {reason}"),
        )
    }

    pub fn local_lock_busy(path: &str) -> Self {
        Self::new(
            "SKILLS_LOCAL_LOCK_BUSY",
            format!("Timed out waiting for lock on {path}"),
        )
    }

    pub fn global_lock_busy(path: &str) -> Self {
        Self::new(
            "SKILLS_GLOBAL_LOCK_BUSY",
            format!("Timed out waiting for lock on {path}"),
        )
    }

    pub fn search_failed(detail: &str) -> Self {
        Self::new(
            "SKILLS_SEARCH_FAILED",
            format!("Could not search for skills: {detail}"),
        )
    }

    pub fn invalid_config(path: &str, reason: &str) -> Self {
        Self::new(
            "SKILLS_CONFIG_INVALID",
            format!("Invalid config at {path}: {reason}"),
        )
    }

    pub fn duplicate_config_file(path: &str, ignored_path: &str) -> Self {
        Self::new(
            "SKILLS_CONFIG_DUPLICATE_FILE",
            format!(
                "Both {path} and {ignored_path} exist; using {path} and ignoring {ignored_path}"
            ),
        )
    }

    pub fn git_failed(detail: &str) -> Self {
        Self::new("SKILLS_GIT_FAILED", detail.to_string())
    }

    pub fn not_found(detail: &str) -> Self {
        Self::new("SKILLS_NOT_FOUND", detail.to_string())
    }

    pub fn unsafe_path(detail: &str) -> Self {
        Self::new("SKILLS_UNSAFE_PATH", detail.to_string())
    }

    pub fn io(context: &str, err: impl std::fmt::Display) -> Self {
        Self::new("SKILLS_IO_ERROR", format!("{context}: {err}"))
    }
}

pub fn format_error(err: &SkillsError) -> String {
    err.to_string()
}

pub fn warn(err: &SkillsError) {
    eprintln!("Warning: {err}");
}
