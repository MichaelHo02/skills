# Migration Map: `vercel-labs/skills` (TypeScript → Rust)

Topological, leaf-first translation plan for all 81 non-test source files in `src/`.

## Status Legend
- `done` — Translated to Rust, passes `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and `cargo test`.
- `folded` — Consolidated cleanly into the mapped Rust module.
- `skipped` — Not needed in the native Rust CLI binary (e.g., JS vitest helpers).
- `partial` — Core CLI path ported; non-CLI/optional sub-feature deferred (see Notes).

## Module Table

| # | Batch | Source (`src/`) | Target (`rust/src/`) | Status | Notes |
| ---: | --- | --- | --- | --- | --- |
| 1 | Pilot | `types.ts` | `types.rs` | done | Core structs & enums |
| 2 | Pilot | `skills/sanitize.ts` | `skills/sanitize.rs` | done | Terminal escape stripping, NFC `sanitize_name`, grapheme truncation |
| 3 | Pilot | `skills/frontmatter-fast.ts` | `skills/frontmatter_fast.rs` | done | Fast-path linear YAML frontmatter scanner |
| 4 | Pilot | `skills/frontmatter.ts` | `skills/frontmatter.rs` | done | Frontmatter parse + `set_frontmatter_name` |
| 5 | Pilot | `skills/hash.ts` | `skills/hash.rs` | done | Portable v2 SHA-256 framed hashing |
| 6 | Pilot | `sources/parser.ts` | `sources/parser.rs` | done | GitHub/GitLab/Git/local/well-known/download parser |
| 7 | B1 | `utils/constants.ts` | `utils/constants.rs` | done | `.agents`, `skills`, depth constants |
| 8 | B1 | `utils/ci.ts` | `utils/ci.rs` | done | CI env detection |
| 9 | B1 | `utils/concurrency.ts` | `utils/concurrency.rs` | done | Bounded `std::thread::scope` helper |
| 10 | B1 | `utils/gitignore.ts` | `utils/gitignore.rs` | done | `.gitignore` entry management |
| 11 | B1 | `utils/telemetry.ts` | `utils/telemetry.rs` | done | Opt-out aware no-op telemetry |
| 12 | B1 | `utils/test-utils.ts` | *(not needed in Rust binary)* | skipped | JS vitest spawn helper |
| 13 | B1 | `ui/color.ts` | `ui/color.rs` | done | ANSI color palette respecting `NO_COLOR`/TTY |
| 14 | B1 | `ui/format.ts` | `ui/format.rs` | done | Path/list/title formatting |
| 15 | B1 | `ui/prompts.ts` | `ui/prompts.rs` | done | Clean stdin/TTY fallback prompts |
| 16 | B1 | `ui/search-multiselect.ts` | `ui/prompts.rs` | folded | Folded into interactive fallback (documented in `RULEBOOK.md`) |
| 17 | B1 | `diagnostics.ts` | `diagnostics.rs` | done | Structured `[SKILLS_*]` error codes & formatting |
| 18 | B2 | `sources/clone-marker.ts` | `sources/clone_marker.rs` | done | In-memory clone provenance tracking |
| 19 | B2 | `sources/github-host.ts` | `sources/github_host.rs` | done | `GH_HOST` resolution |
| 20 | B2 | `sources/git-env.ts` | `sources/git_env.rs` | done | Caller git env sanitization |
| 21 | B2 | `agents/definitions.ts` | `agents/definitions.rs` | done | Generated directly from TS: all 78 agents + 38 project & 43 global legacy dirs |
| 22 | B2 | `agents/detect.ts` | `agents/detect.rs` | done | Host agent env detection |
| 23 | B2 | `skills/discovery.ts` | `skills/discovery.rs` | done | Recursive `SKILL.md` discovery & glob filtering |
| 24 | B2 | `skills/plugin-manifest.ts` | `skills/plugin_manifest.rs` | done | Plugin manifest skill grouping |
| 25 | B2 | `skills/package-field.ts` | `skills/package_field.rs` | done | `package.json` `skills` field parsing |
| 26 | B2 | `skills/list-state.ts` | `skills/list_state.rs` | done | Installed vs lockfile state comparison |
| 27 | B2 | `agents/installer.ts` | `agents/installer.rs` | done | Canonical copy/symlink installer, safe path checks, listing |
| 28 | B3 | `lock/file.ts` | `lock/file.rs` | done | Atomic temp write, recursive sorted JSON, advisory lockfile |
| 29 | B3 | `lock/local.ts` | `lock/local.rs` | done | Project `skills-lock.json` v2 (+ v1 version bump) |
| 30 | B3 | `lock/global.ts` | `lock/global.rs` | done | Global `.skill-lock.json` v3 |
| 31 | B3 | `config/paths.ts` | `config/paths.rs` | done | Local/global YAML config discovery |
| 32 | B3 | `config/schema.ts` | `config/mod.rs` | folded | Config structs, validation, defaults |
| 33 | B3 | `config/loader.ts` | `config/mod.rs` | folded | Layered YAML config loader |
| 34 | B3 | `config/editor.ts` | `config/mod.rs` | folded | YAML set/unset/init |
| 35 | B3 | `config/cli.ts` | `config/mod.rs` | folded | CLI config loading |
| 36 | B3 | `config/index.ts` | `config/mod.rs` | folded | Config module re-exports |
| 37 | B3 | `security/audit-policy.ts` | `security/mod.rs` | partial | Policy stub; remote skills.sh audit API deferred |
| 38 | B3 | `security/audit.ts` | `security/mod.rs` | partial | Policy stub; remote skills.sh audit API deferred |
| 39 | B3 | `security/commit-policy.ts` | `security/mod.rs` | partial | Policy stub; GitHub commit-age verification deferred |
| 40 | B4 | `sources/git.ts` | `sources/git.rs` | done | `git` clone/checkout/rev-parse with sanitized env |
| 41 | B4 | `sources/archive.ts` | `sources/archive.rs` | done | Safe tar.gz & zip extraction (zip-slip guarded) |
| 42 | B4 | `sources/download.ts` | `sources/download.rs` | done | HTTP(S) archive/SKILL.md download via `ureq` |
| 43 | B4 | `sources/blob.ts` | *(not yet ported)* | partial | GitHub API blob fast-path deferred (falls back to `git clone`) |
| 44 | B4 | `sources/wellknown.ts` | `sources/wellknown.rs` | done | `/.well-known/skills/index.json` discovery & fetch |
| 45 | B4 | `sources/search.ts` | `sources/search.rs` | done | `SKILLS_API_URL` `/api/search` client |
| 46 | B4 | `sources/skills-sh.ts` | *(not yet ported)* | partial | skills.sh-specific search directory hints deferred |
| 47 | B5 | `commands/args.ts` | `commands/args.rs` | done | Strict CLI flag parser |
| 48 | B5 | `commands/init.ts` | `commands/init.rs` | done | `skills init [name]` |
| 49 | B5 | `commands/list.ts` | `commands/list.rs` | done | `skills list` / `ls` |
| 50 | B5 | `commands/remove.ts` | `commands/remove.rs` | done | `skills remove` / `rm` / `r` |
| 51 | B5 | `commands/config.ts` | `commands/config.rs` | done | `skills config` subcommands |
| 52 | B5 | `commands/migrate.ts` | `commands/migrate.rs` | done | `skills migrate` legacy dirs → `.agents/skills` |
| 53 | B5 | `commands/install.ts` | `commands/install.rs` | done | `skills install` restore from `skills-lock.json` |
| 54 | B5 | `commands/sync.ts` | `commands/sync.rs` | done | `skills sync` from `node_modules` |
| 55 | B5 | `commands/find.ts` | `commands/find.rs` | done | `skills find` / `search` |
| 56 | B5 | `commands/use.ts` | `commands/use_cmd.rs` | done | `skills use` without installing |
| 57 | B5 | `commands/notion-test.ts` | *(not needed)* | skipped | Internal Notion debug command |
| 58 | B5 | `commands/add/*` (6 files) | `commands/add.rs` | done | Full `skills add` pipeline, targets, rename, lock, JSON |
| 59 | B5 | `commands/update/*` (6 files) | `commands/update.rs` | done | `skills update` / `check` for local locked sources |
| 60 | B5 | `api/*` (10 files) | *(JS library API)* | skipped | Node/TS programmatic package exports; Rust binary targets CLI |
| 61 | B5 | `cli.ts` + `index.ts` | `cli.rs` + `lib.rs` + `main.rs` | done | CLI banner, help, dispatch, entrypoint |
