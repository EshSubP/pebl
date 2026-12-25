mod app;
mod backend;
mod checks;
mod client;
mod codex;
mod complete;
mod config;
mod daemon;
mod diff;
mod gallery;
mod git;
mod history;
mod hotkey;
mod ipc;
mod jel;
mod memory;
mod model;
mod notifier;
mod notify;
mod paths;
mod popup;
use std::io::IsTerminal;
mod profile;
mod profile_menu;
mod project;
mod prompts;
mod queue;
mod recipes;
mod review;
mod search;
mod status;
mod store;
mod telemetry;
mod timeline;
mod timeline_view;
mod tips;
mod ui;
mod update;
mod view;
mod voice;

use anyhow::{bail, Context, Result};
use backend::tmux::{Tmux, BG_SESSION, UI_SESSION};
use clap::{Parser, Subcommand};
use std::time::{Duration, Instant};

#[derive(Parser)]
#[command(
    name = "pebl",
    version,
    about = "Run several Claude Code sessions side by side, in your terminal"
)]
struct Cli {
    #[command(subcommand)]
    cmd: Option<Cmd>,
}

#[derive(Subcommand)]
enum Cmd {
    #[command(about = "Add a project (default: current directory)")]
    Add {
        path: Option<String>,
        #[arg(long)]
        name: Option<String>,
    },
    #[command(about = "Start a Claude Code session")]
    New {
        #[arg(help = "Project name or path (default: the selected project)")]
        project: Option<String>,
        #[arg(long, short)]
        name: Option<String>,
        #[arg(long, short, help = "First prompt to send")]
        prompt: Option<String>,
    },
    #[command(
        about = "Move a Claude Code conversation into pebl and open it (default: the one running this command, else the newest in this folder)"
    )]
    Adopt {
        #[arg(help = "Project folder (default: the current directory)")]
        path: Option<std::path::PathBuf>,
        #[arg(
            long,
            help = "Claude session id to move (default: $CLAUDE_CODE_SESSION_ID, else the newest in that folder)"
        )]
        id: Option<String>,
        #[arg(long, help = "Don't open the pebl window afterwards")]
        no_open: bool,
    },
    #[command(about = "List sessions with status (tab separated)")]
    Ls,
    #[command(
        about = "Show the checks pebl runs after each turn in a project, and where to change them"
    )]
    Checks {
        #[arg(help = "Project folder (default: the current directory)")]
        path: Option<std::path::PathBuf>,
    },
    #[command(about = "Multi-step workflows that run on their own, step after step")]
    Recipe {
        #[command(subcommand)]
        action: RecipeCmd,
    },
    #[command(about = "Queue tasks that run in their own worktrees, a few at a time")]
    Queue {
        #[command(subcommand)]
        action: QueueCmd,
    },
    #[command(about = "Check tmux, claude and the hook setup")]
    Doctor,
    #[command(about = "Bring pebl to the front, or open it in a new terminal window")]
    Summon,
    #[command(about = "Add another Claude account (work, personal, ...) and log in to it")]
    Login,
    #[command(
        about = "Set up your Claude accounts: add one, pick the one new sessions use, give a project its own"
    )]
    Profile {
        #[command(subcommand)]
        action: Option<ProfileCmd>,
    },
    #[command(about = "Read Claude's replies aloud with ElevenLabs (alt+v in pebl)")]
    Voice {
        #[command(subcommand)]
        action: Option<VoiceCmd>,
    },
    #[command(about = "Global shortcut that summons pebl (macOS)")]
    Hotkey {
        #[command(subcommand)]
        action: HotkeyCmd,
    },
    #[command(
        about = "Restart pebl's own panes and daemon on the installed version (sessions keep running)"
    )]
    Reload,
    #[command(
        about = "Update pebl to the latest version from GitHub, then reload it (sessions keep running)"
    )]
    Update,
    #[command(about = "Stop pebl and every session it runs")]
    Kill {
        #[arg(long)]
        yes: bool,
    },
    #[command(about = "Play pebl's notification sounds so you can hear them")]
    Chime {
        #[arg(help = "waiting, done or error (default: all three)")]
        kind: Option<String>,
    },
    #[command(about = "Pick the sidebar mascot (shows every mascot in every mood)")]
    Mascots {
        #[arg(long, hide = true)]
        svg: Option<u64>,
    },
    #[command(about = "Render a sample screen without starting anything")]
    Preview {
        #[arg(long, default_value_t = 120)]
        width: u16,
        #[arg(long, default_value_t = 40)]
        height: u16,
    },
    #[command(hide = true)]
    Hook { event: String },
    #[command(hide = true)]
    Statusline,
    #[command(hide = true)]
    Review {
        #[arg(long)]
        sid: String,
        #[arg(long)]
        cwd: std::path::PathBuf,
        #[arg(long, default_value = "")]
        title: String,
        #[arg(long, default_value = "truecolor")]
        color: String,
    },
    #[command(hide = true)]
    Timeline {
        #[arg(long)]
        sid: String,
        #[arg(long, default_value = "")]
        title: String,
        #[arg(long, default_value = "truecolor")]
        color: String,
    },
    #[command(hide = true)]
    Daemon,
    #[command(hide = true)]
    View { role: String },
    #[command(hide = true)]
    Ctl { args: Vec<String> },
}

