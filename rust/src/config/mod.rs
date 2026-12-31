// Source: src/config/schema.ts + loader.ts + editor.ts + cli.ts
pub mod paths;
use crate::config::paths::{discover_config_file, get_global_config_path, get_local_config_path};
use crate::diagnostics::SkillsError;
use crate::types::{InstallMode, Scope};
pub use paths::CONFIG_SCHEMA_URL;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::fs;
use std::path::Path;

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillsConfig {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub scope: Option<Scope>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub telemetry: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mode: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub lockfile: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub full_depth: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub include_internal: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exclude: Option<Vec<String>>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub duplicates: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub symlinks: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub audit: Option<bool>,
}

impl SkillsConfig {
    pub fn effective_install_mode(&self) -> Option<InstallMode> {
        match self.mode.as_deref() {
            Some("copy") => Some(InstallMode::Copy),
            Some("symlink") => Some(InstallMode::Symlink),
            _ => None,
        }
    }
}

pub const KNOWN_TOP_LEVEL_KEYS: &[&str] = &[
    "$schema",
    "scope",
    "telemetry",
    "mode",
    "lockfile",
    "gitignore",
    "audit",
    "fullDepth",
    "includeInternal",
    "exclude",
    "duplicates",
    "symlinks",
    "git",
    "agents",
    "wellKnown",
];

pub fn read_yaml_map(path: &Path) -> Result<serde_yaml::Mapping, SkillsError> {
    if !path.exists() {
        return Ok(serde_yaml::Mapping::new());
    }
    let raw = fs::read_to_string(path)
        .map_err(|e| SkillsError::io(&format!("read {}", path.display()), e))?;
    if raw.trim().is_empty() {
        return Ok(serde_yaml::Mapping::new());
    }
    let val: serde_yaml::Value = serde_yaml::from_str(&raw)
        .map_err(|e| SkillsError::invalid_config(&path.to_string_lossy(), &e.to_string()))?;
    match val {
        serde_yaml::Value::Mapping(m) => Ok(m),
        serde_yaml::Value::Null => Ok(serde_yaml::Mapping::new()),
        _ => Err(SkillsError::invalid_config(
            &path.to_string_lossy(),
            "expected a YAML mapping at root",
        )),
    }
}

pub fn yaml_value_to_json(val: &serde_yaml::Value) -> Value {
    match val {
        serde_yaml::Value::Null => Value::Null,
        serde_yaml::Value::Bool(b) => Value::Bool(*b),
        serde_yaml::Value::Number(n) => {
            if let Some(i) = n.as_i64() {
                Value::Number(i.into())
            } else if let Some(u) = n.as_u64() {
                Value::Number(u.into())
            } else if let Some(f) = n.as_f64() {
                serde_json::Number::from_f64(f).map_or(Value::Null, Value::Number)
            } else {
                Value::Null
            }
        }
        serde_yaml::Value::String(s) => Value::String(s.clone()),
        serde_yaml::Value::Sequence(seq) => {
            Value::Array(seq.iter().map(yaml_value_to_json).collect())
        }
        serde_yaml::Value::Mapping(map) => {
            let mut out = Map::new();
            for (k, v) in map {
                if let Some(ks) = k.as_str() {
                    out.insert(ks.to_string(), yaml_value_to_json(v));
                }
            }
            Value::Object(out)
        }
        serde_yaml::Value::Tagged(t) => yaml_value_to_json(&t.value),
    }
}

pub fn validate_yaml_file(path: &Path) -> Result<Vec<String>, SkillsError> {
    let map = read_yaml_map(path)?;
    let mut warnings = Vec::new();
    for (k, v) in &map {
        let Some(key) = k.as_str() else {
            continue;
        };
        if !KNOWN_TOP_LEVEL_KEYS.contains(&key) {
            warnings.push(format!("Unknown config key \"{key}\""));
            continue;
        }
        if key == "mode" {
            if let Some(s) = v.as_str() {
                if !matches!(s, "auto" | "symlink" | "copy") {
                    return Err(SkillsError::invalid_config(
                        &path.to_string_lossy(),
                        &format!("invalid mode \"{s}\" (expected auto, symlink, or copy)"),
                    ));
                }
            }
        }
        if key == "scope" {
            if let Some(s) = v.as_str() {
                if !matches!(s, "project" | "global") {
                    return Err(SkillsError::invalid_config(
                        &path.to_string_lossy(),
                        &format!("invalid scope \"{s}\" (expected project or global)"),
                    ));
                }
            }
        }
    }
    Ok(warnings)
}

pub fn load_effective_json(cwd: &Path, no_config: bool) -> Result<Map<String, Value>, SkillsError> {
    let mut merged = Map::new();
    if no_config {
        return Ok(merged);
    }
    if let Some(global) = discover_config_file(&get_global_config_path()) {
        if let Ok(map) = read_yaml_map(&global.path) {
            for (k, v) in &map {
                if let Some(ks) = k.as_str() {
                    merged.insert(ks.to_string(), yaml_value_to_json(v));
                }
            }
        }
    }
    if let Some(local) = discover_config_file(&get_local_config_path(cwd)) {
        if let Ok(map) = read_yaml_map(&local.path) {
            for (k, v) in &map {
                if let Some(ks) = k.as_str() {
                    merged.insert(ks.to_string(), yaml_value_to_json(v));
                }
            }
        }
    }
    Ok(merged)
}

