// Source: src/agents/installer.ts
use crate::agents::definitions::{get_agent, AGENT_SPECS};
use crate::diagnostics::SkillsError;
use crate::skills::discovery::{find_skill_md_file, parse_skill_md};
use crate::skills::frontmatter::set_frontmatter_name;
use crate::skills::hash::{is_allowed_link_target, is_excluded, link_root};
use crate::skills::sanitize::sanitize_name;
use crate::sources::parser::normalize_lexical;
use crate::types::{InstallMode, Skill};
use crate::ui::format::home_dir;
use crate::utils::constants::{AGENTS_DIR, SKILLS_SUBDIR};
use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct InstalledSkill {
    pub name: String,
    pub description: String,
    pub path: PathBuf,
    pub canonical_path: PathBuf,
    pub scope: &'static str,
    pub agents: Vec<&'static str>,
}

#[derive(Debug, Clone)]
pub struct InstallResult {
    pub success: bool,
    pub path: PathBuf,
    pub canonical_path: PathBuf,
    pub mode: InstallMode,
    pub symlink_failed: bool,
    pub skipped: bool,
    pub error: Option<String>,
}

pub fn is_path_safe(base_path: &Path, target_path: &Path) -> bool {
    let base = normalize_lexical(base_path);
    let target = normalize_lexical(target_path);
    target == base || target.starts_with(&base)
}

pub fn get_canonical_skills_dir(is_global: bool, cwd: &Path) -> PathBuf {
    let root = if is_global {
        home_dir()
    } else {
        cwd.to_path_buf()
    };
    root.join(AGENTS_DIR).join(SKILLS_SUBDIR)
}

pub fn get_agent_base_dir(agent_id: &str, is_global: bool, cwd: &Path) -> Option<PathBuf> {
    let spec = get_agent(agent_id)?;
    if is_global {
        spec.resolve_global_skills_dir()
    } else {
        Some(spec.resolve_project_skills_dir(cwd))
    }
}

pub fn check_install_names(names: &[String], locked: &[String]) -> Result<(), SkillsError> {
    let mut seen: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    for name in names {
        let folder = sanitize_name(name);
        if let Some(first) = seen.get(&folder) {
            if first != name {
                return Err(SkillsError::new(
                    "SKILLS_INSTALL_NAME_COLLISION",
                    format!("Skills \"{first}\" and \"{name}\" both map to folder \"{folder}\""),
                ));
            }
        }
        seen.insert(folder, name.clone());
    }
    for first in locked {
        let folder = sanitize_name(first);
        if let Some(second) = seen.get(&folder) {
            if first != second {
                return Err(SkillsError::new(
                    "SKILLS_INSTALL_NAME_COLLISION",
                    format!("Skill \"{second}\" collides with locked skill \"{first}\" (folder \"{folder}\")"),
                ));
            }
        }
    }
    Ok(())
}

pub fn copy_directory(src: &Path, dest: &Path, root: &Path) -> io::Result<()> {
    fs::create_dir_all(dest)?;
    let mut ancestors = HashSet::new();
    if let Ok(real) = fs::canonicalize(src) {
        ancestors.insert(real);
    }
    copy_dir_inner(src, dest, root, &ancestors)
}

fn copy_dir_inner(
    src: &Path,
    dest: &Path,
    root: &Path,
    ancestors: &HashSet<PathBuf>,
) -> io::Result<()> {
    for entry_res in fs::read_dir(src)? {
        let entry = entry_res?;
        let name = entry.file_name();
        let name_str = name.to_string_lossy();
        let ftype = entry.file_type()?;
        let mut is_dir = ftype.is_dir();
        if is_excluded(&name_str, is_dir) {
            continue;
        }
        let src_path = entry.path();
        let dest_path = dest.join(&name);

        if ftype.is_symlink() {
            let Ok(target) = fs::canonicalize(&src_path) else {
                continue;
            };
            if !is_allowed_link_target(root, &target) {
                continue;
            }
            let Ok(meta) = fs::metadata(&target) else {
                continue;
            };
            is_dir = meta.is_dir();
            if is_dir && is_excluded(&name_str, true) {
                continue;
            }
            if is_dir {
                if ancestors.contains(&target) {
                    continue;
                }
                let mut next_anc = ancestors.clone();
                next_anc.insert(target.clone());
                fs::create_dir_all(&dest_path)?;
                copy_dir_inner(&target, &dest_path, root, &next_anc)?;
            } else {
                fs::copy(&target, &dest_path)?;
            }
        } else if is_dir {
            let real = fs::canonicalize(&src_path).unwrap_or_else(|_| src_path.clone());
            if ancestors.contains(&real) {
                continue;
            }
            let mut next_anc = ancestors.clone();
            next_anc.insert(real);
            fs::create_dir_all(&dest_path)?;
            copy_dir_inner(&src_path, &dest_path, root, &next_anc)?;
        } else if ftype.is_file() {
            fs::copy(&src_path, &dest_path)?;
        }
    }
    Ok(())
}