#[derive(Subcommand)]
enum VoiceCmd {
    #[command(about = "Save your ElevenLabs API key (asks for it when left out)")]
    Key { key: Option<String> },
    #[command(about = "Say something to check the key and the voice")]
    Test { text: Option<String> },
    #[command(about = "List the voices your ElevenLabs account can use")]
    Voices,
    #[command(about = "Pick a voice by name or id")]
    Use { voice: String },
    #[command(about = "Say out loud which session needs you: on or off")]
    Alerts { state: String },
    #[command(about = "Turn voice off and forget the key")]
    Off,
}

#[derive(Subcommand)]
enum ProfileCmd {
    #[command(about = "List your accounts and the one this folder uses")]
    Ls,
    #[command(about = "Add a Claude Code account and log in to it")]
    Add {
        name: String,
        #[arg(
            long,
            help = "Where Claude Code keeps this account (default: ~/.claude-<name>)"
        )]
        dir: Option<String>,
        #[arg(long, help = "Don't open Claude Code to log in now")]
        no_login: bool,
    },
    #[command(about = "Stop offering an account (its folder is kept)")]
    Remove { name: String },
    #[command(about = "Use a profile for every session in a project")]
    Use {
        name: String,
        #[arg(help = "Project folder (default: the current folder)")]
        path: Option<std::path::PathBuf>,
    },
    #[command(about = "Go back to the default account for a project")]
    Clear {
        #[arg(help = "Project folder (default: the current folder)")]
        path: Option<std::path::PathBuf>,
    },
}

#[derive(Subcommand)]
enum RecipeCmd {
    #[command(about = "List your recipes and the current project's shared ones")]
    Ls,
    #[command(about = "Install a recipe from a .toml file or a URL")]
    Add { source: String },
    #[command(about = "Run a recipe as a queued task in a new worktree")]
    Run {
        name: String,
        #[arg(
            long,
            short,
            help = "Project name or path (default: the selected project)"
        )]
        project: Option<String>,
        #[arg(
            long = "var",
            short,
            help = "A value for a {{placeholder}}, as name=value"
        )]
        vars: Vec<String>,
    },
}

#[derive(Subcommand)]
enum QueueCmd {
    #[command(about = "Add a task, or every open \"- [ ]\" item from a Markdown file")]
    Add {
        #[arg(help = "What to do (the first line becomes the title)")]
        prompt: Option<String>,
        #[arg(
            long,
            short,
            help = "Project name or path (default: the selected project)"
        )]
        project: Option<String>,
        #[arg(
            long,
            short,
            help = "Read tasks from a Markdown checklist like tasks.md"
        )]
        file: Option<std::path::PathBuf>,
        #[arg(
            long,
            short,
            default_value_t = 1,
            help = "Run this many attempts in parallel and pick the best (1 to 4)"
        )]
        attempts: u8,
    },
    #[command(about = "List queued tasks (tab separated)")]
    Ls,
}

#[derive(Subcommand)]
enum HotkeyCmd {
    #[command(about = "Install the launchd agent")]
    Install {
        #[arg(
            long,
            default_value = "cmd",
            help = "Double-tap ctrl, option, cmd, shift or space; or a combo like cmd+shift+p (needs no permission)"
        )]
        trigger: String,
    },
    Uninstall,
    Status,
}

fn main() {
    let cli = Cli::parse();
    if let Some(Cmd::Hook { event }) = &cli.cmd {
        status::hook::run(event);
        return;
    }
    if let Err(e) = run(cli) {
        eprintln!("pebl: {e:#}");
        std::process::exit(1);
    }
}

