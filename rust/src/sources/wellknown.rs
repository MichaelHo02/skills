// Source: src/sources/wellknown.ts
use crate::diagnostics::SkillsError;
use crate::sources::git::make_temp_dir;
use serde::Deserialize;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

#[derive(Debug, Clone, Deserialize)]
pub struct WellKnownSkillEntry {
    pub name: String,
    pub description: Option<String>,
    pub files: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct WellKnownIndex {
    pub skills: Vec<WellKnownSkillEntry>,
}

pub fn fetch_well_known_skills(
    base_url: &str,
) -> Result<(PathBuf, Vec<WellKnownSkillEntry>), SkillsError> {
    let base = base_url.trim_end_matches('/');
    let index_url = format!("{base}/.well-known/skills/index.json");
    let resp = ureq::get(&index_url)
        .timeout(Duration::from_secs(15))
        .call()
        .map_err(|e| {
            SkillsError::not_found(&format!("Well-known index unavailable at {index_url}: {e}"))
        })?;
    let index: WellKnownIndex = resp
        .into_json()
        .map_err(|e| SkillsError::invalid_option_value("well-known index", &e.to_string()))?;

    let temp_root = make_temp_dir("skills-wellknown")?;
    for entry in &index.skills {
        let skill_dir = temp_root.join("skills").join(&entry.name);
        fs::create_dir_all(&skill_dir).map_err(|e| SkillsError::io("create well-known dir", e))?;
        for file_rel in &entry.files {
            if file_rel.contains("..") || file_rel.starts_with('/') {
                return Err(SkillsError::unsafe_subpath(file_rel));
            }
            let file_url = format!("{base}/.well-known/skills/{}/{file_rel}", entry.name);
            let fresp = ureq::get(&file_url)
                .timeout(Duration::from_secs(15))
                .call()
                .map_err(|e| SkillsError::io(&format!("fetch {file_url}"), e))?;
            let text = fresp
                .into_string()
                .map_err(|e| SkillsError::io(&format!("read {file_url}"), e))?;
            let dest = skill_dir.join(file_rel);
            if let Some(parent) = dest.parent() {
                fs::create_dir_all(parent).map_err(|e| SkillsError::io("create parent", e))?;
            }
            fs::write(&dest, text).map_err(|e| SkillsError::io("write well-known file", e))?;
        }
    }
    Ok((temp_root, index.skills))
}
