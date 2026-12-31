// Source: src/commands/add/add.ts + pipeline.ts + targets.ts + output.ts + well-known.ts
use crate::agents::definitions::{all_agent_ids, detect_installed_agents, get_agent};
use crate::agents::installer::{check_install_names, install_skill_for_agent};
use crate::commands::args::{parse_cli_args, OptKind, OptionSpec};
use crate::config::SkillsConfig;
use crate::diagnostics::SkillsError;
use crate::lock::global::{add_skills_to_global_lock, read_skill_lock, SkillLockEntry};
use crate::lock::local::{add_skills_to_local_lock, read_local_lock, LocalSkillLockEntry};
use crate::skills::discovery::{discover_skills, filter_skills, DiscoverOptions};
use crate::skills::hash::compute_skill_folder_hash;
use crate::skills::sanitize::{sanitize_metadata, sanitize_name};
use crate::sources::download::download_source;
use crate::sources::git::{cleanup_temp_dir, clone_repo, get_head_commit};
use crate::sources::parser::{get_owner_repo, parse_add_source};
use crate::sources::wellknown::fetch_well_known_skills;
use crate::types::{InstallMode, Scope, Skill, SourceType};
use crate::ui::color::{bold, cyan, dim, green, reset};
use crate::ui::prompts::confirm;
use crate::utils::gitignore::add_paths_to_gitignore;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

pub const ADD_SPECS: &[OptionSpec] = &[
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
    OptionSpec {
        name: "list",
        short: Some('l'),
        kind: OptKind::Boolean,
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
        name: "symlink",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "rename",
        short: None,
        kind: OptKind::String {
            value: "a skill name",
            single: true,
        },
    },
    OptionSpec {
        name: "metadata",
        short: None,
        kind: OptKind::String {
            value: "JSON",
            single: true,
        },
    },
    OptionSpec {
        name: "subagent",
        short: None,
        kind: OptKind::List {
            value: "a subagent name",
        },
    },
    OptionSpec {
        name: "all",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "exclude",
        short: None,
        kind: OptKind::List {
            value: "a skill name",
        },
    },
    OptionSpec {
        name: "full-depth",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "no-full-depth",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "no-lockfile",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "no-telemetry",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "no-config",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "json",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "quiet",
        short: Some('q'),
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "audit",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "bypass-audit",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "gitignore",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "no-gitignore",
        short: None,
        kind: OptKind::Boolean,
    },
];

pub struct ResolvedSource {
    pub root: PathBuf,
    pub temp_dir: Option<PathBuf>,
    pub source_type: SourceType,
    pub lock_source: String,
    pub source_url: Option<String>,
    pub git_ref: Option<String>,
    pub commit: Option<String>,
    pub subpath: Option<String>,
    pub skill_filter: Option<String>,
}

impl Drop for ResolvedSource {
    fn drop(&mut self) {
        if let Some(ref td) = self.temp_dir {
            cleanup_temp_dir(td);
        }
    }
}

