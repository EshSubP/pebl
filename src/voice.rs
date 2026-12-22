use crate::config::Voice;
use crate::paths;
use anyhow::{bail, Context, Result};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const API: &str = "https://api.elevenlabs.io/v1";
pub const KEYS_PAGE: &str = "https://elevenlabs.io/app/settings/api-keys";

pub fn speakable(text: &str, max: usize) -> String {
    let mut out = String::new();
    let mut fence = false;
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with("```") || t.starts_with("~~~") {
            fence = !fence;
            continue;
        }
        if fence || t.starts_with('|') || t.starts_with("    ") {
            continue;
        }
        if !t.is_empty() && t.chars().all(|c| matches!(c, '-' | '*' | '_' | '=' | ' ')) {
            continue;
        }
        let t = t.trim_start_matches(['#', '>']).trim();
        let t = list_text(t);
        let t = inline(t);
        let t = t.trim();
        if t.is_empty() {
            continue;
        }
        if !out.is_empty() {
            out.push(' ');
        }
        out.push_str(t);
        if !t.ends_with(['.', '!', '?', ':', ';', ',']) {
            out.push('.');
        }
    }
    cut(&out, max)
}

fn list_text(t: &str) -> &str {
    if let Some(rest) = t
        .strip_prefix("- ")
        .or_else(|| t.strip_prefix("* "))
        .or_else(|| t.strip_prefix("+ "))
    {
        return rest.trim_start_matches("[ ] ").trim_start_matches("[x] ");
    }
    let digits = t.chars().take_while(char::is_ascii_digit).count();
    if digits > 0 {
        if let Some(rest) = t[digits..]
            .strip_prefix(". ")
            .or_else(|| t[digits..].strip_prefix(") "))
        {
            return rest;
        }
    }
    t
}