fn run(cli: Cli) -> Result<()> {
    match cli.cmd {
        None => open(),
        Some(Cmd::Add { path, name }) => {
            let path = match path {
                Some(p) => p,
                None => std::env::current_dir()?.display().to_string(),
            };
            let shown = name
                .clone()
                .unwrap_or_else(|| model::folder_name(&model::untilde(&path)));
            let mut args = vec!["add".to_string(), path];
            args.extend(name);
            let reply = ctl_started(&args)?;
            if let Some(e) = reply.strip_prefix("error: ") {
                bail!("{e}");
            }
            println!("added {shown}; open pebl to start a session in it");
            Ok(())
        }
        Some(Cmd::New {
            project,
            name,
            prompt,
        }) => print_reply(&ctl_started(&[
            "new".into(),
            project.unwrap_or_default(),
            name.unwrap_or_default(),
            prompt.unwrap_or_default(),
        ])?),
        Some(Cmd::Adopt { path, id, no_open }) => adopt(path, id, no_open),
        Some(Cmd::Checks { path }) => show_checks(path),
        Some(Cmd::Recipe { action }) => match action {
            RecipeCmd::Ls => {
                let here = std::env::current_dir().ok();
                for r in recipes::load(&paths::recipes(), here.as_deref()) {
                    let vars = r.vars();
                    let needs = if vars.is_empty() {
                        String::new()
                    } else {
                        format!("  needs: {}", vars.join(", "))
                    };
                    println!(
                        "{:<20} {} steps  {}{needs}",
                        r.name,
                        r.steps.len(),
                        model::tilde(&r.path)
                    );
                }
                Ok(())
            }
            RecipeCmd::Add { source } => {
                let text = if source.starts_with("https://") || source.starts_with("http://") {
                    let out = std::process::Command::new("curl")
                        .args(["-fsSL", "-m", "20", &source])
                        .output()
                        .context("running curl")?;
                    if !out.status.success() {
                        bail!("couldn't download {source}");
                    }
                    String::from_utf8_lossy(&out.stdout).into_owned()
                } else {
                    std::fs::read_to_string(&source).with_context(|| format!("reading {source}"))?
                };
                let path = recipes::install(&paths::recipes(), &text)?;
                println!("installed {}", model::tilde(&path));
                Ok(())
            }
            RecipeCmd::Run {
                name,
                project,
                vars,
            } => {
                let mut args = vec!["recipe-run".to_string(), project.unwrap_or_default(), name];
                args.extend(vars);
                print_reply(&ctl_started(&args)?)
            }
        },
        Some(Cmd::Queue { action }) => match action {
            QueueCmd::Add {
                prompt,
                project,
                file,
                attempts,
            } => {
                let tasks = match (prompt, file) {
                    (Some(p), None) => vec![p],
                    (None, Some(f)) => {
                        let text = std::fs::read_to_string(&f)
                            .with_context(|| format!("reading {}", f.display()))?;
                        queue::from_markdown(&text)
                    }
                    (Some(_), Some(_)) => bail!("give a task or --file, not both"),
                    (None, None) => bail!("give a task, or --file tasks.md"),
                };
                if tasks.is_empty() {
                    bail!("no open \"- [ ]\" items in that file");
                }
                for t in &tasks {
                    print_reply(&ctl_started(&[
                        "queue-add".into(),
                        project.clone().unwrap_or_default(),
                        attempts.to_string(),
                        t.clone(),
                    ])?)?;
                }
                Ok(())
            }
            QueueCmd::Ls => {
                print!("{}", ipc::ctl(&paths::sock(), &["queue-ls".into()])?);
                Ok(())
            }
        },
        Some(Cmd::Ls) => {
            let out = match ipc::ctl(&paths::sock(), &["ls".into()]) {
                Ok(s) => s,
                Err(_) => offline_ls()?,
            };
            print!("{out}");
            Ok(())
        }
        Some(Cmd::Doctor) => doctor(),
        Some(Cmd::Login) => {
            if accounts(profile_menu::add)?.0 {
                reload()?;
            }
            Ok(())
        }
        Some(Cmd::Summon) => hotkey::summon(config::load(&paths::config())?.terminal.as_deref()),
        Some(Cmd::Profile { action }) => {
            let here = |p: Option<std::path::PathBuf>| match p {
                Some(p) => Ok(p),
                None => std::env::current_dir(),
            };
            let Some(action) = action else {
                if std::io::stdin().is_terminal() {
                    let (changed, start) = accounts(profile_menu::menu)?;
                    if start {
                        if changed && daemon_up() {
                            reload()?;
                        }
                        return open();
                    }
                    if changed {
                        reload()?;
                    }
                } else {
                    accounts(profile_menu::list)?;
                }
                return Ok(());
            };
            match action {
                ProfileCmd::Ls => {
                    accounts(profile_menu::list)?;
                }
                ProfileCmd::Add {
                    name,
                    dir,
                    no_login,
                } => profile::add(&name, dir.as_deref(), !no_login)?,
                ProfileCmd::Remove { name } => {
                    let dir = profile::remove(&paths::config(), &name)?;
                    println!("Removed {name}. Its login and history stay in {dir}; delete that folder to get rid of them.");
                    reload()?;
                }
                ProfileCmd::Use { name, path } => profile::use_for(Some(&name), &here(path)?)?,
                ProfileCmd::Clear { path } => profile::use_for(None, &here(path)?)?,
            }
            Ok(())
        }
        Some(Cmd::Voice { action }) => {
            match action {
                None => {
                    let cfg = config::load(&paths::config()).unwrap_or_default();
                    println!("voice: {}", voice::status(&cfg.voice));
                    println!(
                        "spoken alerts: {}",
                        if cfg.notify.speak.any() { "on" } else { "off" }
                    );
                    println!("\npebl voice key | test | voices | use NAME | alerts on|off | off");
                }
                Some(VoiceCmd::Key { key }) => voice::set_key(key)?,
                Some(VoiceCmd::Test { text }) => {
                    let cfg = config::load(&paths::config()).unwrap_or_default();
                    let text = text.unwrap_or_else(|| {
                        "Hi, it's pebl. I'll read Claude's replies to you.".into()
                    });
                    voice::say(&cfg.voice, &text)?;
                }
                Some(VoiceCmd::Voices) => voice::list_voices()?,
                Some(VoiceCmd::Use { voice: v }) => voice::use_voice(&v)?,
                Some(VoiceCmd::Alerts { state }) => match state.as_str() {
                    "on" => voice::set_alerts(true)?,
                    "off" => voice::set_alerts(false)?,
                    _ => anyhow::bail!("say on or off"),
                },
                Some(VoiceCmd::Off) => voice::off()?,
            }
            Ok(())
        }
        Some(Cmd::Hotkey { action }) => match action {
            HotkeyCmd::Install { trigger } => {
                hotkey::install(&trigger)?;
                if trigger.contains('+') {
                    println!("Hotkey installed: press {trigger} to summon pebl.");
                } else {
                    println!("Hotkey installed: double-tap {trigger} to summon pebl.");
                    println!("Allow \"pebl-hotkey\" under Privacy & Security > Input Monitoring, then run:");
                    println!("  launchctl kickstart -k gui/$(id -u)/com.pebl.hotkey");
                }
                Ok(())
            }
            HotkeyCmd::Uninstall => {
                hotkey::uninstall()?;
                println!("Hotkey removed.");
                Ok(())
            }
            HotkeyCmd::Status => {
                println!("{}", hotkey::status());
                Ok(())
            }
        },
        Some(Cmd::Reload) => reload(),
        Some(Cmd::Update) => update(),
        Some(Cmd::Kill { yes }) => {
            if !yes {
                bail!("this stops every Claude Code session pebl is running; rerun with --yes");
            }
            let _ = Tmux::new(paths::tmux_socket()).kill_server();
            let _ = std::fs::remove_file(paths::sock());
            Ok(())
        }
        Some(Cmd::Mascots { svg: Some(f) }) => {
            println!("{}", gallery::svg(f));
            Ok(())
        }
        Some(Cmd::Mascots { svg: None }) => gallery::run(),
        Some(Cmd::Preview { width, height }) => preview(width, height),
        Some(Cmd::Chime { kind }) => {
            use crate::view::NoticeKind;
            let cfg = config::load(&paths::config())?.notify;
            if !cfg.chime {
                println!("chimes are off (chime = false in ~/.pebl/config.toml)");
            }
            let all = [
                ("waiting", NoticeKind::Waiting, "a session needs you"),
                ("done", NoticeKind::Done, "a session finished"),
                ("error", NoticeKind::Error, "a session hit an error"),
            ];
            for (name, k, what) in all {
                if kind.as_deref().is_some_and(|x| x != name) {
                    continue;
                }
                let sound = match k {
                    NoticeKind::Waiting => &cfg.chime_waiting,
                    NoticeKind::Done => &cfg.chime_done,
                    _ => &cfg.chime_error,
                };
                if sound.is_empty() {
                    println!("{name:<8} off");
                    continue;
                }
                println!("{name:<8} {sound:<10} {what}");
                if !notify::sound_path(sound).exists() {
                    println!(
                        "         (no such sound: {})",
                        notify::sound_path(sound).display()
                    );
                    continue;
                }
                notify::chime(sound);
            }
            Ok(())
        }
        Some(Cmd::Review {
            sid,
            cwd,
            title,
            color,
        }) => {
            let mode = if color == "256" {
                ui::theme::ColorMode::Indexed
            } else {
                ui::theme::ColorMode::Truecolor
            };
            review::run(&sid, &cwd, &title, mode)
        }
        Some(Cmd::Timeline { sid, title, color }) => {
            let mode = if color == "256" {
                ui::theme::ColorMode::Indexed
            } else {
                ui::theme::ColorMode::Truecolor
            };
            timeline_view::run(&sid, &title, mode)
        }
        Some(Cmd::Hook { .. }) => Ok(()),
        Some(Cmd::Statusline) => {
            status::hook::statusline();
            Ok(())
        }
        Some(Cmd::Daemon) => daemon::run(),
        Some(Cmd::View { role }) => {
            let role = match role.as_str() {
                "sidebar" => ipc::Role::Sidebar,
                "stage" => ipc::Role::Stage,
                "bar" => ipc::Role::Bar,
                "tabs" => ipc::Role::Tabs,
                _ => bail!("unknown view {role}"),
            };
            client::run(role)
        }
        Some(Cmd::Ctl { args }) => {
            if let Ok(out) = ipc::ctl(&paths::sock(), &args) {
                print!("{}", out);
            }
            Ok(())
        }
    }
}

