// Source: src/skills/package-field.ts
use serde_json::Value;
use std::fs;
use std::path::Path;

#[derive(Debug, Clone)]
pub struct PackageSkillsDecl {
    pub local_paths: Vec<String>,
    pub remote_sources: Vec<String>,
}

pub fn read_package_skills_field(pkg_dir: &Path) -> Option<PackageSkillsDecl> {
    let raw = fs::read_to_string(pkg_dir.join("package.json")).ok()?;
    let json = serde_json::from_str::<Value>(&raw).ok()?;
    let field = json.get("skills")?;
    let mut local_paths = Vec::new();
    let mut remote_sources = Vec::new();
    if let Some(arr) = field.as_array() {
        for item in arr {
            if let Some(s) = item.as_str() {
                if s.starts_with('.') || s.starts_with('/') {
                    local_paths.push(s.to_string());
                } else {
                    remote_sources.push(s.to_string());
                }
            }
        }
    }
    Some(PackageSkillsDecl {
        local_paths,
        remote_sources,
    })
}
