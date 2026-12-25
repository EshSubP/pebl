use crate::backend::tmux::sh_quote;
use crate::history::Tokens;
use crate::model::Status;
use serde_json::Value;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

const EVENTS: [(&str, u8); 8] = [
    ("SessionStart", 5),
    ("UserPromptSubmit", 5),
    ("PreToolUse", 5),
    ("PostToolUse", 5),
    ("PermissionRequest", 5),
    ("Stop", 5),
    ("Interrupt", 3),
    ("SessionEnd", 3),
];

#[derive(Clone, Debug)]
pub struct Setup {
    pub bin: Option<String>,
    pub home: PathBuf,
    pub notes: PathBuf,
}

pub fn home() -> PathBuf {
    std::env::var_os("CODEX_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| dirs::home_dir().map(|h| h.join(".codex")))
        .unwrap_or_else(|| ".codex".into())
}

pub fn lasting(bin: &str) -> String {
    let p = Path::new(bin);
    p.parent()
        .and_then(|d| std::fs::canonicalize(d).ok())
        .zip(p.file_name())
        .map(|(d, name)| d.join(name).display().to_string())
        .unwrap_or_else(|| bin.to_string())
}

fn quoted(s: &str) -> String {
    Value::String(s.into())
        .to_string()
        .replace('\u{7f}', "\\u007f")
}

fn hook_args(pebl: &str) -> Vec<String> {
    EVENTS
        .iter()
        .flat_map(|(event, timeout)| {
            let command = quoted(&format!("{} hook {event}", sh_quote(pebl)));
            let matcher = if *event == "SessionStart" {
                "matcher=\"startup|resume|clear\","
            } else {
                ""
            };
            [
                "-c".to_string(),
                format!("hooks.{event}=[{{{matcher}hooks=[{{type=\"command\",command={command},timeout={timeout}}}]}}]"),
            ]
        })
        .collect()
}

pub fn argv(bin: &str, pebl: &str, resume: Option<&str>, prompt: &str) -> Vec<String> {
    let mut argv = vec![bin.to_string(), "--no-daemon".into()];
    argv.extend(hook_args(pebl));
    if let Some(id) = resume {
        argv.extend(["resume".into(), id.into()]);
    }
    if !prompt.is_empty() {
        argv.extend(["--".into(), prompt.into()]);
    }
    argv
}

pub fn with_notes(argv: Vec<String>, notes: &Path) -> Vec<String> {
    let script = r#"notes=$1; bin=$2; shift 2; exec "$bin" -c "developer_instructions=$(cat "$notes")" "$@""#;
    let mut out: Vec<String> = ["sh", "-c", script, "pebl"].map(String::from).to_vec();
    out.push(notes.display().to_string());
    out.extend(argv);
    out
}

pub fn write_notes(setup: &Setup, project: &str, text: &str) -> std::io::Result<PathBuf> {
    let own = std::fs::read_to_string(setup.home.join("config.toml"))
        .ok()
        .and_then(|t| toml::from_str::<toml::Table>(&t).ok())
        .and_then(|t| Some(t.get("developer_instructions")?.as_str()?.to_string()))
        .filter(|t| !t.trim().is_empty());
    let all = match own {
        Some(own) => format!("{own}\n\n{text}"),
        None => text.to_string(),
    };
    std::fs::create_dir_all(&setup.notes)?;
    let file = setup.notes.join(project);
    std::fs::write(&file, quoted(&all))?;
    Ok(file)
}

pub fn from_screen(text: &str) -> Status {
    let tail: Vec<&str> = text
        .lines()
        .rev()
        .filter(|l| !l.trim().is_empty())
        .take(25)
        .collect();
    let has = |needle: &str| tail.iter().any(|l| l.contains(needle));
    if has("Hooks need review")
        || has("› 1. Yes")
        || has("Would you like to run the following command?")
    {
        Status::Waiting
    } else if has("esc to interrupt") {
        Status::Running
    } else {
        Status::Idle
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rollout {
    total: (u64, u64),
    pub used: u64,
    pub size: u64,
    pub failed: bool,
}

impl Rollout {
    pub fn pct(&self) -> Option<f64> {
        (self.size > 0 && self.used > 0).then(|| self.used as f64 * 100.0 / self.size as f64)
    }
}

pub fn read_rollout(path: &Path, offset: u64, t: &mut Tokens, r: &mut Rollout) -> u64 {
    let Ok(mut f) = std::fs::File::open(path) else {
        return offset;
    };
    let mut buf = Vec::new();
    if f.seek(SeekFrom::Start(offset)).is_err() || f.read_to_end(&mut buf).is_err() {
        return offset;
    }
    let Some(end) = buf.iter().rposition(|b| *b == b'\n') else {
        return offset;
    };
    for line in String::from_utf8_lossy(&buf[..end]).lines() {
        let wanted = [
            "\"token_count\"",
            "\"task_started\"",
            "\"task_complete\"",
            "\"assistant\"",
        ];
        if !wanted.iter().any(|w| line.contains(w)) {
            continue;
        }
        if let Ok(v) = serde_json::from_str::<Value>(line) {
            follow(&v, t, r);
        }
    }
    offset + end as u64 + 1
}

fn follow(v: &Value, t: &mut Tokens, r: &mut Rollout) {
    let text = |ptr: &str| v.pointer(ptr).and_then(Value::as_str);
    let num = |ptr: &str| v.pointer(ptr).and_then(Value::as_u64);
    match (text("/type"), text("/payload/type")) {
        (Some("event_msg"), Some("task_started")) => {
            r.failed = false;
            if let Some(n) = num("/payload/model_context_window") {
                r.size = n;
            }
        }
        (Some("event_msg"), Some("task_complete")) => {
            r.failed = v.pointer("/payload/error").is_some_and(|e| !e.is_null());
        }
        (Some("event_msg"), Some("token_count")) => {
            let (Some(input), Some(output)) = (
                num("/payload/info/total_token_usage/input_tokens"),
                num("/payload/info/total_token_usage/output_tokens"),
            ) else {
                return;
            };
            let day = text("/timestamp").and_then(|s| s.get(..10)).unwrap_or("");
            let e = t.by_day.entry(day.to_string()).or_default();
            e.0 += input.saturating_sub(r.total.0);
            e.1 += output.saturating_sub(r.total.1);
            r.total = (input, output);
            if let Some(n) = num("/payload/info/last_token_usage/total_tokens") {
                r.used = n;
            }
            if let Some(n) = num("/payload/info/model_context_window") {
                r.size = n;
            }
        }
        (Some("response_item"), Some("message")) if text("/payload/role") == Some("assistant") => {
            let parts: Vec<&str> = v
                .pointer("/payload/content")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|p| p.get("text").and_then(Value::as_str))
                .collect();
            if !parts.is_empty() {
                t.last_text = parts.join("\n");
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn launch_passes_valid_hooks_and_never_uses_the_shared_server() {
        let a = argv("codex", "/my apps/pebl", Some("abc"), "");
        assert_eq!(&a[..2], ["codex", "--no-daemon"]);
        assert_eq!(&a[a.len() - 2..], ["resume", "abc"]);
        let settings: Vec<&String> = a.iter().filter(|x| x.starts_with("hooks.")).collect();
        assert_eq!(settings.len(), EVENTS.len());
        for s in settings {
            let t: toml::Table = toml::from_str(s).unwrap();
            let (event, v) = t["hooks"].as_table().unwrap().iter().next().unwrap();
            let h = &v[0]["hooks"][0];
            assert_eq!(
                h["command"].as_str().unwrap(),
                format!("'/my apps/pebl' hook {event}")
            );
        }
        let fresh = argv("codex", "pebl", None, "-v is broken");
        assert_eq!(&fresh[fresh.len() - 2..], ["--", "-v is broken"]);
        assert!(!fresh.iter().any(|x| x.contains("bypass")));
    }

    #[test]
    fn a_temporary_folder_link_is_resolved() {
        let tmp = tempfile::tempdir().unwrap();
        let real = std::fs::canonicalize(tmp.path()).unwrap().join("real");
        std::fs::create_dir_all(&real).unwrap();
        let link = tmp.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();
        assert_eq!(
            lasting(&link.join("codex").display().to_string()),
            real.join("codex").display().to_string()
        );
    }

    #[test]
    fn notes_keep_the_users_own_instructions() {
        let tmp = tempfile::tempdir().unwrap();
        let setup = Setup {
            bin: None,
            home: tmp.path().join("codex"),
            notes: tmp.path().join("notes"),
        };
        std::fs::create_dir_all(&setup.home).unwrap();
        std::fs::write(
            setup.home.join("config.toml"),
            "developer_instructions = \"be brief\"\n",
        )
        .unwrap();
        let file = write_notes(&setup, "p1", "use \"pnpm\"\nnot $(npm) `x`").unwrap();
        let echo = tmp.path().join("echo.sh");
        std::fs::write(&echo, "#!/bin/sh\nprintf '%s|' \"$@\"\n").unwrap();
        std::fs::set_permissions(&echo, std::os::unix::fs::PermissionsExt::from_mode(0o755))
            .unwrap();
        let argv = with_notes(
            vec![echo.display().to_string(), "--".into(), "a b".into()],
            &file,
        );
        let out = std::process::Command::new(&argv[0])
            .args(&argv[1..])
            .output()
            .unwrap();
        let out = String::from_utf8(out.stdout).unwrap();
        let args: Vec<&str> = out.split('|').collect();
        assert_eq!((args[0], args[2], args[3]), ("-c", "--", "a b"));
        let t: toml::Table = toml::from_str(args[1]).unwrap();
        assert_eq!(
            t["developer_instructions"].as_str().unwrap(),
            "be brief\n\nuse \"pnpm\"\nnot $(npm) `x`"
        );
    }

    #[test]
    fn rollout_gives_context_tokens_reply_and_errors() {
        let tmp = tempfile::tempdir().unwrap();
        let p = tmp.path().join("r.jsonl");
        let ev = |p: Value| {
            format!(
                "{}\n",
                json!({"timestamp": "2026-12-25T01:00:00Z", "type": "event_msg", "payload": p})
            )
        };
        let count = |i: u64, o: u64| {
            ev(json!({"type": "token_count", "info": {
                "total_token_usage": {"input_tokens": i, "output_tokens": o},
                "last_token_usage": {"total_tokens": 50_000},
                "model_context_window": 200_000}}))
        };
        let reply = format!(
            "{}\n",
            json!({"type": "response_item", "payload": {"type": "message", "role": "assistant",
                "content": [{"type": "output_text", "text": "done"}]}})
        );
        let first = ev(json!({"type": "task_started", "model_context_window": 200_000}))
            + &count(1000, 10)
            + &count(1000, 10)
            + &reply
            + &ev(json!({"type": "task_complete"}));
        std::fs::write(&p, &first).unwrap();
        let (mut t, mut r) = (Tokens::default(), Rollout::default());
        let off = read_rollout(&p, 0, &mut t, &mut r);
        assert_eq!(off as usize, first.len());
        assert_eq!(t.on("2026-12-25"), (1000, 10));
        assert_eq!(t.last_text, "done");
        assert_eq!(r.pct(), Some(25.0));
        assert!(!r.failed);
        let next = ev(json!({"type": "task_started"}))
            + &count(3000, 30)
            + &ev(json!({"type": "task_complete", "error": {"message": "bad"}}));
        std::fs::write(&p, first + &next).unwrap();
        read_rollout(&p, off, &mut t, &mut r);
        assert_eq!(t.total(), (3000, 30));
        assert!(r.failed);
    }

    #[test]
    fn screen_shows_the_hook_review_and_approvals_as_waiting() {
        assert_eq!(
            from_screen("Hooks need review\n› 1. Review hooks\n"),
            Status::Waiting
        );
        assert_eq!(
            from_screen("  $ touch x\n\n› 1. Yes, proceed (y)\n"),
            Status::Waiting
        );
        assert_eq!(
            from_screen("• Working (2s • esc to interrupt)\n› Ask\n"),
            Status::Running
        );
        assert_eq!(from_screen("› Ask Codex to do anything\n"), Status::Idle);
    }
}
