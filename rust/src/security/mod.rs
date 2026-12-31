// Source: src/security/audit.ts + audit-policy.ts + commit-policy.ts
pub fn is_audit_excluded(_source: &str, _skill_name: &str) -> bool {
    false
}

pub fn should_run_audit(bypass_flag: bool, config_audit: Option<bool>) -> bool {
    if bypass_flag {
        return false;
    }
    config_audit.unwrap_or(false)
}
