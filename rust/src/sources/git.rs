// Source: src/sources/git.ts
use crate::diagnostics::SkillsError;
use crate::sources::clone_marker::{mark_clone, unmark_clone};
use crate::sources::git_env::apply_sanitized_git_env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

pub fn make_temp_dir(prefix: &str) -> Result<PathBuf, SkillsError> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("{prefix}-{}-{nanos}", std::process::id()));
    fs::create_dir_all(&dir).map_err(|e| SkillsError::io("create temp dir", e))?;
    Ok(dir)
}

pub fn cleanup_temp_dir(dir: &Path) {
    unmark_clone(dir);
    let _ = fs::remove_dir_all(dir);
}

pub fn clone_repo(url: &str, git_ref: Option<&str>) -> Result<PathBuf, SkillsError> {
    let target = make_temp_dir("skills-clone")?;
    let mut cmd = Command::new("git");
    apply_sanitized_git_env(&mut cmd);
    cmd.arg("clone").arg("--depth").arg("1");
    if let Some(r) = git_ref {
        cmd.arg("--branch").arg(r);
    }
    cmd.arg("--").arg(url).arg(&target);

    let out = cmd
        .output()
        .map_err(|e| SkillsError::git_failed(&format!("Failed to execute git: {e}")))?;

    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        // Retry without --branch if ref might be a commit SHA
        if let Some(r) = git_ref {
            let _ = fs::remove_dir_all(&target);
            fs::create_dir_all(&target).map_err(|e| SkillsError::io("recreate temp dir", e))?;
            let mut full = Command::new("git");
            apply_sanitized_git_env(&mut full);
            full.args(["clone", "--", url]).arg(&target);
            let full_out = full
                .output()
                .map_err(|e| SkillsError::git_failed(&format!("Failed to execute git: {e}")))?;
            if full_out.status.success() {
                let mut co = Command::new("git");
                apply_sanitized_git_env(&mut co);
                co.arg("-C").arg(&target).args(["checkout", r]);
                if co.output().is_ok_and(|o| o.status.success()) {
                    mark_clone(&target);
                    return Ok(target);
                }
            }
        }
        cleanup_temp_dir(&target);
        return Err(SkillsError::git_failed(&format!(
            "Failed to clone repository: {}",
            stderr.trim()
        )));
    }
    mark_clone(&target);
    Ok(target)
}

pub fn get_head_commit(repo_dir: &Path) -> Option<String> {
    let mut cmd = Command::new("git");
    apply_sanitized_git_env(&mut cmd);
    cmd.arg("-C").arg(repo_dir).args(["rev-parse", "HEAD"]);
    let out = cmd.output().ok()?;
    if !out.status.success() {
        return None;
    }
    let sha = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if sha.len() == 40 {
        Some(sha)
    } else {
        None
    }
}
