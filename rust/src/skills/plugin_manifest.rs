// Source: src/skills/plugin-manifest.ts
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::path::Path;

pub fn get_plugin_groupings(base_path: &Path) -> HashMap<String, Vec<String>> {
    let mut map: HashMap<String, Vec<String>> = HashMap::new();
    let manifest_path = base_path.join(".claude-plugin").join("marketplace.json");
    let Ok(raw) = fs::read_to_string(manifest_path) else {
        return map;
    };
    let Ok(json) = serde_json::from_str::<Value>(&raw) else {
        return map;
    };
    let Some(plugins) = json.get("plugins").and_then(Value::as_array) else {
        return map;
    };
    for plugin in plugins {
        let Some(name) = plugin.get("name").and_then(Value::as_str) else {
            continue;
        };
        if let Some(skills) = plugin.get("skills").and_then(Value::as_array) {
            for s in skills {
                if let Some(sp) = s.as_str() {
                    map.entry(sp.to_string())
                        .or_default()
                        .push(name.to_string());
                }
            }
        }
    }
    map
}
