// Source: src/commands/use.ts
use crate::commands::add::resolve_source_to_disk;
use crate::commands::args::{verify_cli_args, OptKind, OptionSpec};
use crate::config::SkillsConfig;
use crate::diagnostics::SkillsError;
use crate::skills::discovery::{
    discover_skills, filter_skills, find_skill_md_file, DiscoverOptions,
};
use std::fs;
use std::path::Path;

const USE_SPECS: &[OptionSpec] = &[
    OptionSpec {
        name: "skill",
        short: Some('s'),
        kind: OptKind::String {
            value: "a skill name",
            single: true,
        },
    },
    OptionSpec {
        name: "agent",
        short: Some('a'),
        kind: OptKind::List {
            value: "an agent name",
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
        name: "no-config",
        short: None,
        kind: OptKind::Boolean,
    },
];

pub fn run_use(args: &[String], _config: &SkillsConfig, cwd: &Path) -> Result<(), SkillsError> {
    let parsed = verify_cli_args(args, USE_SPECS)?;
    let source = parsed
        .positionals
        .first()
        .ok_or_else(|| SkillsError::missing_option_value("use", "a skill source"))?;

    let resolved = resolve_source_to_disk(source, cwd)?;
    let mut skills = discover_skills(
        &resolved.root,
        resolved.subpath.as_deref(),
        &DiscoverOptions {
            include_internal: false,
            full_depth: parsed.get_bool("full-depth"),
            include_duplicates: false,
        },
    )?;

    if let Some(filter) = parsed
        .get_string("skill")
        .or(resolved.skill_filter.as_deref())
    {
        skills = filter_skills(skills, &[filter.to_string()]);
    }
    let Some(skill) = skills.into_iter().next() else {
        return Err(SkillsError::not_found(&format!(
            "No matching skill found in {source}"
        )));
    };
    let md = find_skill_md_file(Path::new(&skill.path))
        .ok_or_else(|| SkillsError::not_found("SKILL.md not found"))?;
    let content = fs::read_to_string(md).map_err(|e| SkillsError::io("read SKILL.md", e))?;
    println!("{content}");
    Ok(())
}
