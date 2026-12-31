// Source: src/lock/local.ts
use crate::diagnostics::SkillsError;
use crate::lock::file::{read_lock_file, with_file_lock, write_lock_file};
use crate::skills::discovery::has_skill_md;
use crate::skills::hash::compute_skill_folder_hash;
use crate::skills::sanitize::sanitize_name;
use crate::sources::parser::normalize_lexical;
use crate::utils::constants::{AGENTS_DIR, SKILLS_SUBDIR};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub const LOCAL_LOCK_FILE: &str = "skills-lock.json";
pub const CURRENT_LOCAL_LOCK_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LocalSkillLockEntry {
    pub source: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_url: Option<String>,
    #[serde(rename = "ref", skip_serializing_if = "Option::is_none")]
    pub git_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    pub source_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub via: Option<String>,
    pub computed_hash: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub computed_hash_scope: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub subagents: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub eve_hash: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub well_known_digest: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_mode: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalSkillLockFile {
    pub version: u32,
    pub skills: BTreeMap<String, LocalSkillLockEntry>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SkillLockState {
    Tracked,
    Missing,
    Modified,
}

pub fn get_local_lock_path(cwd: &Path) -> PathBuf {
    cwd.join(LOCAL_LOCK_FILE)
}

pub fn get_installed_skill_dir(skill_name: &str, cwd: &Path) -> PathBuf {
    cwd.join(AGENTS_DIR)
        .join(SKILLS_SUBDIR)
        .join(sanitize_name(skill_name))
}

pub fn read_local_lock(cwd: &Path) -> Result<LocalSkillLockFile, SkillsError> {
    let lock_path = get_local_lock_path(cwd);
    let mut lock: LocalSkillLockFile = read_lock_file(
        &lock_path,
        || LocalSkillLockFile {
            version: CURRENT_LOCAL_LOCK_VERSION,
            skills: BTreeMap::new(),
        },
        SkillsError::invalid_local_lock,
    )?;
    if lock.version != CURRENT_LOCAL_LOCK_VERSION && lock.version != 1 {
        return Err(SkillsError::invalid_local_lock(
            &lock_path.to_string_lossy(),
            &format!(
                "unsupported lock version {} (expected {CURRENT_LOCAL_LOCK_VERSION})",
                lock.version
            ),
        ));
    }
    for entry in lock.skills.values_mut() {
        if entry.source_type == "local" && !Path::new(&entry.source).is_absolute() {
            entry.source = normalize_lexical(&cwd.join(&entry.source))
                .to_string_lossy()
                .into_owned();
        }
    }
    if lock.version == 1 {
        lock.version = CURRENT_LOCAL_LOCK_VERSION;
    }
    Ok(lock)
}

fn portable_local_source(source: &str, lock_dir: &Path) -> String {
    let abs = if Path::new(source).is_absolute() {
        normalize_lexical(Path::new(source))
    } else {
        normalize_lexical(&lock_dir.join(source))
    };
    let base = normalize_lexical(lock_dir);
    let rel = rel_path(&base, &abs);
    let s = rel.replace('\\', "/");
    if s.is_empty() {
        ".".to_string()
    } else if s == ".." || s.starts_with("../") {
        s
    } else {
        format!("./{s}")
    }
}

fn rel_path(from: &Path, to: &Path) -> String {
    use std::path::Component;
    let from_c: Vec<Component<'_>> = from.components().collect();
    let to_c: Vec<Component<'_>> = to.components().collect();
    let mut common = 0;
    while common < from_c.len() && common < to_c.len() && from_c[common] == to_c[common] {
        common += 1;
    }
    let mut out = Vec::new();
    for _ in common..from_c.len() {
        out.push("..".to_string());
    }
    for c in &to_c[common..] {
        out.push(c.as_os_str().to_string_lossy().into_owned());
    }
    out.join("/")
}

pub fn write_local_lock(lock: &LocalSkillLockFile, cwd: &Path) -> Result<(), SkillsError> {
    let lock_path = get_local_lock_path(cwd);
    with_file_lock(&lock_path, SkillsError::local_lock_busy, || {
        write_local_lock_unlocked(lock, cwd, &lock_path)
    })
}

fn write_local_lock_unlocked(
    lock: &LocalSkillLockFile,
    cwd: &Path,
    lock_path: &Path,
) -> Result<(), SkillsError> {
    let mut normalized = lock.clone();
    for entry in normalized.skills.values_mut() {
        if entry.source_type == "local" {
            entry.source = portable_local_source(&entry.source, cwd);
        }
    }
    write_lock_file(lock_path, &normalized)
}

pub fn add_skills_to_local_lock(
    entries: &[(String, LocalSkillLockEntry)],
    cwd: &Path,
) -> Result<bool, SkillsError> {
    if entries.is_empty() {
        return Ok(false);
    }
    let lock_path = get_local_lock_path(cwd);
    with_file_lock(&lock_path, SkillsError::local_lock_busy, || {
        let mut lock = read_local_lock(cwd)?;
        let mut changed = false;
        for (name, entry) in entries {
            let mut next = entry.clone();
            if next.source_type == "local" {
                next.source = portable_local_source(&next.source, cwd);
            }
            let existing_matches = lock.skills.get(name).is_some_and(|cur| {
                let mut c = cur.clone();
                if c.source_type == "local" {
                    c.source = portable_local_source(&c.source, cwd);
                }
                c == next
            });
            if !existing_matches {
                lock.skills.insert(name.clone(), entry.clone());
                changed = true;
            }
        }
        if changed {
            write_local_lock_unlocked(&lock, cwd, &lock_path)?;
        }
        Ok(changed)
    })
}

pub fn remove_skill_from_local_lock(skill_name: &str, cwd: &Path) -> Result<bool, SkillsError> {
    let lock_path = get_local_lock_path(cwd);
    with_file_lock(&lock_path, SkillsError::local_lock_busy, || {
        let mut lock = read_local_lock(cwd)?;
        if lock.skills.remove(skill_name).is_none() {
            return Ok(false);
        }
        write_local_lock_unlocked(&lock, cwd, &lock_path)?;
        Ok(true)
    })
}

pub fn get_locked_skill_state(
    skill_name: &str,
    computed_hash: &str,
    cwd: &Path,
    dir_override: Option<&Path>,
) -> SkillLockState {
    let dir = dir_override
        .map(PathBuf::from)
        .unwrap_or_else(|| get_installed_skill_dir(skill_name, cwd));
    if !has_skill_md(&dir) {
        return SkillLockState::Missing;
    }
    if computed_hash.is_empty() {
        return SkillLockState::Modified;
    }
    match compute_skill_folder_hash(&dir) {
        Ok(h) if h == computed_hash => SkillLockState::Tracked,
        _ => SkillLockState::Modified,
    }
}