pub fn self_exe() -> String {
    std::env::current_exe()
        .and_then(std::fs::canonicalize)
        .map(|p| p.display().to_string())
        .unwrap_or_else(|_| "pebl".into())
}

fn show_checks(path: Option<std::path::PathBuf>) -> Result<()> {
    let dir = match path {
        Some(p) => p,
        None => std::env::current_dir()?,
    };
    let dir = std::fs::canonicalize(&dir).with_context(|| format!("{}", dir.display()))?;
    let private = project::private_file(&dir);
    let off = config::load(&paths::config())?.checks == Some(false);
    let (found, from) = match checks::configured(&[&dir]) {
        Some((c, file)) => (c, format!("from {}", file.display())),
        None if off => (
            checks::Checks::default(),
            "detection is off (checks = false in ~/.pebl/config.toml)".into(),
        ),
        None => (checks::detect(&dir), "detected from the project".into()),
    };
    println!("{}  {from}", model::tilde(&dir));
    if found.is_empty() {
        println!("  no checks: no test, lint or typecheck scripts found");
    }
    for (name, cmd) in &found.commands {
        println!("  {name:<10} {cmd}");
    }
    if found.auto_fix > 0 {
        println!("  auto_fix   {}", found.auto_fix);
    }
    println!(
        "\nTo change them without touching the repo, put a [checks] table in\n  {}\nfor example:\n\n[checks]\ntest = \"npm test\"\nauto_fix = 0\n\nAn empty [checks] table turns them off for this project.",
        private.display()
    );
    Ok(())
}