pub fn load_cli_config(cwd: &Path, no_config: bool) -> SkillsConfig {
    let Ok(map) = load_effective_json(cwd, no_config) else {
        return SkillsConfig::default();
    };
    SkillsConfig {
        scope: match map.get("scope").and_then(Value::as_str) {
            Some("global") => Some(Scope::Global),
            Some("project") => Some(Scope::Project),
            _ => None,
        },
        telemetry: map.get("telemetry").and_then(Value::as_bool),
        mode: map.get("mode").and_then(Value::as_str).map(str::to_string),
        lockfile: map.get("lockfile").and_then(Value::as_bool),
        full_depth: map.get("fullDepth").and_then(Value::as_bool),
        include_internal: map.get("includeInternal").and_then(Value::as_bool),
        exclude: map.get("exclude").and_then(Value::as_array).map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_string)
                .collect()
        }),
        duplicates: map
            .get("duplicates")
            .and_then(Value::as_str)
            .map(str::to_string),
        symlinks: map
            .get("symlinks")
            .and_then(Value::as_str)
            .map(str::to_string),
        audit: match map.get("audit") {
            Some(Value::Bool(b)) => Some(*b),
            Some(Value::Object(o)) => o.get("enabled").and_then(Value::as_bool),
            _ => None,
        },
    }
}

pub fn parse_config_value(key: &str, raw_values: &[String]) -> serde_yaml::Value {
    let array_keys = [
        "exclude",
        "audit.exclude",
        "agents.include",
        "agents.exclude",
        "agents.default",
    ];
    if array_keys.contains(&key) {
        return serde_yaml::Value::Sequence(
            raw_values
                .iter()
                .map(|s| serde_yaml::Value::String(s.clone()))
                .collect(),
        );
    }
    let val = raw_values.join(" ");
    match val.as_str() {
        "true" => serde_yaml::Value::Bool(true),
        "false" => serde_yaml::Value::Bool(false),
        other => {
            if let Ok(n) = other.parse::<i64>() {
                serde_yaml::Value::Number(n.into())
            } else {
                serde_yaml::Value::String(other.to_string())
            }
        }
    }
}

pub fn set_yaml_value(path: &Path, key: &str, raw_values: &[String]) -> Result<(), SkillsError> {
    let mut root = read_yaml_map(path)?;
    let parts: Vec<&str> = key.split('.').collect();
    let new_val = parse_config_value(key, raw_values);
    if parts.len() == 1 {
        root.insert(serde_yaml::Value::String(parts[0].to_string()), new_val);
    } else if parts.len() == 2 {
        let top_key = serde_yaml::Value::String(parts[0].to_string());
        let mut sub = match root.remove(&top_key) {
            Some(serde_yaml::Value::Mapping(m)) => m,
            _ => serde_yaml::Mapping::new(),
        };
        sub.insert(serde_yaml::Value::String(parts[1].to_string()), new_val);
        root.insert(top_key, serde_yaml::Value::Mapping(sub));
    } else {
        return Err(SkillsError::invalid_option_value(
            "key",
            "a valid dot-notation config key",
        ));
    }
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent).map_err(|e| SkillsError::io("create config dir", e))?;
        }
    }
    let yaml_out = serde_yaml::to_string(&serde_yaml::Value::Mapping(root))
        .map_err(|e| SkillsError::io("serialize YAML config", e))?;
    fs::write(path, yaml_out).map_err(|e| SkillsError::io("write config", e))
}

pub fn unset_yaml_value(path: &Path, key: &str) -> Result<bool, SkillsError> {
    if !path.exists() {
        return Ok(false);
    }
    let mut root = read_yaml_map(path)?;
    let parts: Vec<&str> = key.split('.').collect();
    let removed = if parts.len() == 1 {
        root.remove(serde_yaml::Value::String(parts[0].to_string()))
            .is_some()
    } else if parts.len() == 2 {
        let top_key = serde_yaml::Value::String(parts[0].to_string());
        if let Some(serde_yaml::Value::Mapping(sub)) = root.get_mut(&top_key) {
            let r = sub
                .remove(serde_yaml::Value::String(parts[1].to_string()))
                .is_some();
            if sub.is_empty() {
                root.remove(&top_key);
            }
            r
        } else {
            false
        }
    } else {
        false
    };
    if removed {
        let yaml_out = if root.is_empty() {
            String::new()
        } else {
            serde_yaml::to_string(&serde_yaml::Value::Mapping(root))
                .map_err(|e| SkillsError::io("serialize YAML config", e))?
        };
        fs::write(path, yaml_out).map_err(|e| SkillsError::io("write config", e))?;
    }
    Ok(removed)
}

pub fn get_json_dot_value<'a>(map: &'a Map<String, Value>, key: &str) -> Option<&'a Value> {
    let parts: Vec<&str> = key.split('.').collect();
    if parts.len() == 1 {
        return map.get(parts[0]);
    }
    let mut cur = map.get(parts[0])?;
    for part in &parts[1..] {
        cur = cur.as_object()?.get(*part)?;
    }
    Some(cur)
}
