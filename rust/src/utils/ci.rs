// Source: src/utils/ci.ts
pub fn is_ci() -> bool {
    let vars = [
        "CI",
        "GITHUB_ACTIONS",
        "GITLAB_CI",
        "CIRCLECI",
        "TRAVIS",
        "BUILDKITE",
        "JENKINS_URL",
        "TEAMCITY_VERSION",
    ];
    vars.iter().any(|k| {
        std::env::var(k)
            .ok()
            .map(|v| {
                let t = v.trim().to_ascii_lowercase();
                !t.is_empty() && t != "0" && t != "false"
            })
            .unwrap_or(false)
    })
}
