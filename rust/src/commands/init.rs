// Source: src/commands/init.ts
use crate::commands::args::verify_cli_args;
use crate::diagnostics::SkillsError;
use crate::skills::frontmatter::format_yaml_scalar;
use crate::sources::parser::normalize_lexical;
use crate::ui::color::{dim, reset, text};
use std::fs;
use std::path::Path;

pub fn run_init(args: &[String], cwd: &Path) -> Result<(), SkillsError> {
    let parsed = verify_cli_args(args, &[])?;
    let name = parsed.positionals.first().map(String::as_str).unwrap_or("");
    let skill_dir = if name.is_empty() {
        cwd.to_path_buf()
    } else {
        normalize_lexical(&cwd.join(name))
    };
    let skill_name = skill_dir
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            SkillsError::invalid_option_value("name", "a directory path with a skill name")
        })?;

    let skill_file = skill_dir.join("SKILL.md");
    let display_path = match skill_file.strip_prefix(cwd) {
        Ok(rel) => rel.to_string_lossy().replace('\\', "/"),
        Err(_) => skill_file.to_string_lossy().into_owned(),
    };
    let example_url_path = if skill_file.starts_with(cwd) {
        display_path.clone()
    } else {
        format!("{skill_name}/SKILL.md")
    };

    if skill_file.exists() {
        println!(
            "{}Skill already exists at {}{display_path}{}",
            text(),
            dim(),
            reset()
        );
        return Ok(());
    }

    if !name.is_empty() {
        fs::create_dir_all(&skill_dir).map_err(|e| SkillsError::io("create skill dir", e))?;
    }

    let yaml_name = format_yaml_scalar(&skill_name);
    let content = format!(
        "---\nname: {yaml_name}\ndescription: A brief description of what this skill does\n---\n\n# {skill_name}\n\nInstructions for the agent to follow when this skill is activated.\n\n## When to use\n\nDescribe when this skill should be used.\n\n## Instructions\n\n1. First step\n2. Second step\n3. Additional steps as needed\n"
    );
    fs::write(&skill_file, content).map_err(|e| SkillsError::io("write SKILL.md", e))?;

    println!(
        "{text}Initialized skill: {dim}{skill_name}{reset}\n\n{dim}Created:{reset}\n  {display_path}\n\n{dim}Next steps:{reset}\n  1. Edit {text}{display_path}{reset} to define your skill instructions\n  2. Update the {text}name{reset} and {text}description{reset} in the frontmatter\n\n{dim}Publishing:{reset}\n  {dim}GitHub:{reset}  Push to a repo, then {text}npx skills add <owner>/<repo>{reset}\n  {dim}URL:{reset}     Host the file, then {text}npx skills add https://example.com/{example_url_path}{reset}\n\nBrowse existing skills for inspiration at {text}https://skills.sh/{reset}\n",
        text = text(),
        dim = dim(),
        reset = reset(),
    );
    Ok(())
}
