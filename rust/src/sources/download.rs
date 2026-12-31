// Source: src/sources/download.ts
use crate::diagnostics::SkillsError;
use crate::sources::archive::{extract_tar_gz, extract_zip};
use crate::sources::git::make_temp_dir;
use std::fs::{self, File};
use std::io;
use std::path::PathBuf;
use std::time::Duration;

pub fn download_source(url: &str) -> Result<PathBuf, SkillsError> {
    let temp = make_temp_dir("skills-dl")?;
    let resp = ureq::get(url)
        .timeout(Duration::from_secs(30))
        .call()
        .map_err(|e| SkillsError::io(&format!("download {url}"), e))?;

    let lower = url.to_ascii_lowercase();
    let content_type = resp.content_type().to_ascii_lowercase();
    let is_zip = lower.ends_with(".zip") || content_type.contains("zip");
    let is_tar = lower.ends_with(".tar.gz")
        || lower.ends_with(".tgz")
        || content_type.contains("gzip")
        || content_type.contains("x-tar");

    if is_zip || is_tar {
        let archive_name = if is_zip {
            "archive.zip"
        } else {
            "archive.tar.gz"
        };
        let archive_path = temp.join(archive_name);
        let mut out =
            File::create(&archive_path).map_err(|e| SkillsError::io("create archive file", e))?;
        io::copy(&mut resp.into_reader(), &mut out)
            .map_err(|e| SkillsError::io("write archive", e))?;
        drop(out);
        let extracted = temp.join("extracted");
        if is_zip {
            extract_zip(&archive_path, &extracted)?;
        } else {
            extract_tar_gz(&archive_path, &extracted)?;
        }
        return Ok(extracted);
    }

    // Raw SKILL.md download
    let text = resp
        .into_string()
        .map_err(|e| SkillsError::io("read downloaded content", e))?;
    let skill_dir = temp.join("skill");
    fs::create_dir_all(&skill_dir).map_err(|e| SkillsError::io("create skill dir", e))?;
    fs::write(skill_dir.join("SKILL.md"), text)
        .map_err(|e| SkillsError::io("write SKILL.md", e))?;
    Ok(temp)
}
