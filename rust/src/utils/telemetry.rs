// Source: src/utils/telemetry.ts
use std::sync::OnceLock;

static VERSION: OnceLock<String> = OnceLock::new();

pub fn set_version(version: &str) {
    let _ = VERSION.set(version.to_string());
}

pub fn get_version() -> &'static str {
    VERSION
        .get()
        .map(String::as_str)
        .unwrap_or(env!("CARGO_PKG_VERSION"))
}

fn is_opt_out_env(val: Option<String>) -> bool {
    val.map(|v| {
        let t = v.trim();
        !t.is_empty() && t != "0" && !t.eq_ignore_ascii_case("false")
    })
    .unwrap_or(false)
}

pub fn is_telemetry_disabled() -> bool {
    is_opt_out_env(std::env::var("DISABLE_TELEMETRY").ok())
        || is_opt_out_env(std::env::var("DO_NOT_TRACK").ok())
}

pub fn track_noop(_event: &str) {
    // Telemetry is intentionally disabled in the Rust port unless explicitly configured.
}
