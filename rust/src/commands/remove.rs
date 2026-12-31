// Source: src/commands/remove.ts
use crate::agents::definitions::{all_agent_ids, get_agent};
use crate::agents::installer::{
    get_agent_base_dir, get_canonical_skills_dir, list_installed_skills, remove_dir_or_symlink,
};
use crate::commands::args::{verify_cli_args, OptKind, OptionSpec};
use crate::config::SkillsConfig;
use crate::diagnostics::SkillsError;
use crate::lock::global::remove_skill_from_global_lock;
use crate::lock::local::remove_skill_from_local_lock;
use crate::skills::sanitize::sanitize_name;
use crate::ui::prompts::confirm;
use serde_json::{json, Value};
use std::path::Path;

const REMOVE_SPECS: &[OptionSpec] = &[
    OptionSpec {
        name: "global",
        short: Some('g'),
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "yes",
        short: Some('y'),
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "all",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "quiet",
        short: Some('q'),
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "json",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "no-config",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "no-telemetry",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "agent",
        short: Some('a'),
        kind: OptKind::List {
            value: "an agent name",
        },
    },
    OptionSpec {
        name: "skill",
        short: Some('s'),
        kind: OptKind::List {
            value: "a skill name",
        },
    },
];

pub fn run_remove(args: &[String], _config: &SkillsConfig, cwd: &Path) -> Result<(), SkillsError> {
    let parsed = verify_cli_args(args, REMOVE_SPECS)?;
    let is_global = parsed.get_bool("global");
    let remove_all = parsed.get_bool("all");
    let yes = parsed.get_bool("yes") || remove_all;
    let quiet = parsed.get_bool("quiet");
    let as_json = parsed.get_bool("json");

    let mut targets: Vec<String> = parsed.positionals.clone();
    if let Some(s) = parsed.get_list("skill") {
        targets.extend(s.iter().cloned());
    }

    let valid_ids = all_agent_ids();
    let agent_filter: Option<Vec<&str>> = if let Some(req) = parsed.get_list("agent") {
        let invalid: Vec<String> = req
            .iter()
            .filter(|a| !valid_ids.contains(&a.as_str()))
            .cloned()
            .collect();
        if !invalid.is_empty() {
            return Err(SkillsError::invalid_agents(&invalid, &valid_ids));
        }
        Some(req.iter().map(String::as_str).collect())
    } else {
        None
    };

    let installed = list_installed_skills(is_global, cwd, None);
    let to_remove: Vec<String> = if remove_all || targets.iter().any(|t| t == "*") {
        installed.iter().map(|s| s.name.clone()).collect()
    } else {
        targets
    };

    if to_remove.is_empty() {
        if as_json {
            println!("[]");
            return Ok(());
        }
        if !quiet {
            println!("No skills specified to remove.");
        }
        return Ok(());
    }

    if !yes && !as_json && !confirm(&format!("Remove {} skill(s)?", to_remove.len()), false) {
        return Ok(());
    }

    let canonical_dir = get_canonical_skills_dir(is_global, cwd);
    let mut results: Vec<Value> = Vec::new();
    for name in &to_remove {
        let safe = sanitize_name(name);
        let mut removed_paths: Vec<String> = Vec::new();
        let mut had_any = false;

        let agents_to_clean: Vec<&str> = agent_filter.clone().unwrap_or_else(|| valid_ids.clone());
        for aid in agents_to_clean {
            if let Some(base) = get_agent_base_dir(aid, is_global, cwd) {
                let p = base.join(&safe);
                if p.symlink_metadata().is_ok() {
                    remove_dir_or_symlink(&p)
                        .map_err(|e| SkillsError::io("remove agent skill", e))?;
                    removed_paths.push(p.to_string_lossy().into_owned());
                    had_any = true;
                }
            }
        }

        if agent_filter.is_none() {
            let canon_p = canonical_dir.join(&safe);
            if canon_p.symlink_metadata().is_ok() {
                remove_dir_or_symlink(&canon_p)
                    .map_err(|e| SkillsError::io("remove canonical skill", e))?;
                removed_paths.push(canon_p.to_string_lossy().into_owned());
                had_any = true;
            }
            if is_global {
                let _ = remove_skill_from_global_lock(name)?;
            } else {
                let _ = remove_skill_from_local_lock(name, cwd)?;
            }
        } else if let Some(ref flt) = agent_filter {
            let all_universal_cleaned = flt
                .iter()
                .any(|aid| get_agent(aid).is_some_and(|a| a.is_universal()));
            if all_universal_cleaned {
                let canon_p = canonical_dir.join(&safe);
                if canon_p.symlink_metadata().is_ok() {
                    remove_dir_or_symlink(&canon_p)
                        .map_err(|e| SkillsError::io("remove canonical skill", e))?;
                    removed_paths.push(canon_p.to_string_lossy().into_owned());
                    had_any = true;
                }
            }
        }

        results.push(json!({
            "name": name,
            "removed": had_any,
            "paths": removed_paths,
        }));
        if !as_json && !quiet {
            if had_any {
                println!("Removed {name}");
            } else {
                println!("Skill {name} was not installed");
            }
        }
    }

    if as_json {
        let out = serde_json::to_string_pretty(&results)
            .map_err(|e| SkillsError::io("serialize remove JSON", e))?;
        println!("{out}");
    }
    Ok(())
}
