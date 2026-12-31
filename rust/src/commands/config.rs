// Source: src/commands/config.ts
use crate::commands::args::{verify_cli_args, OptKind, OptionSpec};
use crate::config::paths::{discover_config_file, get_global_config_path, get_local_config_path};
use crate::config::{
    get_json_dot_value, load_effective_json, set_yaml_value, unset_yaml_value, validate_yaml_file,
    CONFIG_SCHEMA_URL,
};
use crate::diagnostics::SkillsError;
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

const CONFIG_SPECS: &[OptionSpec] = &[
    OptionSpec {
        name: "local",
        short: Some('l'),
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "global",
        short: Some('g'),
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "json",
        short: None,
        kind: OptKind::Boolean,
    },
    OptionSpec {
        name: "force",
        short: None,
        kind: OptKind::Boolean,
    },
];

fn target_path(is_global: bool, cwd: &Path) -> PathBuf {
    if is_global {
        get_global_config_path()
    } else {
        get_local_config_path(cwd)
    }
}

pub fn show_config_help() {
    println!(
        "Usage: skills config [subcommand] [options]\n\nSubcommands:\n  list (default)            Show effective merged config\n  get <key>                 Print a single config value\n  set <key> <value...>      Set a config key\n  unset <key>               Remove a config key\n  path                      Print resolved config file path(s)\n  init                      Create a starter config file\n  validate                  Validate config file(s) strictly\n"
    );
}

pub fn run_config(args: &[String], cwd: &Path) -> Result<(), SkillsError> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        show_config_help();
        return Ok(());
    }
    let parsed = verify_cli_args(args, CONFIG_SPECS)?;
    if parsed.get_bool("local") && parsed.get_bool("global") {
        return Err(SkillsError::invalid_option_value(
            "--local / --global",
            "only one of --local or --global",
        ));
    }
    let is_global = parsed.get_bool("global");
    let as_json = parsed.get_bool("json");
    let sub = parsed
        .positionals
        .first()
        .map(String::as_str)
        .unwrap_or("list");

    match sub {
        "list" => {
            let eff = load_effective_json(cwd, false)?;
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&eff)
                        .map_err(|e| SkillsError::io("serialize config JSON", e))?
                );
            } else if eff.is_empty() {
                println!("(no configuration set)");
            } else {
                for (k, v) in eff {
                    println!("{k}: {v}");
                }
            }
            Ok(())
        }
        "get" => {
            let key = parsed
                .positionals
                .get(1)
                .ok_or_else(|| SkillsError::missing_option_value("config get", "a config key"))?;
            let eff = load_effective_json(cwd, false)?;
            let val = get_json_dot_value(&eff, key);
            if as_json {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&val.cloned().unwrap_or(Value::Null))
                        .map_err(|e| SkillsError::io("serialize config JSON", e))?
                );
            } else if let Some(v) = val {
                match v {
                    Value::String(s) => println!("{s}"),
                    other => println!("{other}"),
                }
            }
            Ok(())
        }
        "set" => {
            let key = parsed
                .positionals
                .get(1)
                .ok_or_else(|| SkillsError::missing_option_value("config set", "a config key"))?;
            if parsed.positionals.len() < 3 {
                return Err(SkillsError::missing_option_value(
                    "config set",
                    "at least one value",
                ));
            }
            let values = &parsed.positionals[2..];
            let path = target_path(is_global, cwd);
            set_yaml_value(&path, key, values)?;
            println!("Set {key} in {}", path.display());
            Ok(())
        }
        "unset" => {
            let key = parsed
                .positionals
                .get(1)
                .ok_or_else(|| SkillsError::missing_option_value("config unset", "a config key"))?;
            let path = target_path(is_global, cwd);
            let _ = unset_yaml_value(&path, key)?;
            println!("Unset {key} in {}", path.display());
            Ok(())
        }
        "path" => {
            let local = get_local_config_path(cwd);
            let global = get_global_config_path();
            if as_json {
                println!(
                    "{}",
                    json!({
                        "local": local.to_string_lossy(),
                        "global": global.to_string_lossy(),
                    })
                );
            } else if is_global {
                println!("{}", global.display());
            } else {
                println!("{}", local.display());
            }
            Ok(())
        }
        "init" => {
            let path = target_path(is_global, cwd);
            if path.exists() && !parsed.get_bool("force") {
                return Err(SkillsError::invalid_option_value(
                    "init",
                    "non-existing file (or pass --force)",
                ));
            }
            if let Some(parent) = path.parent() {
                fs::create_dir_all(parent).map_err(|e| SkillsError::io("create config dir", e))?;
            }
            let content = format!(
                "# yaml-language-server: $schema={CONFIG_SCHEMA_URL}\n# mode: auto\n# lockfile: true\n"
            );
            fs::write(&path, content).map_err(|e| SkillsError::io("write config", e))?;
            println!("Initialized config at {}", path.display());
            Ok(())
        }
        "validate" => {
            let mut all_warnings = Vec::new();
            let mut checked = 0usize;
            for p in [get_global_config_path(), get_local_config_path(cwd)] {
                if let Some(disc) = discover_config_file(&p) {
                    checked += 1;
                    if let Some(w) = disc.warning {
                        all_warnings.push(w.to_string());
                    }
                    all_warnings.extend(validate_yaml_file(&disc.path)?);
                }
            }
            if as_json {
                println!(
                    "{}",
                    json!({ "checked": checked, "valid": all_warnings.is_empty(), "warnings": all_warnings })
                );
            } else if all_warnings.is_empty() {
                println!("Config is valid ({checked} file(s) checked).");
            } else {
                for w in &all_warnings {
                    eprintln!("Warning: {w}");
                }
            }
            if !all_warnings.is_empty() {
                return Err(SkillsError::invalid_config(
                    "config",
                    "validation reported warnings",
                ));
            }
            Ok(())
        }
        other => Err(SkillsError::unknown_command(&format!("config {other}"))),
    }
}