fn inline(t: &str) -> String {
    let mut s = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(i) = rest.find('[') {
        s.push_str(&rest[..i]);
        let after = &rest[i + 1..];
        match after
            .find("](")
            .and_then(|j| after[j + 2..].find(')').map(|k| (j, j + 2 + k + 1)))
        {
            Some((j, end)) => {
                s.push_str(&after[..j]);
                rest = &after[end..];
            }
            None => {
                s.push('[');
                rest = after;
            }
        }
    }
    s.push_str(rest);
    let s = s.replace("**", "").replace("__", "").replace('`', "");
    s.split(' ')
        .map(|w| {
            if w.starts_with("http://") || w.starts_with("https://") {
                "a link"
            } else {
                w
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn cut(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    let head: String = s.chars().take(max).collect();
    match head.rfind(['.', '!', '?']) {
        Some(i) if i > max / 2 => head[..=i].to_string(),
        _ => format!("{}…", head.trim_end()),
    }
}

fn curl(key: &str, args: &[&str]) -> Result<(String, Vec<u8>)> {
    let mut child = Command::new("curl")
        .args(["-sS", "-m", "60", "-H", "@-", "-w", "\n%{http_code}"])
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("running curl")?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(format!("xi-api-key: {key}\n").as_bytes())?;
    }
    let out = child.wait_with_output()?;
    if !out.status.success() {
        bail!(
            "could not reach ElevenLabs: {}",
            String::from_utf8_lossy(&out.stderr).trim()
        );
    }
    let text = String::from_utf8_lossy(&out.stdout).to_string();
    let (body, code) = text.rsplit_once('\n').unwrap_or(("", text.as_str()));
    Ok((code.trim().to_string(), body.as_bytes().to_vec()))
}

fn api_error(code: &str, body: &[u8]) -> anyhow::Error {
    let v: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    let detail = &v["detail"];
    let msg = detail["message"]
        .as_str()
        .or_else(|| detail.as_str())
        .or_else(|| detail["status"].as_str())
        .unwrap_or("");
    match code {
        "401" => anyhow::anyhow!("ElevenLabs refused the key. {msg} Set a new one: pebl voice key"),
        _ => anyhow::anyhow!("ElevenLabs error {code}. {msg}"),
    }
}

pub fn synth(cfg: &Voice, key: &str, text: &str, out: &Path) -> Result<()> {
    let body = serde_json::json!({ "text": text, "model_id": cfg.model }).to_string();
    let url = format!(
        "{API}/text-to-speech/{}?output_format=mp3_44100_128",
        cfg.voice
    );
    let out_s = out.to_string_lossy().to_string();
    let (code, err) = curl(
        key,
        &[
            "-o",
            &out_s,
            "-X",
            "POST",
            "-H",
            "Content-Type: application/json",
            "--data-binary",
            &body,
            &url,
        ],
    )?;
    if code != "200" {
        let body = std::fs::read(out).unwrap_or(err);
        let _ = std::fs::remove_file(out);
        return Err(api_error(&code, &body));
    }
    Ok(())
}

pub struct VoiceInfo {
    pub id: String,
    pub name: String,
    pub about: String,
}

pub fn voices(key: &str) -> Result<Vec<VoiceInfo>> {
    let (code, body) = curl(key, &[&format!("{API}/voices")])?;
    if code != "200" {
        return Err(api_error(&code, &body));
    }
    let v: serde_json::Value = serde_json::from_slice(&body)?;
    Ok(v["voices"]
        .as_array()
        .map(|a| a.as_slice())
        .unwrap_or_default()
        .iter()
        .map(|x| {
            let labels = &x["labels"];
            let about = ["gender", "accent", "descriptive", "age"]
                .iter()
                .filter_map(|k| labels[*k].as_str())
                .collect::<Vec<_>>()
                .join(", ");
            VoiceInfo {
                id: x["voice_id"].as_str().unwrap_or_default().to_string(),
                name: x["name"].as_str().unwrap_or_default().to_string(),
                about,
            }
        })
        .collect())
}

fn player(file: &Path) -> Result<Command> {
    let candidates: &[(&str, &[&str])] = &[
        ("afplay", &[]),
        ("mpv", &["--no-video", "--really-quiet"]),
        ("ffplay", &["-nodisp", "-autoexit", "-loglevel", "quiet"]),
        ("mpg123", &["-q"]),
    ];
    for (bin, args) in candidates {
        if let Some(path) = crate::daemon::find_in_path(bin) {
            let mut c = Command::new(path);
            c.args(*args)
                .arg(file)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null());
            return Ok(c);
        }
    }
    bail!("no audio player found (install mpv, ffplay or mpg123)")
}

fn clip_path() -> PathBuf {
    let n = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or_default();
    paths::home().join("voice").join(format!("{n}.mp3"))
}

pub fn say(cfg: &Voice, text: &str) -> Result<()> {
    let key = cfg.api_key().context("no ElevenLabs key: pebl voice key")?;
    let file = clip_path();
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    synth(cfg, &key, text, &file)?;
    let status = player(&file)?.status();
    let _ = std::fs::remove_file(&file);
    status?;
    Ok(())
}

pub struct Playback {
    stop: Arc<AtomicBool>,
    child: Arc<Mutex<Option<Child>>>,
    done: Receiver<Result<(), String>>,
}

impl Playback {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(c) = self
            .child
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .as_mut()
        {
            let _ = c.kill();
        }
    }

    #[cfg(test)]
    pub fn silent() -> Self {
        let (_, done) = mpsc::channel();
        Playback {
            stop: Arc::new(AtomicBool::new(false)),
            child: Arc::new(Mutex::new(None)),
            done,
        }
    }

    pub fn finished(&self) -> Option<Result<(), String>> {
        match self.done.try_recv() {
            Ok(r) => Some(r),
            Err(TryRecvError::Empty) => None,
            Err(TryRecvError::Disconnected) => Some(Ok(())),
        }
    }
}

pub fn start(cfg: Voice, text: String) -> Playback {
    let stop = Arc::new(AtomicBool::new(false));
    let child: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
    let (tx, done) = mpsc::channel();
    let (s, c) = (stop.clone(), child.clone());
    std::thread::spawn(move || {
        let r = play(&cfg, &text, &s, &c);
        let _ = tx.send(r.map_err(|e| format!("{e:#}")));
    });
    Playback { stop, child, done }
}

fn play(cfg: &Voice, text: &str, stop: &AtomicBool, child: &Mutex<Option<Child>>) -> Result<()> {
    let key = cfg.api_key().context("no ElevenLabs key: pebl voice key")?;
    let file = clip_path();
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    synth(cfg, &key, text, &file)?;
    if !stop.load(Ordering::SeqCst) {
        let c = player(&file)?.spawn()?;
        *child.lock().unwrap_or_else(|e| e.into_inner()) = Some(c);
        loop {
            let finished = child
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_mut()
                .is_none_or(|c| !matches!(c.try_wait(), Ok(None)));
            if finished {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    let _ = std::fs::remove_file(&file);
    Ok(())
}

pub fn status(cfg: &Voice) -> String {
    match cfg.api_key() {
        Some(_) => format!(
            "ElevenLabs, voice {}; alt+v reads the last reply aloud",
            cfg.voice
        ),
        None => "off (pebl voice key to read replies aloud with ElevenLabs)".into(),
    }
}

pub fn set_key(key: Option<String>) -> Result<()> {
    let key = match key {
        Some(k) => k,
        None => {
            println!("Paste your ElevenLabs API key ({KEYS_PAGE}) and press enter:");
            let mut line = String::new();
            std::io::stdin().read_line(&mut line)?;
            line
        }
    };
    let key = key.trim().to_string();
    if key.is_empty() {
        bail!("no key given");
    }
    if let Err(e) = voices(&key) {
        if e.to_string().contains("refused") && !e.to_string().contains("permission") {
            return Err(e);
        }
    }
    write(&[("key", toml::Value::String(key))])?;
    println!("Key saved in ~/.pebl/config.toml (readable only by you).");
    println!("Run `pebl reload`, then alt+v reads a session's last reply aloud. Try it now: pebl voice test");
    Ok(())
}

pub fn write(entries: &[(&str, toml::Value)]) -> Result<()> {
    let config = paths::config();
    let mut table = crate::profile::read_table(&config).unwrap_or_default();
    let voice = table
        .entry("voice")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if let Some(t) = voice.as_table_mut() {
        for (k, v) in entries {
            t.insert((*k).into(), v.clone());
        }
    }
    crate::profile::write_table(&config, table)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

pub fn set_alerts(on: bool) -> Result<()> {
    let config = paths::config();
    let mut table = crate::profile::read_table(&config).unwrap_or_default();
    let notify = table
        .entry("notify")
        .or_insert_with(|| toml::Value::Table(toml::Table::new()));
    if let Some(t) = notify.as_table_mut() {
        t.insert("speak".into(), toml::Value::Boolean(on));
    }
    crate::profile::write_table(&config, table)?;
    println!(
        "Spoken alerts {}. Run `pebl reload` to apply.",
        if on {
            "on: pebl says which session needs you"
        } else {
            "off"
        }
    );
    Ok(())
}

pub fn off() -> Result<()> {
    let config = paths::config();
    let mut table = crate::profile::read_table(&config).unwrap_or_default();
    table.remove("voice");
    crate::profile::write_table(&config, table)?;
    println!("Voice off and the key removed. Run `pebl reload` to apply.");
    Ok(())
}

pub fn list_voices() -> Result<()> {
    let cfg = crate::config::load(&paths::config())
        .unwrap_or_default()
        .voice;
    let key = cfg
        .api_key()
        .context("no ElevenLabs key yet: pebl voice key")?;
    let list = voices(&key)?;
    let w = list.iter().map(|v| v.name.len()).max().unwrap_or(0);
    for v in &list {
        let mark = if v.id == cfg.voice { "●" } else { " " };
        println!("{mark} {:<w$}  {}  {}", v.name, v.id, v.about);
    }
    println!("\nPick one: pebl voice use <id or name>");
    Ok(())
}

pub fn use_voice(want: &str) -> Result<()> {
    let cfg = crate::config::load(&paths::config())
        .unwrap_or_default()
        .voice;
    let id = match cfg.api_key().map(|k| voices(&k)) {
        Some(Ok(list)) => list
            .into_iter()
            .find(|v| v.id == want || v.name.eq_ignore_ascii_case(want))
            .map(|v| v.id)
            .with_context(|| format!("no voice called {want}; see pebl voice voices"))?,
        _ => want.to_string(),
    };
    write(&[("voice", toml::Value::String(id.clone()))])?;
    println!("Voice set to {id}. Run `pebl reload` to apply.");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn code_tables_and_markup_are_not_read_aloud() {
        let reply = "## Done\n\nI fixed the **login** bug in `src/auth.rs`.\n\n```rust\nfn main() {}\n```\n\n| a | b |\n|---|---|\n\n- Added a test\n- See [the docs](https://example.com/x) or https://example.com\n\n---\n1. Run it";
        assert_eq!(
            speakable(reply, 1000),
            "Done. I fixed the login bug in src/auth.rs. Added a test. See the docs or a link. Run it."
        );
    }

    #[test]
    fn long_replies_stop_at_a_sentence() {
        let s = "One two three. Four five six. Seven eight nine.";
        assert_eq!(speakable(s, 35), "One two three. Four five six.");
        assert_eq!(speakable("", 10), "");
    }
}