fn print_reply(s: &str) -> Result<()> {
    if let Some(e) = s.strip_prefix("error: ") {
        bail!("{e}");
    }
    if !s.is_empty() {
        println!("{s}");
    }
    Ok(())
}

pub fn truecolor() -> bool {
    let ct = std::env::var("COLORTERM").unwrap_or_default();
    if ct == "truecolor" || ct == "24bit" {
        return true;
    }
    matches!(
        std::env::var("TERM_PROGRAM").unwrap_or_default().as_str(),
        "iTerm.app" | "WezTerm" | "ghostty" | "vscode" | "WarpTerminal"
    )
}

fn daemon_cmd(pebl: &str) -> String {
    format!(
        "{} daemon 2>>{}",
        backend::tmux::sh_quote(pebl),
        backend::tmux::sh_quote(&paths::daemon_log().display().to_string())
    )
}

const REPO: &str = "https://github.com/buricodes/pebl";

fn update() -> Result<()> {
    which("cargo").context("cargo isn't installed; get it from https://rustup.rs")?;
    let latest = update::check_now();
    if let Some(v) = &latest {
        if !update::is_newer(v, update::current()) {
            println!("pebl {} is the latest version.", update::current());
            return Ok(());
        }
        println!("Updating pebl {} to {v}", update::current());
    } else {
        println!("Updating pebl from {REPO}");
    }
    let mut args = vec!["install", "--git", REPO, "--locked", "--force"];
    let tag = latest.map(|v| format!("v{v}"));
    if let Some(t) = &tag {
        args.extend(["--tag", t.as_str()]);
    }
    let ok = std::process::Command::new("cargo")
        .args(&args)
        .status()
        .context("running cargo")?
        .success();
    if !ok {
        bail!("the update didn't build; your current pebl is unchanged");
    }
    println!("pebl is up to date.");
    reload()
}

fn reload() -> Result<()> {
    let t = Tmux::new(paths::tmux_socket());
    if !t.has_session(BG_SESSION) {
        println!("pebl isn't running; nothing to reload.");
        return Ok(());
    }
    let pebl = self_exe();
    t.run(&[
        "respawn-pane",
        "-k",
        "-t",
        &format!("={BG_SESSION}:daemon"),
        &daemon_cmd(&pebl),
    ])?;
    let start = Instant::now();
    while ipc::ctl(&paths::sock(), &["ls".into()]).is_err()
        && start.elapsed() < Duration::from_secs(5)
    {
        std::thread::sleep(Duration::from_millis(100));
    }
    ensure_daemon()?;
    t.respawn_views(&pebl)?;
    println!("pebl reloaded; sessions kept running.");
    Ok(())
}

