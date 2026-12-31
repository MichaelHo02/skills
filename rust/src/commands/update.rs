// Source: src/commands/update/update.ts + source.ts + prune.ts + relocation.ts + plugin-groups.ts + notice.ts
use crate::agents::installer::{get_canonical_skills_dir, install_skill_files_to_dir};
use crate::commands::add::resolve_source_to_disk;
use crate::commands::args::{verify_cli_args, OptKind, OptionSpec};
use crate::config::SkillsConfig;
use crate::diagnostics::SkillsError;
use crate::lock::local::{add_skills_to_local_lock, read_local_lock, LocalSkillLockEntry};
use crate::skills::discovery::{discover_skills, filter_skills, DiscoverOptions};
use crate::skills::hash::compute_skill_folder_hash;
use crate::skills::sanitize::sanitize_name;
use crate::types::Scope;
use serde_json::{json, Value};
use std::path::Path;

const UPDATE_SPECS: &[OptionSpec] = &[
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
        name: "yes",
        short: Some('y'),
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "source",
        short: None,
        kind: OptKind::String {
            value: "a lock source",
            single: true,
        },
    },
    OptionSpec {
        name: "prune",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "discover",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "bypass-audit",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "audit",
        short: None,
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
];

pub fn run_update(
    args: &[String],
    mode: &str,
    config: &SkillsConfig,
    cwd: &Path,
) -> Result<(), SkillsError> {
    let parsed = verify_cli_args(args, UPDATE_SPECS)?;
    let is_global = if parsed.get_bool("global") {
        true
    } else if parsed.get_bool("project") {
        false
    } else {
        config.scope == Some(Scope::Global)
    };
    let as_json = parsed.get_bool("json");
    let source_filter = parsed.get_string("source");
    let check_only = mode == "check";

    if is_global {
        if as_json {
            println!("[]");
        } else {
            println!("No global skill updates available.");
        }
        return Ok(());
    }

    let lock = read_local_lock(cwd)?;
    let canonical_dir = get_canonical_skills_dir(false, cwd);
    let mut updates: Vec<(String, LocalSkillLockEntry)> = Vec::new();
    let mut rows: Vec<Value> = Vec::new();

    for (name, entry) in &lock.skills {
        if !parsed.positionals.is_empty() && !parsed.positionals.contains(name) {
            continue;
        }
        if let Some(sf) = source_filter {
            if entry.source != sf {
                continue;
            }
        }
        let source_spec = entry.source_url.as_deref().unwrap_or(&entry.source);
        let resolved = resolve_source_to_disk(source_spec, cwd)?;
        let discovered = discover_skills(
            &resolved.root,
            None,
            &DiscoverOptions {
                include_internal: true,
                full_depth: true,
                include_duplicates: false,
            },
        )?;
        let match_name = entry.skill_name.as_deref().unwrap_or(name);
        let Some(mut skill) = filter_skills(discovered, &[match_name.to_string()])
            .into_iter()
            .next()
        else {
            rows.push(json!({ "name": name, "status": "missing-upstream" }));
            continue;
        };
        if entry.skill_name.is_some() {
            skill.renamed_from = entry.skill_name.clone();
            skill.name = name.clone();
        }
        let new_hash = compute_skill_folder_hash(Path::new(&skill.path)).unwrap_or_default();
        let changed = new_hash != entry.computed_hash || resolved.commit != entry.commit;
        if !changed {
            rows.push(json!({ "name": name, "status": "up-to-date" }));
            continue;
        }
        if check_only {
            rows.push(json!({ "name": name, "status": "update-available" }));
            if !as_json {
                println!("Update available for {name}");
            }
            continue;
        }
        let dest = canonical_dir.join(sanitize_name(name));
        install_skill_files_to_dir(&skill, &dest)?;
        let mut next_entry = entry.clone();
        next_entry.computed_hash = compute_skill_folder_hash(&dest).unwrap_or(new_hash);
        if resolved.commit.is_some() {
            next_entry.commit = resolved.commit.clone();
        }
        updates.push((name.clone(), next_entry));
        rows.push(json!({ "name": name, "status": "updated" }));
        if !as_json {
            println!("Updated {name}");
        }
    }

    if !check_only && !updates.is_empty() {
        let _ = add_skills_to_local_lock(&updates, cwd)?;
    }
    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&rows)
                .map_err(|e| SkillsError::io("serialize update JSON", e))?
        );
    } else if rows
        .iter()
        .all(|r| r.get("status").and_then(Value::as_str) == Some("up-to-date"))
    {
        println!("All skills are up to date.");
    }
    Ok(())
}
