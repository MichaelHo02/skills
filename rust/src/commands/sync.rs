// Source: src/commands/sync.ts
use crate::agents::definitions::{all_agent_ids, detect_installed_agents, get_agent};
use crate::agents::installer::install_skill_for_agent;
use crate::commands::args::{verify_cli_args, OptKind, OptionSpec};
use crate::config::SkillsConfig;
use crate::diagnostics::SkillsError;
use crate::lock::local::{add_skills_to_local_lock, LocalSkillLockEntry};
use crate::skills::discovery::{discover_skills, DiscoverOptions};
use crate::skills::hash::compute_skill_folder_hash;
use crate::skills::package_field::read_package_skills_field;
use crate::types::InstallMode;
use serde_json::Value;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

const SYNC_SPECS: &[OptionSpec] = &[
    OptionSpec {
        name: "agent",
        short: Some('a'),
        kind: OptKind::List {
            value: "an agent name",
        },
    },
    OptionSpec {
        name: "yes",
        short: Some('y'),
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "copy",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "dry-run",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "no-cleanup",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "no-remote",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "frozen-lockfile",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "no-frozen-lockfile",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "no-gitignore",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "recursive",
        short: Some('r'),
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
        name: "include",
        short: None,
        kind: OptKind::List { value: "a pattern" },
    },
    OptionSpec {
        name: "exclude",
        short: None,
        kind: OptKind::List { value: "a pattern" },
    },
];

pub fn run_sync(args: &[String], config: &SkillsConfig, cwd: &Path) -> Result<(), SkillsError> {
    let parsed = verify_cli_args(args, SYNC_SPECS)?;
    let dry_run = parsed.get_bool("dry-run");
    let mode = if parsed.get_bool("copy") {
        InstallMode::Copy
    } else {
        config
            .effective_install_mode()
            .unwrap_or(InstallMode::Symlink)
    };

    let valid_ids = all_agent_ids();
    let target_agents: Vec<&str> = if let Some(req) = parsed.get_list("agent") {
        let invalid: Vec<String> = req
            .iter()
            .filter(|a| !valid_ids.contains(&a.as_str()))
            .cloned()
            .collect();
        if !invalid.is_empty() {
            return Err(SkillsError::invalid_agents(&invalid, &valid_ids));
        }
        req.iter().map(String::as_str).collect()
    } else {
        let detected = detect_installed_agents(cwd);
        if detected.is_empty() {
            vec!["cursor"]
        } else {
            detected
        }
    };
    let has_universal = target_agents
        .iter()
        .any(|id| get_agent(id).is_some_and(|a| a.is_universal()));

    let mut dep_names: BTreeSet<String> = BTreeSet::new();
    let pkg_json_path = cwd.join("package.json");
    if let Ok(raw) = fs::read_to_string(&pkg_json_path) {
        if let Ok(val) = serde_json::from_str::<Value>(&raw) {
            for section in ["dependencies", "devDependencies", "optionalDependencies"] {
                if let Some(obj) = val.get(section).and_then(Value::as_object) {
                    for k in obj.keys() {
                        dep_names.insert(k.clone());
                    }
                }
            }
        }
    }

    let mut lock_entries: Vec<(String, LocalSkillLockEntry)> = Vec::new();
    let mut synced = 0usize;

    for pkg in dep_names {
        let pkg_dir = cwd.join("node_modules").join(&pkg);
        if !pkg_dir.is_dir() {
            continue;
        }
        let mut skills = discover_skills(
            &pkg_dir,
            None,
            &DiscoverOptions {
                include_internal: false,
                full_depth: false,
                include_duplicates: false,
            },
        )?;
        if let Some(decl) = read_package_skills_field(&pkg_dir) {
            for lp in decl.local_paths {
                let extra = discover_skills(&pkg_dir, Some(&lp), &DiscoverOptions::default())?;
                skills.extend(extra);
            }
        }
        for skill in skills {
            if dry_run {
                println!("Would sync {} from {pkg}", skill.name);
                synced += 1;
                continue;
            }
            let mut canon = None;
            for &aid in &target_agents {
                let res = install_skill_for_agent(&skill, aid, false, cwd, mode, has_universal)?;
                if res.success && canon.is_none() {
                    canon = Some(res.canonical_path);
                }
            }
            let hash_dir = canon.as_deref().unwrap_or_else(|| Path::new(&skill.path));
            let computed_hash = compute_skill_folder_hash(hash_dir).unwrap_or_default();
            lock_entries.push((
                skill.name.clone(),
                LocalSkillLockEntry {
                    source: pkg.clone(),
                    source_url: None,
                    git_ref: None,
                    commit: None,
                    source_type: "node_modules".to_string(),
                    skill_path: None,
                    skill_name: None,
                    version: None,
                    via: Some(pkg.clone()),
                    computed_hash,
                    computed_hash_scope: None,
                    subagents: None,
                    eve_hash: None,
                    well_known_digest: None,
                    install_mode: None,
                },
            ));
            synced += 1;
            println!("Synced {} from {pkg}", skill.name);
        }
    }

    if !dry_run && !lock_entries.is_empty() {
        let _ = add_skills_to_local_lock(&lock_entries, cwd)?;
    }
    println!("Synced {synced} skill(s) from node_modules.");
    Ok(())
}
