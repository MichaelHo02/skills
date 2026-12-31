// Source: src/commands/list.ts
use crate::agents::definitions::{all_agent_ids, get_agent};
use crate::agents::installer::{get_canonical_skills_dir, list_installed_skills};
use crate::commands::args::{verify_cli_args, OptKind, OptionSpec};
use crate::config::SkillsConfig;
use crate::diagnostics::{format_error, SkillsError};
use crate::lock::global::read_skill_lock;
use crate::lock::local::read_local_lock;
use crate::skills::list_state::{get_skill_list_state, ListLockEntry};
use crate::skills::sanitize::sanitize_metadata;
use crate::types::Scope;
use crate::ui::color::{bold, cyan, dim, reset, yellow};
use crate::ui::format::{format_display_path, format_list};
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::path::Path;

const LIST_SPECS: &[OptionSpec] = &[
    OptionSpec {
        name: "global",
        short: Some('g'),
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "project",
        short: Some('p'),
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
        name: "agent",
        short: Some('a'),
        kind: OptKind::List {
            value: "an agent name",
        },
    },
];

pub fn run_list(args: &[String], config: &SkillsConfig, cwd: &Path) -> Result<(), SkillsError> {
    let parsed = verify_cli_args(args, LIST_SPECS)?;
    let is_global = if parsed.get_bool("global") {
        true
    } else if parsed.get_bool("project") {
        false
    } else {
        config.scope == Some(Scope::Global)
    };
    let as_json = parsed.get_bool("json");

    let valid_ids = all_agent_ids();
    let agent_filter_vec: Option<Vec<&str>> = if let Some(requested) = parsed.get_list("agent") {
        let invalid: Vec<String> = requested
            .iter()
            .filter(|a| !valid_ids.contains(&a.as_str()))
            .cloned()
            .collect();
        if !invalid.is_empty() {
            println!(
                "{}",
                format_error(&SkillsError::invalid_agents(&invalid, &valid_ids))
            );
            return Err(SkillsError::invalid_agents(&invalid, &valid_ids));
        }
        Some(requested.iter().map(String::as_str).collect())
    } else {
        None
    };

    let installed = list_installed_skills(is_global, cwd, agent_filter_vec.as_deref());
    let mut locked: BTreeMap<String, ListLockEntry> = BTreeMap::new();
    if is_global {
        match read_skill_lock() {
            Ok(lf) => {
                for (name, e) in lf.skills {
                    locked.insert(
                        name,
                        ListLockEntry {
                            source: e.source,
                            source_type: e.source_type,
                            source_url: Some(e.source_url),
                            plugin_name: e.plugin_name,
                            computed_hash: None,
                            skill_name: e.skill_name,
                        },
                    );
                }
            }
            Err(e) => eprintln!("{}Warning: {}{}", yellow(), format_error(&e), reset()),
        }
    } else {
        match read_local_lock(cwd) {
            Ok(lf) => {
                for (name, e) in lf.skills {
                    locked.insert(
                        name,
                        ListLockEntry {
                            source: e.source,
                            source_type: e.source_type,
                            source_url: e.source_url,
                            plugin_name: None,
                            computed_hash: Some(e.computed_hash),
                            skill_name: e.skill_name,
                        },
                    );
                }
            }
            Err(e) => eprintln!("{}Warning: {}{}", yellow(), format_error(&e), reset()),
        }
    }

    let state = get_skill_list_state(&installed, &locked, cwd, agent_filter_vec.is_some());
    let scope_name = if is_global { "global" } else { "project" };

    if as_json {
        let mut rows: Vec<Value> = Vec::new();
        for skill in &installed {
            let entry = state.get_lock_entry(&skill.name);
            let display_agents: Vec<&str> = skill
                .agents
                .iter()
                .filter_map(|id| get_agent(id).map(|a| a.display_name))
                .collect();
            rows.push(json!({
                "name": skill.name,
                "path": skill.canonical_path.to_string_lossy(),
                "scope": skill.scope,
                "agents": display_agents,
                "agentIds": skill.agents,
                "source": entry.map(|e| e.source.as_str()),
                "sourceUrl": entry.and_then(|e| e.source_url.as_deref()),
                "sourceType": entry.map(|e| e.source_type.as_str()),
                "renamedFrom": entry.and_then(|e| e.skill_name.as_deref()),
                "status": state.status_of(&skill.name),
            }));
        }
        for (name, entry) in &state.missing {
            rows.push(json!({
                "name": name,
                "path": Value::Null,
                "scope": scope_name,
                "agents": [],
                "agentIds": [],
                "source": entry.source,
                "sourceUrl": entry.source_url,
                "sourceType": entry.source_type,
                "renamedFrom": entry.skill_name,
                "status": "missing",
            }));
        }
        let output = serde_json::to_string_pretty(&rows)
            .map_err(|e| SkillsError::io("serialize list JSON", e))?;
        println!("{output}");
        return Ok(());
    }

    let scope_label = if is_global { "Global" } else { "Project" };
    if installed.is_empty() && state.missing.is_empty() {
        let hint = if is_global {
            "project skills without -g"
        } else {
            "global skills with -g"
        };
        println!(
            "{dim}No {} skills found.{reset}\n{dim}Try listing {hint}{reset}",
            scope_label.to_lowercase(),
            dim = dim(),
            reset = reset()
        );
        return Ok(());
    }

    let canonical_dir = get_canonical_skills_dir(is_global, cwd);
    println!(
        "{bold}{scope_label} Skills{reset}  {dim}{}{reset}\n",
        format_display_path(&canonical_dir, cwd),
        bold = bold(),
        dim = dim(),
        reset = reset()
    );
    for skill in &installed {
        let entry = state.get_lock_entry(&skill.name);
        let agent_names: Vec<String> = skill
            .agents
            .iter()
            .filter_map(|id| get_agent(id).map(|a| a.display_name.to_string()))
            .collect();
        let agent_info = if agent_names.is_empty() {
            format!("{}not linked{}", yellow(), reset())
        } else {
            format_list(&agent_names, 3)
        };
        let source_label = entry
            .map(|e| sanitize_metadata(&e.source))
            .unwrap_or_else(|| format!("{}untracked{}", yellow(), reset()));
        let badge = if state.status_of(&skill.name) == "modified" {
            format!("  {}modified{}", yellow(), reset())
        } else {
            String::new()
        };
        println!(
            "{cyan}{}{reset}{badge}\n  {dim}Agents:{reset} {agent_info}  {dim}·{reset}  {dim}Source:{reset} {source_label}",
            sanitize_metadata(&skill.name),
            cyan = cyan(),
            dim = dim(),
            reset = reset()
        );
    }
    if !state.missing.is_empty() {
        println!(
            "\n{}Missing{} {}(not on disk){}",
            bold(),
            reset(),
            dim(),
            reset()
        );
        for (name, entry) in &state.missing {
            println!(
                "  {}{}{}  {}Source:{} {}",
                cyan(),
                sanitize_metadata(name),
                reset(),
                dim(),
                reset(),
                sanitize_metadata(&entry.source)
            );
        }
    }
    println!();
    Ok(())
}
