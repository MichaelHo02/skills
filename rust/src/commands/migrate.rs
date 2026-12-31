// Source: src/commands/migrate.ts
use crate::agents::definitions::get_migratable_legacy_skills_dirs;
use crate::agents::installer::{copy_directory, get_canonical_skills_dir, is_path_safe};
use crate::commands::args::{verify_cli_args, OptKind, OptionSpec};
use crate::config::SkillsConfig;
use crate::diagnostics::SkillsError;
use crate::lock::global::read_skill_lock;
use crate::lock::local::read_local_lock;
use crate::skills::discovery::has_skill_md;
use crate::skills::sanitize::sanitize_name;
use crate::ui::prompts::confirm;
use serde_json::{json, Value};
use std::collections::HashSet;
use std::fs;
use std::path::Path;

const MIGRATE_SPECS: &[OptionSpec] = &[
    OptionSpec {
        name: "global",
        short: Some('g'),
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "dry-run",
        short: None,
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
        name: "json",
        short: None,
        kind: OptKind::Boolean,
    },
];

pub fn run_migrate(args: &[String], _config: &SkillsConfig, cwd: &Path) -> Result<(), SkillsError> {
    let parsed = verify_cli_args(args, MIGRATE_SPECS)?;
    let is_global = parsed.get_bool("global");
    let dry_run = parsed.get_bool("dry-run");
    let yes = parsed.get_bool("yes");
    let include_all = parsed.get_bool("all");
    let as_json = parsed.get_bool("json");

    let canonical_dir = get_canonical_skills_dir(is_global, cwd);
    let locked_names: HashSet<String> = if is_global {
        read_skill_lock()
            .map(|l| l.skills.keys().map(|k| sanitize_name(k)).collect())
            .unwrap_or_default()
    } else {
        read_local_lock(cwd)
            .map(|l| l.skills.keys().map(|k| sanitize_name(k)).collect())
            .unwrap_or_default()
    };

    let mut actions: Vec<(String, std::path::PathBuf, std::path::PathBuf)> = Vec::new();
    let mut skipped: Vec<Value> = Vec::new();
    let mut planned_skills: HashSet<String> = HashSet::new();

    for legacy_dir in get_migratable_legacy_skills_dirs(is_global, cwd) {
        let Ok(entries) = fs::read_dir(&legacy_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let src = entry.path();
            let Ok(meta) = fs::symlink_metadata(&src) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.is_dir() {
                continue;
            }
            if !has_skill_md(&src) {
                continue;
            }
            let skill = entry.file_name().to_string_lossy().into_owned();
            let safe = sanitize_name(&skill);
            if !include_all && !locked_names.contains(&safe) {
                skipped.push(
                    json!({ "reason": "untracked", "skill": skill, "from": src.to_string_lossy() }),
                );
                continue;
            }
            let dest = canonical_dir.join(&safe);
            if !is_path_safe(&canonical_dir, &dest) {
                skipped.push(json!({ "reason": "unsafe-destination", "skill": skill, "from": src.to_string_lossy() }));
                continue;
            }
            if dest.exists() {
                skipped.push(json!({ "reason": "conflict", "skill": skill, "from": src.to_string_lossy(), "to": dest.to_string_lossy() }));
                continue;
            }
            if !planned_skills.insert(safe) {
                skipped.push(
                    json!({ "reason": "duplicate", "skill": skill, "from": src.to_string_lossy() }),
                );
                continue;
            }
            actions.push((skill, src, dest));
        }
    }

    let mut applied: Vec<Value> = Vec::new();
    let mut failed: Vec<Value> = Vec::new();
    let action_json: Vec<Value> = actions
        .iter()
        .map(|(skill, from, to)| {
            json!({
                "kind": "copy",
                "skill": skill,
                "from": from.to_string_lossy(),
                "to": to.to_string_lossy(),
            })
        })
        .collect();

    if !dry_run
        && !actions.is_empty()
        && (yes || as_json || confirm(&format!("Migrate {} skill(s)?", actions.len()), true))
    {
        for (skill, from, to) in &actions {
            match copy_directory(from, to, from) {
                Ok(()) => applied.push(json!({
                    "kind": "copy",
                    "skill": skill,
                    "from": from.to_string_lossy(),
                    "to": to.to_string_lossy(),
                })),
                Err(e) => failed.push(json!({
                    "skill": skill,
                    "error": e.to_string(),
                })),
            }
        }
    }

    if as_json {
        let out = json!({
            "scope": if is_global { "global" } else { "project" },
            "dryRun": dry_run,
            "canonicalDir": canonical_dir.to_string_lossy(),
            "actions": action_json,
            "applied": applied,
            "skipped": skipped,
            "failed": failed,
        });
        println!(
            "{}",
            serde_json::to_string_pretty(&out)
                .map_err(|e| SkillsError::io("serialize migrate JSON", e))?
        );
    } else if actions.is_empty() {
        println!(
            "No {} legacy skills to migrate into {}.",
            if is_global { "global" } else { "project" },
            canonical_dir.display()
        );
    } else if dry_run {
        println!("Would migrate {} skill(s):", actions.len());
        for (skill, from, to) in &actions {
            println!("  {skill}: {} -> {}", from.display(), to.display());
        }
    } else {
        println!("Migrated {} skill(s).", applied.len());
    }

    if !failed.is_empty() {
        return Err(SkillsError::new(
            "SKILLS_MIGRATE_FAILED",
            "One or more skills failed to migrate",
        ));
    }
    Ok(())
}
