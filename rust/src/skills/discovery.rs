// Source: src/skills/discovery.ts
use crate::diagnostics::SkillsError;
use crate::skills::frontmatter::parse_frontmatter;
use crate::skills::sanitize::sanitize_name;
use crate::sources::parser::normalize_lexical;
use crate::types::Skill;
use globset::Glob;
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use walkdir::WalkDir;

const STANDARD_SKILL_DIRS: &[&str] = &[
    "skills",
    "skills/.curated",
    "skills/.experimental",
    "skills/.system",
];

const SKIP_DIRS: &[&str] = &["node_modules", ".git", "__pycache__", "dist", "build"];

pub fn should_install_internal_skills() -> bool {
    matches!(
        std::env::var("INSTALL_INTERNAL_SKILLS").ok().as_deref(),
        Some("1") | Some("true")
    )
}

pub fn is_internal_skill(metadata: Option<&serde_json::Map<String, Value>>) -> bool {
    let Some(map) = metadata else {
        return false;
    };
    match map.get("internal") {
        Some(Value::Bool(true)) => true,
        Some(Value::String(s)) => s == "true" || s == "1",
        _ => false,
    }
}

pub fn find_skill_md_file(dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut fallback: Option<(String, PathBuf)> = None;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !name.eq_ignore_ascii_case("skill.md") {
            continue;
        }
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        if name == "SKILL.md" {
            return Some(path);
        }
        if fallback.as_ref().is_none_or(|(prev, _)| name < *prev) {
            fallback = Some((name, path));
        }
    }
    fallback.map(|(_, p)| p)
}

pub fn has_skill_md(dir: &Path) -> bool {
    find_skill_md_file(dir).is_some()
}

pub fn is_subpath_safe(base_path: &Path, subpath: &str) -> bool {
    let base = normalize_lexical(base_path);
    let target = normalize_lexical(&base.join(subpath));
    target == base || target.starts_with(&base)
}

pub fn parse_skill_md(skill_md_path: &Path, include_internal: bool) -> Option<Skill> {
    let raw = fs::read_to_string(skill_md_path).ok()?;
    let parsed = parse_frontmatter(&raw);
    let name = parsed
        .data
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();
    let description = parsed
        .data
        .get("description")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())?
        .to_string();

    let metadata = parsed
        .data
        .get("metadata")
        .and_then(Value::as_object)
        .cloned();
    if !include_internal && is_internal_skill(metadata.as_ref()) {
        return None;
    }

    let parent = skill_md_path.parent()?.to_path_buf();
    let md_file = skill_md_path
        .file_name()
        .map(|s| s.to_string_lossy().into_owned())
        .filter(|n| n != "SKILL.md");

    Some(Skill {
        name,
        description,
        path: parent.to_string_lossy().into_owned(),
        raw_content: Some(raw),
        plugin_names: None,
        metadata,
        renamed_from: None,
        skill_md_file: md_file,
    })
}

#[derive(Debug, Default, Clone)]
pub struct DiscoverOptions {
    pub include_internal: bool,
    pub full_depth: bool,
    pub include_duplicates: bool,
}

pub fn discover_skills(
    base_path: &Path,
    subpath: Option<&str>,
    opts: &DiscoverOptions,
) -> Result<Vec<Skill>, SkillsError> {
    let search_root = match subpath {
        Some(sub) if !sub.is_empty() => {
            if !is_subpath_safe(base_path, sub) {
                return Err(SkillsError::unsafe_subpath(sub));
            }
            base_path.join(sub)
        }
        _ => base_path.to_path_buf(),
    };
    if !search_root.exists() {
        return Ok(Vec::new());
    }

    let include_internal = opts.include_internal || should_install_internal_skills();
    let mut skills: Vec<Skill> = Vec::new();
    let mut seen_names: HashSet<String> = HashSet::new();
    let mut seen_paths: HashSet<PathBuf> = HashSet::new();

    let push_skill = |skill: Skill,
                      skills: &mut Vec<Skill>,
                      seen_names: &mut HashSet<String>,
                      seen_paths: &mut HashSet<PathBuf>| {
        let real = fs::canonicalize(&skill.path).unwrap_or_else(|_| PathBuf::from(&skill.path));
        if !seen_paths.insert(real) {
            return;
        }
        let key = sanitize_name(&skill.name);
        if opts.include_duplicates || seen_names.insert(key) {
            skills.push(skill);
        }
    };

    // 1. Check root SKILL.md
    if let Some(root_md) = find_skill_md_file(&search_root) {
        if let Some(skill) = parse_skill_md(&root_md, include_internal) {
            push_skill(skill, &mut skills, &mut seen_names, &mut seen_paths);
            if !opts.full_depth {
                return Ok(skills);
            }
        }
    }

    // 2. Check standard skill containers (`skills/`, `.curated/`, etc.)
    for rel in STANDARD_SKILL_DIRS {
        let container = search_root.join(rel);
        if !container.is_dir() {
            continue;
        }
        for entry in WalkDir::new(&container)
            .min_depth(1)
            .max_depth(3)
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                let name = e.file_name().to_string_lossy();
                !(e.file_type().is_dir()
                    && matches!(name.as_ref(), "node_modules" | ".git" | "__pycache__"))
            })
            .flatten()
        {
            if !entry.file_type().is_dir() {
                continue;
            }
            if let Some(md) = find_skill_md_file(entry.path()) {
                if let Some(skill) = parse_skill_md(&md, include_internal) {
                    push_skill(skill, &mut skills, &mut seen_names, &mut seen_paths);
                }
            }
        }
    }

    // 3. Fallback full-tree walk if none found or full_depth requested
    if skills.is_empty() || opts.full_depth {
        for entry in WalkDir::new(&search_root)
            .max_depth(if opts.full_depth { 8 } else { 5 })
            .follow_links(false)
            .into_iter()
            .filter_entry(|e| {
                if e.depth() == 0 {
                    return true;
                }
                let name = e.file_name().to_string_lossy();
                !(e.file_type().is_dir() && SKIP_DIRS.contains(&name.as_ref()))
            })
            .flatten()
        {
            if !entry.file_type().is_dir() {
                continue;
            }
            if let Some(md) = find_skill_md_file(entry.path()) {
                if let Some(skill) = parse_skill_md(&md, include_internal) {
                    push_skill(skill, &mut skills, &mut seen_names, &mut seen_paths);
                }
            }
        }
    }

    skills.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(skills)
}

pub fn filter_skills(skills: Vec<Skill>, patterns: &[String]) -> Vec<Skill> {
    if patterns.is_empty() {
        return skills;
    }
    if patterns.iter().any(|p| p == "*") {
        return skills;
    }
    skills
        .into_iter()
        .filter(|skill| {
            let norm = skill.name.to_lowercase().replace([' ', '_'], "-");
            patterns.iter().any(|pat| {
                if pat.contains('*') || pat.contains('?') || pat.contains('[') {
                    Glob::new(&pat.to_lowercase())
                        .ok()
                        .map(|g| {
                            let m = g.compile_matcher();
                            m.is_match(skill.name.to_lowercase()) || m.is_match(&norm)
                        })
                        .unwrap_or(false)
                } else {
                    let lp = pat.to_lowercase();
                    skill.name.eq_ignore_ascii_case(pat)
                        || norm == lp.replace([' ', '_'], "-")
                        || sanitize_name(&skill.name) == sanitize_name(pat)
                }
            })
        })
        .collect()
}