pub fn resolve_source_to_disk(raw: &str, cwd: &Path) -> Result<ResolvedSource, SkillsError> {
    let parsed = crate::sources::parser::parse_source_with_options(raw, None, cwd)
        .and_then(|_| parse_add_source(raw))?;
    match parsed.source_type {
        SourceType::Local => {
            let local_path = parsed
                .local_path
                .as_deref()
                .map(PathBuf::from)
                .unwrap_or_else(|| cwd.join(raw));
            if !local_path.exists() {
                return Err(SkillsError::not_found(&format!(
                    "Local path does not exist: {}",
                    local_path.display()
                )));
            }
            Ok(ResolvedSource {
                root: local_path.clone(),
                temp_dir: None,
                source_type: SourceType::Local,
                lock_source: local_path.to_string_lossy().into_owned(),
                source_url: None,
                git_ref: None,
                commit: None,
                subpath: parsed.subpath,
                skill_filter: parsed.skill_filter,
            })
        }
        SourceType::WellKnown => {
            let (temp_root, _entries) = fetch_well_known_skills(&parsed.url)?;
            Ok(ResolvedSource {
                root: temp_root.clone(),
                temp_dir: Some(temp_root),
                source_type: SourceType::WellKnown,
                lock_source: parsed.url.clone(),
                source_url: Some(parsed.url),
                git_ref: None,
                commit: None,
                subpath: None,
                skill_filter: parsed.skill_filter,
            })
        }
        SourceType::Download => {
            let temp_root = download_source(&parsed.url)?;
            Ok(ResolvedSource {
                root: temp_root.clone(),
                temp_dir: Some(temp_root),
                source_type: SourceType::Download,
                lock_source: parsed.url.clone(),
                source_url: Some(parsed.url),
                git_ref: None,
                commit: None,
                subpath: None,
                skill_filter: parsed.skill_filter,
            })
        }
        SourceType::Github | SourceType::Gitlab | SourceType::Git => {
            let cloned = clone_repo(&parsed.url, parsed.git_ref.as_deref())?;
            let commit = get_head_commit(&cloned);
            let lock_source = get_owner_repo(&parsed).unwrap_or_else(|| parsed.url.clone());
            Ok(ResolvedSource {
                root: cloned.clone(),
                temp_dir: Some(cloned),
                source_type: parsed.source_type,
                lock_source,
                source_url: Some(parsed.url),
                git_ref: parsed.git_ref,
                commit,
                subpath: parsed.subpath,
                skill_filter: parsed.skill_filter,
            })
        }
    }
}

fn validate_rename(raw: &str) -> Result<String, SkillsError> {
    if raw.contains('/') || raw.contains('\\') || raw.contains("..") || raw.trim().is_empty() {
        return Err(SkillsError::unsafe_path(&format!(
            "Invalid --rename value \"{raw}\": must be a single safe skill name"
        )));
    }
    let safe = sanitize_name(raw);
    if safe.is_empty() || safe == "." || safe == ".." {
        return Err(SkillsError::unsafe_path(&format!(
            "Invalid --rename value \"{raw}\""
        )));
    }
    Ok(safe)
}

