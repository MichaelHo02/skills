// Source: src/cli.ts
use crate::agents::detect::is_running_in_agent;
use crate::commands::{
    add::{run_add, ADD_SPECS},
    args::parse_cli_args,
    config::{run_config, show_config_help},
    find::run_find,
    init::run_init,
    install::run_install_from_lock,
    list::run_list,
    migrate::run_migrate,
    remove::run_remove,
    sync::run_sync,
    update::run_update,
    use_cmd::run_use,
};
use crate::config::load_cli_config;
use crate::diagnostics::{format_error, SkillsError};
use crate::ui::color::{bold, dim, grays, reset, text};
use crate::utils::telemetry::set_version;
use std::path::PathBuf;

const LOGO_LINES: &[&str] = &[
    "███████╗██╗  ██╗██╗██╗     ██╗     ███████╗",
    "██╔════╝██║ ██╔╝██║██║     ██║     ██╔════╝",
    "███████╗█████╔╝ ██║██║     ██║     ███████╗",
    "╚════██║██╔═██╗ ██║██║     ██║     ╚════██║",
    "███████║██║  ██╗██║███████╗███████╗███████║",
    "╚══════╝╚═╝  ╚═╝╚═╝╚══════╝╚══════╝╚══════╝",
];

fn show_logo() {
    let gs = grays();
    let r = reset();
    println!();
    for (i, line) in LOGO_LINES.iter().enumerate() {
        println!("{}{line}{r}", gs[i]);
    }
}

fn show_banner() {
    let d = dim();
    let t = text();
    let r = reset();
    show_logo();
    println!();
    println!("{d}The open agent skills ecosystem{r}\n");
    let entries: &[(&str, &str)] = &[
        ("add <package>", "Add a new skill"),
        ("use <package>@<skill>", "Use a skill without installing"),
        ("remove", "Remove installed skills"),
        ("list", "List installed skills"),
        ("find [query]", "Search for skills"),
        ("update", "Update installed skills"),
        ("migrate", "Migrate legacy agent skills to .agents/skills"),
        ("install", "Restore from skills-lock.json"),
        ("init [name]", "Create a new skill"),
        ("sync", "Sync skills from node_modules"),
        ("config", "View and edit YAML configuration"),
    ];
    for (cmd, desc) in entries {
        println!("  {d}skills{r} {t}{cmd:<24}{r}  {d}{desc}{r}");
    }
    println!("\n{d}try:{r} npx skills add vercel-labs/agent-skills");
    println!("\nDiscover more skills at {t}https://skills.sh/{r}\n");
}

fn show_help() {
    let b = bold();
    let t = text();
    let r = reset();
    println!(
        "\n{b}Usage:{r} skills <command> [options]\n\n\
{b}Manage Skills:{r}\n  \
add <package>           Add a skill package (alias: a)\n  \
use <package>@<skill>   Generate a prompt for using one skill without installing it\n  \
remove [skills]         Remove installed skills (aliases: rm, r)\n  \
list, ls                List installed skills\n  \
find [query]            Search for skills (aliases: search, f, s)\n\n\
{b}Updates:{r}\n  \
check [skills...]       Check for updates without installing\n  \
update [skills...]      Update skills to latest versions (alias: upgrade)\n  \
migrate                 Copy legacy agent skills into .agents/skills\n\n\
{b}Project:{r}\n  \
install                 Restore skills from skills-lock.json (alias: i)\n  \
init [name]             Initialize a skill (creates <name>/SKILL.md or ./SKILL.md)\n  \
sync                    Sync skills from node_modules into agent directories\n  \
config [subcommand]     View, edit, and validate local/global YAML configuration\n\n\
{b}Options:{r}\n  \
--help, -h              Show this help message\n  \
--version, -v           Show version number\n\n\
Discover more skills at {t}https://skills.sh/{r}\n"
    );
}

pub fn run(args: &[String]) -> Result<(), SkillsError> {
    set_version(env!("CARGO_PKG_VERSION"));
    let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));

    if args.is_empty() {
        if !is_running_in_agent() {
            show_banner();
        }
        return Ok(());
    }

    let command = args[0].as_str();
    let rest = &args[1..];

    if command == "--version" || command == "-v" {
        println!("{}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if command == "--help" || command == "-h" {
        show_help();
        return Ok(());
    }
    if rest.iter().any(|a| a == "--help" || a == "-h") {
        if command == "config" {
            show_config_help();
        } else {
            show_help();
        }
        return Ok(());
    }

    let no_config = rest.iter().any(|a| a == "--no-config");
    let config = load_cli_config(&cwd, no_config);

    match command {
        "list" | "ls" => run_list(rest, &config, &cwd),
        "config" => run_config(rest, &cwd),
        "find" | "search" | "f" | "s" => run_find(rest),
        "init" => run_init(rest, &cwd),
        "experimental_install" => run_install_from_lock(rest, &config, &cwd),
        "i" | "install" | "a" | "add" => {
            let parsed = parse_cli_args(rest, ADD_SPECS, true);
            if (command == "i" || command == "install") && parsed.positionals.is_empty() {
                return run_install_from_lock(rest, &config, &cwd);
            }
            run_add(rest, &config, &cwd)
        }
        "use" => run_use(rest, &config, &cwd),
        "remove" | "rm" | "r" => run_remove(rest, &config, &cwd),
        "sync" | "experimental_sync" => run_sync(rest, &config, &cwd),
        "check" => run_update(rest, "check", &config, &cwd),
        "update" | "upgrade" => run_update(rest, "update", &config, &cwd),
        "migrate" => run_migrate(rest, &config, &cwd),
        other => {
            let err = SkillsError::unknown_command(other);
            println!("{}", format_error(&err));
            Err(err)
        }
    }
}
