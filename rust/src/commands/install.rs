// Source: src/commands/install.ts
use crate::agents::definitions::{all_agent_ids, detect_installed_agents, get_agent};
use crate::agents::installer::install_skill_for_agent;
use crate::commands::add::resolve_source_to_disk;
use crate::commands::args::{verify_cli_args, OptKind, OptionSpec};
use crate::config::SkillsConfig;
use crate::diagnostics::SkillsError;
use crate::lock::local::read_local_lock;
use crate::skills::discovery::{discover_skills, filter_skills, DiscoverOptions};
use crate::types::InstallMode;
use std::path::Path;

const INSTALL_SPECS: &[OptionSpec] = &[
    OptionSpec {
        name: "agent",
        short: Some('a'),
        kind: OptKind::List {
            value: "an agent name",
        },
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
        name: "force",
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
];

pub fn run_install_from_lock(
    args: &[String],
    config: &SkillsConfig,
    cwd: &Path,
) -> Result<(), SkillsError> {
    let parsed = verify_cli_args(args, INSTALL_SPECS)?;
    let dry_run = parsed.get_bool("dry-run");
    let lock = read_local_lock(cwd)?;
    if lock.skills.is_empty() {
        println!("No skills in skills-lock.json to restore.");
        return Ok(());
    }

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
    let mode = if parsed.get_bool("copy") {
        InstallMode::Copy
    } else {
        config
            .effective_install_mode()
            .unwrap_or(InstallMode::Symlink)
    };

    for (name, entry) in &lock.skills {
        if dry_run {
            println!("Would restore {name} from {}", entry.source);
            continue;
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
        let filtered = filter_skills(discovered, &[match_name.to_string()]);
        let Some(mut skill) = filtered.into_iter().next() else {
            return Err(SkillsError::not_found(&format!(
                "Could not find skill \"{name}\" in source {source_spec}"
            )));
        };
        if entry.skill_name.is_some() {
            skill.renamed_from = entry.skill_name.clone();
            skill.name = name.clone();
        }
        for &aid in &target_agents {
            let _ = install_skill_for_agent(&skill, aid, false, cwd, mode, has_universal)?;
        }
        println!("Restored {name}");
    }
    Ok(())
}
