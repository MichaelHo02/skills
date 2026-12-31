// Source: src/sources/git-env.ts
use std::process::Command;

const STRIPPED_VARS: &[&str] = &[
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_COMMON_DIR",
];

pub fn apply_sanitized_git_env(cmd: &mut Command) {
    for var in STRIPPED_VARS {
        cmd.env_remove(var);
    }
    cmd.env("GIT_TERMINAL_PROMPT", "0");
    if std::env::var("GIT_SSH_COMMAND").is_err() {
        cmd.env("GIT_SSH_COMMAND", "ssh -o BatchMode=yes");
    }
}
