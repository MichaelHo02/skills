// Source: src/sources/archive.ts
use crate::diagnostics::SkillsError;
use flate2::read::GzDecoder;
use std::fs::{self, File};
use std::io;
use std::path::{Component, Path};
use tar::Archive;
use zip::ZipArchive;

fn is_safe_entry_path(path: &Path) -> bool {
    !path.is_absolute()
        && path
            .components()
            .all(|c| !matches!(c, Component::ParentDir | Component::Prefix(_)))
}

pub fn extract_tar_gz(archive_path: &Path, dest: &Path) -> Result<(), SkillsError> {
    let file = File::open(archive_path).map_err(|e| SkillsError::io("open tar.gz", e))?;
    let dec = GzDecoder::new(file);
    let mut archive = Archive::new(dec);
    fs::create_dir_all(dest).map_err(|e| SkillsError::io("create extract dir", e))?;
    let entries = archive
        .entries()
        .map_err(|e| SkillsError::io("read tar entries", e))?;
    for entry_res in entries {
        let mut entry = entry_res.map_err(|e| SkillsError::io("read tar entry", e))?;
        let rel = entry
            .path()
            .map_err(|e| SkillsError::io("tar entry path", e))?
            .into_owned();
        if !is_safe_entry_path(&rel) {
            return Err(SkillsError::unsafe_path(&format!(
                "Refusing unsafe archive path: {}",
                rel.display()
            )));
        }
        let target = dest.join(&rel);
        entry
            .unpack(&target)
            .map_err(|e| SkillsError::io("unpack tar entry", e))?;
    }
    Ok(())
}

pub fn extract_zip(archive_path: &Path, dest: &Path) -> Result<(), SkillsError> {
    let file = File::open(archive_path).map_err(|e| SkillsError::io("open zip", e))?;
    let mut archive = ZipArchive::new(file).map_err(|e| SkillsError::io("parse zip archive", e))?;
    fs::create_dir_all(dest).map_err(|e| SkillsError::io("create extract dir", e))?;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| SkillsError::io("read zip entry", e))?;
        let Some(rel) = entry.enclosed_name() else {
            return Err(SkillsError::unsafe_path("Refusing unsafe zip entry path"));
        };
        let target = dest.join(rel);
        if entry.is_dir() {
            fs::create_dir_all(&target).map_err(|e| SkillsError::io("create zip dir", e))?;
        } else {
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(|e| SkillsError::io("create zip parent", e))?;
            }
            let mut out =
                File::create(&target).map_err(|e| SkillsError::io("create zip file", e))?;
            io::copy(&mut entry, &mut out).map_err(|e| SkillsError::io("extract zip file", e))?;
        }
    }
    Ok(())
}
