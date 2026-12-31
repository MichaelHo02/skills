// Source: src/utils/gitignore.ts (focused parity implementation)
use std::fs;
use std::io;
use std::path::Path;

pub fn add_paths_to_gitignore(cwd: &Path, entries: &[String]) -> io::Result<bool> {
    if entries.is_empty() {
        return Ok(false);
    }
    let path = cwd.join(".gitignore");
    let existing = fs::read_to_string(&path).unwrap_or_default();
    let existing_lines: Vec<&str> = existing.lines().map(str::trim).collect();
    let mut to_add: Vec<String> = Vec::new();
    for entry in entries {
        let normalized = entry.replace('\\', "/");
        if !existing_lines.contains(&normalized.as_str())
            && !existing_lines.contains(&format!("/{normalized}").as_str())
            && !to_add.contains(&normalized)
        {
            to_add.push(normalized);
        }
    }
    if to_add.is_empty() {
        return Ok(false);
    }
    let mut next = existing;
    if !next.is_empty() && !next.ends_with('\n') {
        next.push('\n');
    }
    for line in to_add {
        next.push_str(&line);
        next.push('\n');
    }
    fs::write(path, next)?;
    Ok(true)
}

/// Minimal `.gitignore` line matcher (used by discovery if needed).
pub fn is_simple_ignored(rel_path: &str, patterns: &[String]) -> bool {
    let norm = rel_path.replace('\\', "/");
    let parts: Vec<&str> = norm.split('/').collect();
    let mut ignored = false;
    for raw in patterns {
        let p = raw.trim();
        if p.is_empty() || p.starts_with('#') {
            continue;
        }
        let (negated, pat) = match p.strip_prefix('!') {
            Some(rest) => (true, rest),
            None => (false, p),
        };
        let pat_clean = pat.trim_start_matches('/').trim_end_matches('/');
        let matches = if pat_clean.contains('*') {
            globset::Glob::new(pat_clean)
                .ok()
                .map(|g| g.compile_matcher().is_match(&norm))
                .unwrap_or(false)
        } else {
            norm == pat_clean
                || norm.starts_with(&format!("{pat_clean}/"))
                || parts.contains(&pat_clean)
        };
        if matches {
            ignored = !negated;
        }
    }
    ignored
}
