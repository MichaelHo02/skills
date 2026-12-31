// Source: src/sources/clone-marker.ts
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

fn clone_roots() -> &'static Mutex<HashSet<PathBuf>> {
    static ROOTS: OnceLock<Mutex<HashSet<PathBuf>>> = OnceLock::new();
    ROOTS.get_or_init(|| Mutex::new(HashSet::new()))
}

pub fn mark_clone(dir: &Path) {
    if let Ok(real) = fs::canonicalize(dir) {
        if let Ok(mut guard) = clone_roots().lock() {
            guard.insert(real);
        }
    }
}

pub fn unmark_clone(dir: &Path) {
    let key = fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    if let Ok(mut guard) = clone_roots().lock() {
        guard.remove(&key);
    }
}

pub fn find_clone_root(path: &Path) -> Option<PathBuf> {
    let guard = clone_roots().lock().ok()?;
    if guard.is_empty() {
        return None;
    }
    let mut dir = fs::canonicalize(path).ok()?;
    loop {
        if guard.contains(&dir) {
            return Some(dir);
        }
        if fs::symlink_metadata(dir.join(".git"))
            .map(|m| m.is_dir())
            .unwrap_or(false)
        {
            return None;
        }
        match dir.parent() {
            Some(parent) if parent != dir => dir = parent.to_path_buf(),
            _ => return None,
        }
    }
}
