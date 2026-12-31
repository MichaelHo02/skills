// Source: src/lock/file.ts
use crate::diagnostics::SkillsError;
use serde::{de::DeserializeOwned, Serialize};
use serde_json::Value;
use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::path::Path;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const LOCK_ACQUIRE_TIMEOUT_MS: u64 = 10_000;
const STALE_LOCK_MS: u64 = 5_000;

pub fn sort_json_keys(value: Value) -> Value {
    match value {
        Value::Object(map) => {
            let mut entries: Vec<(String, Value)> = map.into_iter().collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            let mut sorted = serde_json::Map::new();
            for (k, v) in entries {
                sorted.insert(k, sort_json_keys(v));
            }
            Value::Object(sorted)
        }
        Value::Array(arr) => Value::Array(arr.into_iter().map(sort_json_keys).collect()),
        other => other,
    }
}

pub fn stringify_lock<T: Serialize>(lock: &T) -> Result<String, SkillsError> {
    let val = serde_json::to_value(lock).map_err(|e| SkillsError::io("serialize lockfile", e))?;
    let sorted = sort_json_keys(val);
    serde_json::to_string_pretty(&sorted).map_err(|e| SkillsError::io("format lockfile JSON", e))
}

pub fn read_lock_file<T, E, F>(path: &Path, empty: E, invalid: F) -> Result<T, SkillsError>
where
    T: DeserializeOwned,
    E: FnOnce() -> T,
    F: Fn(&str, &str) -> SkillsError,
{
    let content = match fs::read_to_string(path) {
        Ok(c) => c,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(empty()),
        Err(e) => return Err(SkillsError::io(&format!("read {}", path.display()), e)),
    };
    let parsed: Value = serde_json::from_str(&content)
        .map_err(|e| invalid(&path.to_string_lossy(), &e.to_string()))?;
    let Some(obj) = parsed.as_object() else {
        return Err(invalid(
            &path.to_string_lossy(),
            "expected an object with \"version\" and \"skills\"",
        ));
    };
    if !obj.get("version").is_some_and(Value::is_number)
        || !obj.get("skills").is_some_and(Value::is_object)
    {
        return Err(invalid(
            &path.to_string_lossy(),
            "expected an object with \"version\" and \"skills\"",
        ));
    }
    if let Some(skills) = obj.get("skills").and_then(Value::as_object) {
        for (name, val) in skills {
            if !val.is_object() {
                return Err(invalid(
                    &path.to_string_lossy(),
                    &format!("skill entry \"{name}\" is not an object"),
                ));
            }
        }
    }
    serde_json::from_value(parsed).map_err(|e| invalid(&path.to_string_lossy(), &e.to_string()))
}

pub fn write_lock_file<T: Serialize>(path: &Path, lock: &T) -> Result<(), SkillsError> {
    let content = format!("{}\n", stringify_lock(lock)?);
    write_file_atomic(path, &content)
}

pub fn write_file_atomic(path: &Path, content: &str) -> Result<(), SkillsError> {
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| SkillsError::io(&format!("create dir {}", parent.display()), e))?;
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let temp_path = target.with_file_name(format!(
        "{}.{}.{nanos}.tmp",
        target
            .file_name()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default(),
        std::process::id()
    ));
    let write_res = (|| -> io::Result<()> {
        let mut file = fs::File::create(&temp_path)?;
        file.write_all(content.as_bytes())?;
        file.flush()?;
        drop(file);
        fs::rename(&temp_path, &target)?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = fs::remove_file(&temp_path);
        return Err(SkillsError::io(&format!("write {}", target.display()), e));
    }
    Ok(())
}

pub fn with_file_lock<T, B, F>(path: &Path, busy: B, f: F) -> Result<T, SkillsError>
where
    B: Fn(&str) -> SkillsError,
    F: FnOnce() -> Result<T, SkillsError>,
{
    let mutex_path = path.with_file_name(format!(
        "{}.lock",
        path.file_name()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default()
    ));
    if let Some(parent) = mutex_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| SkillsError::io(&format!("create lock dir {}", parent.display()), e))?;
    }
    let start = SystemTime::now();
    let token = format!(
        "{}:{}",
        std::process::id(),
        start
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    );
    loop {
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&mutex_path)
        {
            Ok(mut file) => {
                let _ = file.write_all(token.as_bytes());
                break;
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let elapsed_ms = start
                    .elapsed()
                    .map(|d| d.as_millis() as u64)
                    .unwrap_or(LOCK_ACQUIRE_TIMEOUT_MS);
                if elapsed_ms >= LOCK_ACQUIRE_TIMEOUT_MS {
                    return Err(busy(&mutex_path.to_string_lossy()));
                }
                if let Ok(meta) = fs::symlink_metadata(&mutex_path) {
                    if let Ok(modified) = meta.modified() {
                        if modified
                            .elapsed()
                            .map(|d| d.as_millis() as u64 > STALE_LOCK_MS)
                            .unwrap_or(false)
                        {
                            let _ = fs::remove_file(&mutex_path);
                            continue;
                        }
                    }
                }
                thread::sleep(Duration::from_millis(15));
            }
            Err(e) => {
                return Err(SkillsError::io(
                    &format!("acquire lock {}", mutex_path.display()),
                    e,
                ));
            }
        }
    }

    let result = f();
    if let Ok(current) = fs::read_to_string(&mutex_path) {
        if current == token {
            let _ = fs::remove_file(&mutex_path);
        }
    }
    result
}