fn ensure_daemon() -> Result<Tmux> {
    which("tmux").with_context(|| format!("tmux is not installed ({})", tmux_hint()))?;
    std::fs::create_dir_all(paths::home())?;
    let cfg = config::load(&paths::config())?;
    let pebl = self_exe();
    std::fs::write(
        paths::tmux_conf(),
        backend::tmux::config(&pebl, truecolor(), &cfg),
    )?;
    let conf = paths::tmux_conf().display().to_string();
    let t = Tmux::new(paths::tmux_socket());

    if ipc::ctl(&paths::sock(), &["ls".into()]).is_ok() {
        let _ = t.run(&["source-file", &conf]);
        return Ok(t);
    }
    let cmd = daemon_cmd(&pebl);
    if t.has_session(BG_SESSION) {
        let _ = t.run(&["source-file", &conf]);
        t.run(&[
            "new-window",
            "-d",
            "-t",
            &format!("={BG_SESSION}:"),
            "-n",
            "daemon",
            &cmd,
        ])?;
    } else {
        let mut c = t.command();
        c.args([
            "-f",
            &conf,
            "new-session",
            "-d",
            "-s",
            BG_SESSION,
            "-n",
            "daemon",
        ]);
        let out = c.output().context("starting tmux")?;
        if !out.status.success() {
            bail!(
                "starting tmux: {}",
                String::from_utf8_lossy(&out.stderr).trim()
            );
        }
        let _ = t.run(&["source-file", &conf]);
        t.run(&[
            "respawn-pane",
            "-k",
            "-t",
            &format!("={BG_SESSION}:daemon"),
            &cmd,
        ])?;
    }
    let start = Instant::now();
    while ipc::ctl(&paths::sock(), &["ls".into()]).is_err() {
        if start.elapsed() > Duration::from_secs(5) {
            bail!(
                "the pebl daemon did not start; see {}",
                paths::daemon_log().display()
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(t)
}

fn adopt(path: Option<std::path::PathBuf>, id: Option<String>, no_open: bool) -> Result<()> {
    let cwd = match path {
        Some(p) => p,
        None => std::env::current_dir()?,
    };
    let cwd = std::fs::canonicalize(&cwd).with_context(|| cwd.display().to_string())?;
    let from_claude = std::env::var("CLAUDE_CODE_SESSION_ID")
        .ok()
        .filter(|s| !s.is_empty());
    let id = match id.or(from_claude) {
        Some(id) => id,
        None => {
            let roots = profile::project_roots(&profile::load());
            history::newest_in(&roots, &cwd).ok_or_else(|| {
                anyhow::anyhow!("no Claude Code conversation found for {}", cwd.display())
            })?
        }
    };
    let reply = ctl_started(&["adopt".into(), id, cwd.display().to_string()])?;
    if let Some(e) = reply.strip_prefix("error: ") {
        bail!("{e}");
    }
    println!("moved \"{reply}\" into pebl as a copy; the original conversation is untouched");
    if no_open {
        return Ok(());
    }
    hotkey::summon(config::load(&paths::config())?.terminal.as_deref())
}

fn ctl_started(args: &[String]) -> Result<String> {
    ensure_daemon()?;
    ipc::ctl(&paths::sock(), args)
}

fn tmux_hint() -> &'static str {
    if cfg!(target_os = "macos") {
        "brew install tmux"
    } else {
        "sudo apt install tmux   (or your distro's package manager)"
    }
}

fn tmux_version() -> Option<(u32, u32)> {
    let out = std::process::Command::new("tmux").arg("-V").output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout);
    let v = text.split_whitespace().nth(1)?;
    let mut parts = v
        .split(|c: char| !c.is_ascii_digit())
        .filter(|p| !p.is_empty());
    Some((
        parts.next()?.parse().ok()?,
        parts.next().unwrap_or("0").parse().ok()?,
    ))
}

fn preflight() -> Result<()> {
    let mut missing: Vec<String> = Vec::new();
    match which("tmux") {
        None => missing.push(format!(
            "tmux is not installed. Install it with:\n      {}",
            tmux_hint()
        )),
        Some(_) => {
            if let Some((major, minor)) = tmux_version() {
                if (major, minor) < (3, 2) {
                    missing.push(format!(
                        "tmux {major}.{minor} is too old; pebl needs 3.2 or newer. Update it with:\n      {}",
                        tmux_hint()
                    ));
                }
            }
        }
    }
    if which("claude").is_none() {
        missing.push(
            "Claude Code is not installed (or `claude` is not on your PATH). Install it from:\n      https://docs.claude.com/en/docs/claude-code\n    then run `claude` once to log in."
                .to_string(),
        );
    }
    if missing.is_empty() {
        return Ok(());
    }
    eprintln!(
        "pebl needs {} first:\n",
        if missing.len() == 1 {
            "one thing"
        } else {
            "a few things"
        }
    );
    for (i, m) in missing.iter().enumerate() {
        eprintln!("  {}. {m}\n", i + 1);
    }
    eprintln!("Then run `pebl` again. `pebl doctor` checks everything, and the full setup is at\nhttps://github.com/buricodes/pebl#install");
    std::process::exit(1);
}

fn daemon_up() -> bool {
    ipc::ctl(&paths::sock(), &["ls".into()]).is_ok()
}

fn accounts(f: fn(&mut profile_menu::Ctx) -> Result<bool>) -> Result<(bool, bool)> {
    let stdin = std::io::stdin();
    let mut input = stdin.lock();
    let login = |dir: &std::path::Path, email: Option<&str>| {
        let mut claude = std::process::Command::new("claude");
        claude.args(["auth", "login"]);
        if let Some(e) = email {
            claude.args(["--email", e]);
        }
        if Some(dir) != profile::default_dir().as_deref() {
            claude.env("CLAUDE_CONFIG_DIR", dir);
        } else {
            claude.env_remove("CLAUDE_CONFIG_DIR");
        }
        if !claude.status().is_ok_and(|s| s.success()) {
            println!(
                "\nThe sign-in didn't finish. Check that `claude` is installed, then try again."
            );
        }
    };
    let projects = store::load(&paths::state())
        .map(|st| st.projects.into_iter().map(|p| p.path).collect())
        .unwrap_or_default();
    let mut ctx = profile_menu::Ctx {
        config: paths::config(),
        home: dirs::home_dir().context("no home folder")?,
        here: std::env::current_dir()?,
        projects,
        input: &mut input,
        login: &login,
        start: false,
    };
    let changed = f(&mut ctx)?;
    Ok((changed, ctx.start))
}

fn first_launch() -> bool {
    !paths::state().exists()
        && profile::load().is_empty()
        && std::io::stdin().is_terminal()
        && ipc::ctl(&paths::sock(), &["ls".into()]).is_err()
}

fn open() -> Result<()> {
    preflight()?;
    if first_launch() {
        accounts(|ctx| profile_menu::onboarding(ctx).map(|_| false))?;
    }
    let t = ensure_daemon()?;
    let (w, h) = crossterm::terminal::size().unwrap_or((120, 40));
    let cwd = std::env::current_dir()?.display().to_string();
    let color = if truecolor() { "truecolor" } else { "256" };
    let reply = ipc::ctl(
        &paths::sock(),
        &[
            "ensure-ui".into(),
            cwd,
            w.to_string(),
            h.to_string(),
            color.into(),
        ],
    )?;
    if let Some(e) = reply.strip_prefix("error: ") {
        bail!("{e}");
    }
    let mut c = t.command();
    c.args(["attach-session", "-t", &format!("={UI_SESSION}")]);
    if std::env::var_os("TMUX").is_some() {
        eprintln!("pebl: running inside tmux; nesting a second tmux client");
    }
    c.status().context("attaching to tmux")?;
    Ok(())
}

fn which(bin: &str) -> Option<String> {
    daemon::find_in_path(bin)
}

fn offline_ls() -> Result<String> {
    let st = store::load(&paths::state())?;
    let mut out = String::new();
    for p in &st.projects {
        for s in st.sessions_of(&p.id) {
            out.push_str(&format!("{}\t{}\t{:?}\n", p.name, s.name, s.status).to_lowercase());
        }
    }
    Ok(out)
}

fn doctor() -> Result<()> {
    let mut ok = true;
    let mut check = |name: &str, res: Result<String, String>| match res {
        Ok(s) => println!("  ✓ {name}  {s}"),
        Err(s) => {
            ok = false;
            println!("  ✕ {name}  {s}");
        }
    };
    let tmux = std::process::Command::new("tmux").arg("-V").output();
    check(
        "tmux",
        match tmux {
            Ok(o) if o.status.success() => {
                let v = String::from_utf8_lossy(&o.stdout).trim().to_string();
                let num: f32 = v
                    .trim_start_matches("tmux ")
                    .trim_end_matches(char::is_alphabetic)
                    .parse()
                    .unwrap_or(0.0);
                if num >= 3.2 {
                    Ok(v)
                } else {
                    Err(format!("{v} (need >= 3.2)"))
                }
            }
            _ => Err("not installed (brew install tmux)".into()),
        },
    );
    check(
        "claude",
        which("claude").ok_or_else(|| "not on PATH".to_string()),
    );
    println!(
        "  · codex  {}",
        which("codex").unwrap_or_else(|| "not installed (optional)".into())
    );
    let config = paths::claude_dir();
    check(
        "claude config",
        match config {
            Some(p) if p.exists() => Ok(p.display().to_string()),
            Some(p) => Err(format!("{} missing; run `claude` once", p.display())),
            None => Err("no home directory".into()),
        },
    );
    check("pebl home", Ok(paths::home().display().to_string()));
    let daemon = ipc::ctl(&paths::sock(), &["ls".into()]).is_ok();
    println!(
        "  · daemon  {}",
        if daemon {
            "running"
        } else {
            "not running (starts with `pebl`)"
        }
    );
    let hooks = paths::claude_settings();
    if hooks.exists() {
        println!(
            "  · hooks  {} (passed per session with --settings)",
            hooks.display()
        );
    } else {
        println!("  · hooks  written on first launch");
    }
    println!("  · hotkey  {}", hotkey::status());
    println!("  · notifications  {}", notifier::status());
    println!(
        "  · voice  {}",
        voice::status(&config::load(&paths::config()).unwrap_or_default().voice)
    );
    let profiles = profile::load();
    if profiles.is_empty() {
        println!("  · accounts  one (~/.claude); `pebl login` adds another");
    } else {
        let names: Vec<&str> = profiles.keys().map(String::as_str).collect();
        println!("  · accounts  profiles {}", names.join(", "));
    }
    if std::env::var("TERM_PROGRAM").as_deref() == Ok("Apple_Terminal") {
        println!("  · new line  Terminal.app sends shift+enter as plain enter: type \\ then enter, or option+enter with Option as Meta on");
    } else {
        println!("  · new line  shift+enter, or \\ then enter");
    }
    match update::check_now() {
        Some(latest) if update::is_newer(&latest, update::current()) => println!(
            "  · version  {} (pebl {latest} is out: run `pebl update`)",
            update::current()
        ),
        Some(_) => println!("  · version  {} (latest)", update::current()),
        None => println!(
            "  · version  {} (couldn't check GitHub for a newer one)",
            update::current()
        ),
    }
    let tele = crate::config::load(&paths::config())
        .ok()
        .and_then(|c| c.telemetry);
    if telemetry::enabled(tele) {
        println!("  · usage ping  on: an anonymous id and the version, once a day (telemetry = false turns it off)");
    } else {
        println!("  · usage ping  off");
    }
    if !ok {
        bail!("some checks failed");
    }
    Ok(())
}

fn preview(width: u16, height: u16) -> Result<()> {
    use model::Status::*;
    use view::*;
    let row = |n: &str, s, m: &str| SessionRow {
        name: n.into(),
        status: s,
        meta: m.into(),
        col: None,
        ctx: None,
        marked: None,
        check: None,
        recent: false,
        codex: false,
    };
    let projects = vec![
        ProjectRow {
            profile: None,
            name: "nova-api".into(),
            open: true,
            total: 3,
            waiting: 1,
            sessions: vec![
                row("auth-refactor", Running, "2m"),
                row("migrate-staging", Waiting, "input"),
                SessionRow {
                    recent: true,
                    ..row("docs-pass", Idle, "12m")
                },
            ],
        },
        ProjectRow {
            profile: None,
            name: "billing-svc".into(),
            open: true,
            total: 3,
            waiting: 0,
            sessions: vec![
                row("onboarding-flow", Running, "14s"),
                row("e2e-tests", Error, "exit 1"),
                SessionRow {
                    codex: true,
                    ..row("a11y-audit", Idle, "3h")
                },
            ],
        },
        ProjectRow {
            profile: None,
            name: "infra".into(),
            open: false,
            total: 3,
            waiting: 0,
            sessions: vec![],
        },
    ];
    let v = View {
        projects,
        cursor: Some(Cursor::Session(0, 0)),
        active: Some(Active {
            project: "nova-api".into(),
            session: "auth-refactor".into(),
            status: Running,
            age: "2m".into(),
            account: None,
        }),
        focus: Focus::Main,
        layout: Layout::for_width(width, false),
        counts: Counts {
            running: 3,
            waiting: 1,
            idle: 4,
            error: 1,
            exited: 0,
        },
        path: "~/code/nova-api".into(),
        stage: Stage::Help,
        color: if truecolor() {
            ui::theme::ColorMode::Truecolor
        } else {
            ui::theme::ColorMode::Indexed
        },
        ..Default::default()
    };
    let buf = ui::screen::render(&v, width, height, ui::screen::Main::Stage);
    let mut out = String::new();
    let mut last = ratatui::style::Style::default();
    for y in 0..height {
        for x in 0..width {
            let c = &buf[(x, y)];
            let st = c.style();
            if st != last {
                out.push_str("\x1b[0m");
                out.push_str(&ansi(&st));
                last = st;
            }
            out.push_str(c.symbol());
        }
        out.push_str("\x1b[0m\n");
        last = ratatui::style::Style::default();
    }
    print!("{out}");
    Ok(())
}

fn ansi(st: &ratatui::style::Style) -> String {
    use ratatui::style::{Color, Modifier};
    let mut s = String::new();
    let col = |c: Color, base: u8| match c {
        Color::Rgb(r, g, b) => format!("\x1b[{base};2;{r};{g};{b}m"),
        Color::Indexed(i) => format!("\x1b[{base};5;{i}m"),
        _ => String::new(),
    };
    if let Some(fg) = st.fg {
        s.push_str(&col(fg, 38));
    }
    if let Some(bg) = st.bg {
        s.push_str(&col(bg, 48));
    }
    if st.add_modifier.contains(Modifier::BOLD) {
        s.push_str("\x1b[1m");
    }
    s
}
