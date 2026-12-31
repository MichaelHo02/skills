// Source: src/skills/hash.ts
use crate::sources::clone_marker::find_clone_root;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Component, Path, PathBuf};

const EXCLUDE_FILES: &[&str] = &["metadata.json"];
const EXCLUDE_DIRS: &[&str] = &[".git", "__pycache__", "__pypackages__"];

pub fn is_excluded(name: &str, is_directory: bool) -> bool {
    EXCLUDE_FILES.contains(&name) || (is_directory && EXCLUDE_DIRS.contains(&name))
}

pub fn is_excluded_path(relative_path: &str) -> bool {
    let parts: Vec<&str> = relative_path
        .split(['/', '\\'])
        .filter(|p| !p.is_empty())
        .collect();
    parts
        .iter()
        .enumerate()
        .any(|(i, part)| is_excluded(part, i + 1 < parts.len()))
}

#[derive(Debug, Clone)]
pub struct HashedFile {
    pub path: String,
    pub content: Vec<u8>,
}

/// Replace CRLF with LF for text files (files without NUL bytes).
fn normalize_line_endings(content: &[u8]) -> Vec<u8> {
    if content.contains(&0) {
        return content.to_vec();
    }
    let has_crlf = content.windows(2).any(|w| w == b"\r\n");
    if !has_crlf {
        return content.to_vec();
    }
    let mut out = Vec::with_capacity(content.len());
    let mut i = 0;
    while i < content.len() {
        if i + 1 < content.len() && content[i] == b'\r' && content[i + 1] == b'\n' {
            out.push(b'\n');
            i += 2;
        } else {
            out.push(content[i]);
            i += 1;
        }
    }
    out
}

/// SHA-256 over UTF-8 path-sorted files framed as `path NUL len NUL content` (CRLF -> LF in text).
pub fn hash_skill_files(files: &[HashedFile]) -> String {
    let mut entries: Vec<(Vec<u8>, Vec<u8>)> = files
        .iter()
        .map(|f| {
            let path = f.path.replace('\\', "/").into_bytes();
            let content = normalize_line_endings(&f.content);
            (path, content)
        })
        .collect();
    entries.sort_by(|a, b| a.0.cmp(&b.0));

    let mut hasher = Sha256::new();
    for (path, content) in entries {
        hasher.update(&path);
        hasher.update(b"\0");
        hasher.update(content.len().to_string().as_bytes());
        hasher.update(b"\0");
        hasher.update(&content);
    }
    hex::encode(hasher.finalize())
}

pub fn compute_skill_folder_hash(skill_dir: &Path) -> io::Result<String> {
    Ok(hash_skill_files(&collect_skill_folder_files(skill_dir)?))
}

pub fn compute_skill_file_hash(skill_dir: &Path, skill_file_name: &str) -> io::Result<String> {
    let content = fs::read(skill_dir.join(skill_file_name))?;
    Ok(hash_skill_files(&[HashedFile {
        path: skill_file_name.to_string(),
        content,
    }]))
}

pub fn collect_skill_folder_files(skill_dir: &Path) -> io::Result<Vec<HashedFile>> {
    let clone_root = find_clone_root(skill_dir);
    let real_skill_dir = fs::canonicalize(skill_dir)?;
    let root = clone_root.unwrap_or_else(|| real_skill_dir.clone());
    let mut results = Vec::new();
    let ancestors = HashSet::new();
    collect_files(
        skill_dir,
        &real_skill_dir,
        "",
        &root,
        &ancestors,
        &mut results,
    )?;
    Ok(results)
}

fn collect_files(
    dir: &Path,
    real_dir: &Path,
    prefix: &str,
    root: &Path,
    ancestors: &HashSet<PathBuf>,
    results: &mut Vec<HashedFile>,
) -> io::Result<()> {
    if ancestors.contains(real_dir) {
        return Ok(());
    }
    let mut branch = ancestors.clone();
    branch.insert(real_dir.to_path_buf());

    for entry_res in fs::read_dir(dir)? {
        let entry = entry_res?;
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        let file_type = entry.file_type()?;
        let mut is_dir = file_type.is_dir();

        if is_excluded(&name, is_dir) {
            continue;
        }
        let full_path = entry.path();
        let rel_path = format!("{prefix}{name}");
        let mut child_real: Option<PathBuf> = None;

        if file_type.is_symlink() {
            let Ok(target) = fs::canonicalize(&full_path) else {
                continue;
            };
            if !is_allowed_link_target(root, &target) {
                continue;
            }
            let Ok(meta) = fs::metadata(&target) else {
                continue;
            };
            is_dir = meta.is_dir();
            if is_dir && is_excluded(&name, true) {
                continue;
            }
            child_real = Some(target);
        } else if !is_dir && !file_type.is_file() {
            continue;
        }

        if is_dir {
            let next_real = child_real.unwrap_or_else(|| real_dir.join(entry.file_name()));
            collect_files(
                &full_path,
                &next_real,
                &format!("{rel_path}/"),
                root,
                &branch,
                results,
            )?;
        } else {
            let content = fs::read(&full_path)?;
            results.push(HashedFile {
                path: rel_path,
                content,
            });
        }
    }
    Ok(())
}

pub fn link_root(skill_dir: &Path) -> io::Result<PathBuf> {
    if let Some(root) = find_clone_root(skill_dir) {
        Ok(root)
    } else {
        fs::canonicalize(skill_dir)
    }
}

pub fn is_allowed_link_target(root: &Path, target: &Path) -> bool {
    if target != root && !target.starts_with(root) {
        return false;
    }
    let Ok(rel) = target.strip_prefix(root) else {
        return false;
    };
    !rel.components().any(|c| match c {
        Component::Normal(s) => s.to_string_lossy().eq_ignore_ascii_case(".git"),
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_crlf_and_excludes_metadata() {
        let h1 = hash_skill_files(&[HashedFile {
            path: "SKILL.md".to_string(),
            content: b"a\r\nb\r\n".to_vec(),
        }]);
        let h2 = hash_skill_files(&[HashedFile {
            path: "SKILL.md".to_string(),
            content: b"a\nb\n".to_vec(),
        }]);
        assert_eq!(h1, h2);
        assert_eq!(h1.len(), 64);
        assert!(is_excluded("metadata.json", false));
        assert!(is_excluded(".git", true));
        assert!(!is_excluded(".git", false));
    }

    #[test]
    fn binary_files_keep_crlf() {
        let h1 = hash_skill_files(&[HashedFile {
            path: "bin.dat".to_string(),
            content: b"\x00\r\n".to_vec(),
        }]);
        let h2 = hash_skill_files(&[HashedFile {
            path: "bin.dat".to_string(),
            content: b"\x00\n".to_vec(),
        }]);
        assert_ne!(h1, h2);
    }
}
