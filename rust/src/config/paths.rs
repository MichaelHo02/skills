// Source: src/config/paths.ts
use crate::diagnostics::SkillsError;
use crate::ui::format::home_dir;
use std::path::{Path, PathBuf};

pub const LOCAL_CONFIG_FILE: &str = "skills.config.yaml";
pub const GLOBAL_CONFIG_FILE: &str = "config.yaml";
pub const CONFIG_SCHEMA_URL: &str = "https://skills.sh/schemas/config.json";

pub fn get_global_config_dir() -> PathBuf {
    if let Ok(xdg) = std::env::var("XDG_CONFIG_HOME") {
        let t = xdg.trim();
        if !t.is_empty() {
            return PathBuf::from(t).join("skills");
        }
    }
    home_dir().join(".config").join("skills")
}

pub fn get_global_config_path() -> PathBuf {
    get_global_config_dir().join(GLOBAL_CONFIG_FILE)
}

pub fn get_local_config_path(cwd: &Path) -> PathBuf {
    cwd.join(LOCAL_CONFIG_FILE)
}

pub fn get_yml_alias_path(canonical: &Path) -> Option<PathBuf> {
    let name = canonical.file_name()?.to_string_lossy();
    let stem = name.strip_suffix(".yaml")?;
    Some(canonical.with_file_name(format!("{stem}.yml")))
}

pub struct DiscoveredConfig {
    pub path: PathBuf,
    pub warning: Option<SkillsError>,
}

pub fn discover_config_file(canonical: &Path) -> Option<DiscoveredConfig> {
    let yaml_exists = canonical.exists();
    let yml_path = get_yml_alias_path(canonical);
    let yml_exists = yml_path.as_ref().is_some_and(|p| p.exists());
    if yaml_exists && yml_exists {
        let ignored = yml_path
            .as_ref()
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_default();
        return Some(DiscoveredConfig {
            path: canonical.to_path_buf(),
            warning: Some(SkillsError::duplicate_config_file(
                &canonical.to_string_lossy(),
                &ignored,
            )),
        });
    }
    if yaml_exists {
        return Some(DiscoveredConfig {
            path: canonical.to_path_buf(),
            warning: None,
        });
    }
    if yml_exists {
        return Some(DiscoveredConfig {
            path: yml_path?,
            warning: None,
        });
    }
    None
}