pub fn remove_dir_or_symlink(path: &Path) -> io::Result<()> {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Ok(());
    };
    if meta.file_type().is_symlink() || meta.is_file() {
        fs::remove_file(path)
    } else {
        fs::remove_dir_all(path)
    }
}

pub fn install_skill_files_to_dir(skill: &Skill, dest_dir: &Path) -> Result<(), SkillsError> {
    let src_dir = Path::new(&skill.path);
    let root = link_root(src_dir).map_err(|e| SkillsError::io("resolve skill root", e))?;
    remove_dir_or_symlink(dest_dir).map_err(|e| SkillsError::io("clean target dir", e))?;
    copy_directory(src_dir, dest_dir, &root).map_err(|e| SkillsError::io("copy skill files", e))?;
    if skill.renamed_from.is_some() {
        if let Some(md) = find_skill_md_file(dest_dir) {
            if let Ok(raw) = fs::read_to_string(&md) {
                let updated = set_frontmatter_name(&raw, &skill.name);
                let _ = fs::write(&md, updated);
            }
        }
    }
    Ok(())
}

#[cfg(unix)]
fn create_dir_symlink(target: &Path, link_path: &Path) -> io::Result<()> {
    let rel = relative_path(link_path.parent().unwrap_or(link_path), target);
    std::os::unix::fs::symlink(rel, link_path)
}

#[cfg(not(unix))]
fn create_dir_symlink(target: &Path, link_path: &Path) -> io::Result<()> {
    fs::create_dir_all(link_path)?;
    copy_directory(target, link_path, target)
}

fn relative_path(from_dir: &Path, to_path: &Path) -> PathBuf {
    use std::path::Component;
    let from = normalize_lexical(from_dir);
    let to = normalize_lexical(to_path);
    let from_comps: Vec<Component<'_>> = from.components().collect();
    let to_comps: Vec<Component<'_>> = to.components().collect();
    let mut common = 0usize;
    while common < from_comps.len()
        && common < to_comps.len()
        && from_comps[common] == to_comps[common]
    {
        common += 1;
    }
    let mut out = PathBuf::new();
    for _ in common..from_comps.len() {
        out.push("..");
    }
    for comp in &to_comps[common..] {
        out.push(comp.as_os_str());
    }
    out
}

pub fn install_skill_for_agent(
    skill: &Skill,
    agent_id: &str,
    is_global: bool,
    cwd: &Path,
    mode: InstallMode,
    has_universal_target: bool,
) -> Result<InstallResult, SkillsError> {
    let spec = get_agent(agent_id)
        .ok_or_else(|| SkillsError::invalid_agents(&[agent_id.to_string()], &[]))?;
    let safe_name = sanitize_name(&skill.name);
    let Some(agent_base) = get_agent_base_dir(agent_id, is_global, cwd) else {
        return Ok(InstallResult {
            success: false,
            path: PathBuf::new(),
            canonical_path: PathBuf::new(),
            mode,
            symlink_failed: false,
            skipped: true,
            error: Some(format!("Agent {agent_id} does not support global installs")),
        });
    };
    let agent_target = agent_base.join(&safe_name);
    if !is_path_safe(&agent_base, &agent_target) {
        return Err(SkillsError::unsafe_path(&format!(
            "Target path escapes agent directory: {}",
            agent_target.display()
        )));
    }

    let is_universal = spec.is_universal();
    let canonical_base = get_canonical_skills_dir(is_global, cwd);
    let canonical_target = canonical_base.join(&safe_name);
    if !is_path_safe(&canonical_base, &canonical_target) {
        return Err(SkillsError::unsafe_path(&format!(
            "Canonical path escapes skills directory: {}",
            canonical_target.display()
        )));
    }

    // Match TS behavior: if installing solely to a non-universal agent (e.g., `-a claude-code`)
    // without a canonical/universal target, copy directly into the agent dir (no `.agents/skills`).
    if !is_universal && !has_universal_target && !canonical_target.exists() {
        install_skill_files_to_dir(skill, &agent_target)?;
        return Ok(InstallResult {
            success: true,
            path: agent_target.clone(),
            canonical_path: agent_target,
            mode: InstallMode::Copy,
            symlink_failed: false,
            skipped: false,
            error: None,
        });
    }

    if is_universal && !(is_global && !spec.global_reads_canonical) {
        install_skill_files_to_dir(skill, &canonical_target)?;
        return Ok(InstallResult {
            success: true,
            path: canonical_target.clone(),
            canonical_path: canonical_target,
            mode,
            symlink_failed: false,
            skipped: false,
            error: None,
        });
    }

    if mode == InstallMode::Copy {
        install_skill_files_to_dir(skill, &agent_target)?;
        return Ok(InstallResult {
            success: true,
            path: agent_target.clone(),
            canonical_path: if has_universal_target || canonical_target.exists() {
                canonical_target
            } else {
                agent_target
            },
            mode: InstallMode::Copy,
            symlink_failed: false,
            skipped: false,
            error: None,
        });
    }

    // Symlink mode: ensure canonical copy exists, then link agent dir to it.
    if !canonical_target.exists() {
        install_skill_files_to_dir(skill, &canonical_target)?;
    }
    if let Some(parent) = agent_target.parent() {
        fs::create_dir_all(parent).map_err(|e| SkillsError::io("create agent dir", e))?;
    }
    remove_dir_or_symlink(&agent_target).map_err(|e| SkillsError::io("clean agent target", e))?;
    let mut symlink_failed = false;
    if create_dir_symlink(&canonical_target, &agent_target).is_err() {
        symlink_failed = true;
        install_skill_files_to_dir(skill, &agent_target)?;
    }
    Ok(InstallResult {
        success: true,
        path: agent_target,
        canonical_path: canonical_target,
        mode: if symlink_failed {
            InstallMode::Copy
        } else {
            InstallMode::Symlink
        },
        symlink_failed,
        skipped: false,
        error: None,
    })
}

