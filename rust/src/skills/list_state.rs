// Source: src/skills/list-state.ts
use crate::agents::installer::InstalledSkill;
use crate::lock::local::{get_locked_skill_state, SkillLockState};
use crate::skills::sanitize::sanitize_name;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

#[derive(Debug, Clone)]
pub struct ListLockEntry {
    pub source: String,
    pub source_type: String,
    pub source_url: Option<String>,
    pub plugin_name: Option<String>,
    pub computed_hash: Option<String>,
    pub skill_name: Option<String>,
}

pub struct SkillListState {
    pub by_name: HashMap<String, ListLockEntry>,
    pub by_sanitized: HashMap<String, ListLockEntry>,
    pub missing: Vec<(String, ListLockEntry)>,
    pub statuses: HashMap<String, &'static str>,
}

impl SkillListState {
    pub fn get_lock_entry(&self, name: &str) -> Option<&ListLockEntry> {
        self.by_name
            .get(name)
            .or_else(|| self.by_sanitized.get(&sanitize_name(name)))
    }

    pub fn status_of(&self, name: &str) -> &'static str {
        self.statuses.get(name).copied().unwrap_or("untracked")
    }
}

pub fn get_skill_list_state(
    installed: &[InstalledSkill],
    locked: &BTreeMap<String, ListLockEntry>,
    cwd: &Path,
    filter_by_agent: bool,
) -> SkillListState {
    let mut by_name = HashMap::new();
    let mut by_sanitized = HashMap::new();
    for (name, entry) in locked {
        by_name.insert(name.clone(), entry.clone());
        by_sanitized.insert(sanitize_name(name), entry.clone());
    }

    let installed_names: HashSet<String> =
        installed.iter().map(|s| sanitize_name(&s.name)).collect();

    let missing = if filter_by_agent {
        Vec::new()
    } else {
        locked
            .iter()
            .filter(|(name, _)| !installed_names.contains(&sanitize_name(name)))
            .map(|(n, e)| (n.clone(), e.clone()))
            .collect()
    };

    let mut statuses = HashMap::new();
    for skill in installed {
        let lock_entry = by_name
            .get(&skill.name)
            .or_else(|| by_sanitized.get(&sanitize_name(&skill.name)));
        let status = match lock_entry {
            None => "untracked",
            Some(entry) => {
                if skill.scope == "project" {
                    if let Some(hash) = entry.computed_hash.as_deref() {
                        match get_locked_skill_state(
                            &skill.name,
                            hash,
                            cwd,
                            Some(&skill.canonical_path),
                        ) {
                            SkillLockState::Modified => "modified",
                            _ => "tracked",
                        }
                    } else {
                        "tracked"
                    }
                } else {
                    "tracked"
                }
            }
        };
        statuses.insert(skill.name.clone(), status);
    }

    SkillListState {
        by_name,
        by_sanitized,
        missing,
        statuses,
    }
}
