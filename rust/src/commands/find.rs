// Source: src/commands/find.ts
use crate::commands::args::{verify_cli_args, OptKind, OptionSpec};
use crate::diagnostics::SkillsError;
use crate::sources::search::{fetch_search_matches, normalize_search_owner};
use crate::ui::color::{cyan, dim, reset};

const FIND_SPECS: &[OptionSpec] = &[
    OptionSpec {
        name: "owner",
        short: None,
        kind: OptKind::String {
            value: "a GitHub owner",
            single: true,
        },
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

fn format_installs(count: u64) -> String {
    if count >= 1_000_000 {
        format!("{:.1}M installs", count as f64 / 1_000_000.0).replace(".0M", "M")
    } else if count >= 1_000 {
        format!("{:.1}K installs", count as f64 / 1_000.0).replace(".0K", "K")
    } else if count == 1 {
        "1 install".to_string()
    } else if count > 0 {
        format!("{count} installs")
    } else {
        String::new()
    }
}

pub fn run_find(args: &[String]) -> Result<(), SkillsError> {
    let parsed = verify_cli_args(args, FIND_SPECS)?;
    let owner =
        match parsed.get_string("owner") {
            Some(raw) => Some(normalize_search_owner(raw).ok_or_else(|| {
                SkillsError::invalid_option_value("--owner", "a valid GitHub owner")
            })?),
            None => None,
        };
    let query = parsed.positionals.join(" ");
    if query.trim().is_empty() {
        return Err(SkillsError::missing_option_value("find", "a search query"));
    }
    let results = fetch_search_matches(&query, owner.as_deref())?;
    if results.is_empty() {
        println!("{}No skills found for \"{query}\".{}", dim(), reset());
        return Ok(());
    }
    for skill in results {
        let installs = format_installs(skill.installs);
        let install_arg = if skill.source.is_empty() {
            skill.slug.clone()
        } else {
            format!("{}@{}", skill.source, skill.name)
        };
        println!(
            "{cyan}{install_arg}{reset}  {dim}{installs}{reset}",
            cyan = cyan(),
            dim = dim(),
            reset = reset()
        );
    }
    Ok(())
}