pub fn list_installed_skills(
    is_global: bool,
    cwd: &Path,
    agent_filter: Option<&[&str]>,
) -> Vec<InstalledSkill> {
    let scope = if is_global { "global" } else { "project" };
    let canonical_dir = get_canonical_skills_dir(is_global, cwd);
    let mut map: BTreeMap<String, InstalledSkill> = BTreeMap::new();

    // Canonical directory scan
    if let Ok(entries) = fs::read_dir(&canonical_dir) {
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            if let Some(md) = find_skill_md_file(&p) {
                if let Some(skill) = parse_skill_md(&md, true) {
                    let canon = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
                    let key = sanitize_name(&skill.name);
                    map.entry(key).or_insert(InstalledSkill {
                        name: skill.name,
                        description: skill.description,
                        path: p,
                        canonical_path: canon,
                        scope,
                        agents: Vec::new(),
                    });
                }
            }
        }
    }

    // Scan each agent's own non-canonical directory to detect linked/copied agents.
    for spec in AGENT_SPECS {
        if spec.is_universal() && !(is_global && !spec.global_reads_canonical) {
            continue;
        }
        let Some(base_dir) = get_agent_base_dir(spec.name, is_global, cwd) else {
            continue;
        };
        if base_dir == canonical_dir {
            continue;
        }
        let Ok(entries) = fs::read_dir(&base_dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let p = entry.path();
            if !p.is_dir() {
                continue;
            }
            let Some(md) = find_skill_md_file(&p) else {
                continue;
            };
            let Some(skill) = parse_skill_md(&md, true) else {
                continue;
            };
            let key = sanitize_name(&skill.name);
            let canon = fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
            let record = map.entry(key).or_insert(InstalledSkill {
                name: skill.name,
                description: skill.description,
                path: p,
                canonical_path: canon,
                scope,
                agents: Vec::new(),
            });
            if !record.agents.contains(&spec.name) {
                record.agents.push(spec.name);
            }
        }
    }

    let mut skills: Vec<InstalledSkill> = map.into_values().collect();
    if let Some(filter) = agent_filter {
        skills.retain(|skill| {
            let in_agent_dir = skill.agents.iter().any(|a| filter.contains(a));
            let in_canonical_for_universal = skill.canonical_path.starts_with(
                fs::canonicalize(&canonical_dir).unwrap_or_else(|_| canonical_dir.clone()),
            ) && filter.iter().any(|aid| {
                get_agent(aid)
                    .map(|s| s.is_universal() && !(is_global && !s.global_reads_canonical))
                    .unwrap_or(false)
            });
            in_agent_dir || in_canonical_for_universal
        });
    }
    skills.sort_by(|a, b| a.name.cmp(&b.name));
    skills
}
