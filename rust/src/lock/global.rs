// Source: src/lock/global.ts
use crate::diagnostics::SkillsError;
use crate::lock::file::{read_lock_file, with_file_lock, write_lock_file};
use crate::types::Scope;
use crate::ui::format::home_dir;
use crate::utils::constants::AGENTS_DIR;
use chrono::{SecondsFormat, Utc};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

const LOCK_FILE: &str = ".skill-lock.json";
pub const CURRENT_GLOBAL_LOCK_VERSION: u32 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillLockEntry {
    pub source: String,
    pub source_type: String,
    pub source_url: String,
    #[serde(rename = "ref", skip_serializing_if = "Option::is_none")]
    pub git_ref: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub commit: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_path: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub skill_name: Option<String>,
    pub skill_folder_hash: String,
    pub installed_at: String,
    pub updated_at: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub plugin_name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_base_url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub well_known_digest: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub install_mode: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DismissedPrompts {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub find_skills_prompt: Option<bool>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillLockFile {
    pub version: u32,
    pub skills: BTreeMap<String, SkillLockEntry>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub dismissed: Option<DismissedPrompts>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_selected_agents: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_selected_scope: Option<Scope>,
}

pub fn get_skill_lock_path() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_STATE_HOME") {
        if !xdg.is_empty() {
            return PathBuf::from(xdg).join("skills").join(LOCK_FILE);
        }
    }
    home_dir().join(AGENTS_DIR).join(LOCK_FILE)
}

pub fn get_github_token() -> Option<String> {
    std::env::var("GITHUB_TOKEN")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| std::env::var("GH_TOKEN").ok().filter(|s| !s.is_empty()))
}

pub fn read_skill_lock() -> Result<SkillLockFile, SkillsError> {
    let lock_path = get_skill_lock_path();
    let mut lock: SkillLockFile = read_lock_file(
        &lock_path,
        || SkillLockFile {
            version: CURRENT_GLOBAL_LOCK_VERSION,
            skills: BTreeMap::new(),
            dismissed: Some(DismissedPrompts::default()),
            last_selected_agents: None,
            last_selected_scope: None,
        },
        SkillsError::invalid_global_lock,
    )?;
    if lock.version < CURRENT_GLOBAL_LOCK_VERSION {
        lock.version = CURRENT_GLOBAL_LOCK_VERSION;
    }
    Ok(lock)
}

pub fn add_skills_to_global_lock(entries: &[(String, SkillLockEntry)]) -> Result<(), SkillsError> {
    if entries.is_empty() {
        return Ok(());
    }
    let lock_path = get_skill_lock_path();
    with_file_lock(&lock_path, SkillsError::global_lock_busy, || {
        let mut lock = read_skill_lock()?;
        let now = Utc::now().to_rfc3339_opts(SecondsFormat::Millis, true);
        for (name, entry) in entries {
            let mut next = entry.clone();
            next.installed_at = lock
                .skills
                .get(name)
                .map(|e| e.installed_at.clone())
                .unwrap_or_else(|| now.clone());
            next.updated_at = now.clone();
            lock.skills.insert(name.clone(), next);
        }
        write_lock_file(&lock_path, &lock)
    })
}

pub fn remove_skill_from_global_lock(skill_name: &str) -> Result<bool, SkillsError> {
    let lock_path = get_skill_lock_path();
    with_file_lock(&lock_path, SkillsError::global_lock_busy, || {
        let mut lock = read_skill_lock()?;
        if lock.skills.remove(skill_name).is_none() {
            return Ok(false);
        }
        write_lock_file(&lock_path, &lock)?;
        Ok(true)
    })
}