pub fn run_add(args: &[String], config: &SkillsConfig, cwd: &Path) -> Result<(), SkillsError> {
    let parsed = parse_cli_args(args, ADD_SPECS, false);
    let as_json = parsed.get_bool("json");
    if let Some(err) = parsed.errors.first() {
        if as_json {
            println!("[]");
        }
        return Err(err.clone());
    }
    if parsed.positionals.is_empty() {
        if as_json {
            println!("[]");
        }
        return Err(SkillsError::missing_option_value("add", "a skill source"));
    }

    let install_all = parsed.get_bool("all");
    let list_only = parsed.get_bool("list");
    let quiet = parsed.get_bool("quiet") || as_json;
    let yes = parsed.get_bool("yes") || install_all;
    let no_lockfile = parsed.get_bool("no-lockfile") || config.lockfile == Some(false);
    let is_global = if parsed.get_bool("global") {
        true
    } else if parsed.get_bool("project") {
        false
    } else {
        config.scope == Some(Scope::Global)
    };

    let mode = if parsed.get_bool("copy") {
        InstallMode::Copy
    } else if parsed.get_bool("symlink") {
        InstallMode::Symlink
    } else {
        config
            .effective_install_mode()
            .unwrap_or(InstallMode::Symlink)
    };

    let full_depth = if parsed.get_bool("full-depth") {
        true
    } else if parsed.get_bool("no-full-depth") {
        false
    } else {
        config.full_depth.unwrap_or(false)
    };

    let rename_opt = parsed
        .get_string("rename")
        .map(validate_rename)
        .transpose()?;

    // Resolve target agents
    let valid_ids = all_agent_ids();
    let target_agents: Vec<&str> = if install_all {
        valid_ids.clone()
    } else if let Some(req) = parsed.get_list("agent") {
        if req.iter().any(|a| a == "*") {
            valid_ids.clone()
        } else {
            let invalid: Vec<String> = req
                .iter()
                .filter(|a| !valid_ids.contains(&a.as_str()))
                .cloned()
                .collect();
            if !invalid.is_empty() {
                if as_json {
                    println!("[]");
                }
                return Err(SkillsError::invalid_agents(&invalid, &valid_ids));
            }
            req.iter().map(String::as_str).collect()
        }
    } else {
        let detected = detect_installed_agents(cwd);
        if detected.is_empty() {
            vec!["cursor"]
        } else {
            detected
        }
    };

    let has_universal = target_agents.iter().any(|id| {
        get_agent(id).is_some_and(|a| a.is_universal() && !(is_global && !a.global_reads_canonical))
    });

    let mut json_rows: Vec<Value> = Vec::new();
    let mut local_lock_entries: Vec<(String, LocalSkillLockEntry)> = Vec::new();
    let mut global_lock_entries: Vec<(String, SkillLockEntry)> = Vec::new();
    let mut gitignore_paths: Vec<String> = Vec::new();

    for raw_source in &parsed.positionals {
        let resolved = resolve_source_to_disk(raw_source, cwd)?;
        let discover_opts = DiscoverOptions {
            include_internal: config.include_internal.unwrap_or(false),
            full_depth,
            include_duplicates: false,
        };
        let mut skills =
            discover_skills(&resolved.root, resolved.subpath.as_deref(), &discover_opts)?;

        if skills.is_empty() {
            return Err(SkillsError::not_found(&format!(
                "No valid skills (SKILL.md) found in {raw_source}"
            )));
        }

        // Apply skill filters (`-s` or `#@skill` / `owner/repo@skill`)
        let mut filters: Vec<String> = Vec::new();
        if let Some(list) = parsed.get_list("skill") {
            filters.extend(list.iter().cloned());
        }
        if let Some(ref f) = resolved.skill_filter {
            filters.push(f.clone());
        }
        if !install_all && !filters.is_empty() {
            skills = filter_skills(skills, &filters);
        }

        if let Some(excludes) = parsed.get_list("exclude") {
            skills.retain(|s| !excludes.iter().any(|ex| s.name.eq_ignore_ascii_case(ex)));
        }

        if skills.is_empty() {
            return Err(SkillsError::not_found(&format!(
                "No skills matched filter in {raw_source}"
            )));
        }

        if list_only {
            if as_json {
                for s in &skills {
                    json_rows.push(json!({
                        "name": s.name,
                        "description": s.description,
                        "path": s.path,
                    }));
                }
            } else {
                println!("{}Found {} skill(s){}\n", bold(), skills.len(), reset());
                for s in &skills {
                    println!(
                        "  {}{}{}\n    {}{}{}",
                        cyan(),
                        sanitize_metadata(&s.name),
                        reset(),
                        dim(),
                        sanitize_metadata(&s.description),
                        reset()
                    );
                }
            }
            continue;
        }

        if let Some(ref new_name) = rename_opt {
            if skills.len() != 1 {
                return Err(SkillsError::invalid_option_value(
                    "--rename",
                    "exactly one selected skill",
                ));
            }
            if let Some(skill) = skills.first_mut() {
                skill.renamed_from = Some(skill.name.clone());
                skill.name = new_name.clone();
            }
        }

        // Check install name collisions
        let new_names: Vec<String> = skills.iter().map(|s| s.name.clone()).collect();
        let locked_names: Vec<String> = if is_global {
            read_skill_lock()
                .map(|l| l.skills.keys().cloned().collect())
                .unwrap_or_default()
        } else {
            read_local_lock(cwd)
                .map(|l| l.skills.keys().cloned().collect())
                .unwrap_or_default()
        };
        check_install_names(&new_names, &locked_names)?;

        if !yes && !quiet && !confirm(&format!("Install {} skill(s)?", skills.len()), true) {
            continue;
        }

        for skill in &skills {
            let mut installed_paths: Vec<String> = Vec::new();
            let mut canonical_path: Option<PathBuf> = None;

            for &agent_id in &target_agents {
                let res =
                    install_skill_for_agent(skill, agent_id, is_global, cwd, mode, has_universal)?;
                if res.success {
                    if canonical_path.is_none() {
                        canonical_path = Some(res.canonical_path.clone());
                    }
                    let path_s = res.path.to_string_lossy().into_owned();
                    installed_paths.push(path_s);
                    if !is_global && parsed.get_bool("gitignore") {
                        if let Ok(rel) = res.path.strip_prefix(cwd) {
                            gitignore_paths.push(rel.to_string_lossy().replace('\\', "/"));
                        }
                    }
                }
            }

            let hash_dir = canonical_path
                .as_deref()
                .unwrap_or_else(|| Path::new(&skill.path));
            let computed_hash = compute_skill_folder_hash(hash_dir).unwrap_or_default();

            if !no_lockfile {
                let rel_skill_path = if resolved.source_type == SourceType::Local {
                    None
                } else {
                    Path::new(&skill.path)
                        .strip_prefix(&resolved.root)
                        .ok()
                        .map(|r| {
                            let s = r.to_string_lossy().replace('\\', "/");
                            if s.is_empty() {
                                "SKILL.md".to_string()
                            } else {
                                format!("{s}/SKILL.md")
                            }
                        })
                };
                if is_global {
                    global_lock_entries.push((
                        skill.name.clone(),
                        SkillLockEntry {
                            source: resolved.lock_source.clone(),
                            source_type: resolved.source_type.as_str().to_string(),
                            source_url: resolved
                                .source_url
                                .clone()
                                .unwrap_or_else(|| resolved.lock_source.clone()),
                            git_ref: resolved.git_ref.clone(),
                            commit: resolved.commit.clone(),
                            skill_path: rel_skill_path,
                            skill_name: skill.renamed_from.clone(),
                            skill_folder_hash: computed_hash.clone(),
                            installed_at: String::new(),
                            updated_at: String::new(),
                            plugin_name: None,
                            source_base_url: None,
                            well_known_digest: None,
                            install_mode: if mode == InstallMode::Copy {
                                Some("copy".to_string())
                            } else {
                                None
                            },
                        },
                    ));
                } else {
                    local_lock_entries.push((
                        skill.name.clone(),
                        LocalSkillLockEntry {
                            source: resolved.lock_source.clone(),
                            source_url: resolved.source_url.clone(),
                            git_ref: resolved.git_ref.clone(),
                            commit: resolved.commit.clone(),
                            source_type: resolved.source_type.as_str().to_string(),
                            skill_path: rel_skill_path,
                            skill_name: skill.renamed_from.clone(),
                            version: None,
                            via: None,
                            computed_hash: computed_hash.clone(),
                            computed_hash_scope: None,
                            subagents: None,
                            eve_hash: None,
                            well_known_digest: None,
                            install_mode: if mode == InstallMode::Copy {
                                Some("copy".to_string())
                            } else {
                                None
                            },
                        },
                    ));
                }
            }

            json_rows.push(json!({
                "name": skill.name,
                "status": "installed",
                "agents": target_agents,
                "paths": installed_paths,
                "computedHash": computed_hash,
            }));

            if !quiet {
                println!(
                    "{}✓{} {cyan}{}{reset} ({} agent(s))",
                    green(),
                    reset(),
                    sanitize_metadata(&skill.name),
                    target_agents.len(),
                    cyan = cyan(),
                    reset = reset()
                );
            }
        }
    }

    if !no_lockfile {
        if is_global {
            add_skills_to_global_lock(&global_lock_entries)?;
        } else {
            let _ = add_skills_to_local_lock(&local_lock_entries, cwd)?;
        }
    }

    if !gitignore_paths.is_empty() && !parsed.get_bool("no-gitignore") {
        let _ = add_paths_to_gitignore(cwd, &gitignore_paths);
    }

    if as_json {
        println!(
            "{}",
            serde_json::to_string_pretty(&json_rows)
                .map_err(|e| SkillsError::io("serialize add JSON", e))?
        );
    }
    Ok(())
}

// Re-export Skill to avoid unused import notice when refactoring
pub fn _skill_display_name(skill: &Skill) -> &str {
    &skill.name
}
