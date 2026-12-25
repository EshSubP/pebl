use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub keys: Keys,
    pub terminal: Option<String>,
    pub background: Option<String>,
    pub editor: Option<String>,
    pub mascot: Option<String>,
    pub notify: Notify,
    pub statusline: Option<bool>,
    pub update_check: Option<bool>,
    pub telemetry: Option<bool>,
    pub checks: Option<bool>,
    pub recent: Option<toml::Value>,
    pub agent: Option<String>,
    pub profiles: std::collections::BTreeMap<String, String>,
    pub profile: Option<String>,
    pub voice: Voice,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Voice {
    pub key: String,
    pub voice: String,
    pub model: String,
    pub max_chars: usize,
}

impl Default for Voice {
    fn default() -> Self {
        Voice {
            key: String::new(),
            voice: "EXAVITQu4vr4xnSDxMaL".into(),
            model: "eleven_flash_v2_5".into(),
            max_chars: 2500,
        }
    }
}

impl Voice {
    pub fn api_key(&self) -> Option<String> {
        Some(self.key.trim().to_string())
            .filter(|k| !k.is_empty())
            .or_else(|| {
                std::env::var("ELEVENLABS_API_KEY")
                    .ok()
                    .filter(|k| !k.trim().is_empty())
            })
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Notify {
    pub desktop: Events,
    pub bell: Events,
    pub osc: Events,
    pub chime: bool,
    pub chime_waiting: String,
    pub chime_done: String,
    pub chime_error: String,
    pub phone: String,
    pub phone_after: u64,
    pub speak: Events,
}

impl Default for Notify {
    fn default() -> Self {
        Notify {
            desktop: Events::All(true),
            bell: if cfg!(target_os = "macos") {
                Events::All(false)
            } else {
                Events::Only(vec!["waiting".into()])
            },
            osc: Events::All(false),
            chime: true,
            chime_waiting: "Glass".into(),
            chime_done: "Pop".into(),
            chime_error: "Basso".into(),
            phone: String::new(),
            phone_after: 120,
            speak: Events::All(false),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Events {
    All(bool),
    Only(Vec<String>),
}

impl Events {
    pub fn on(&self, kind: crate::view::NoticeKind) -> bool {
        use crate::view::NoticeKind::*;
        let name = match kind {
            Waiting => "waiting",
            Error => "error",
            Done => "done",
            _ => return false,
        };
        match self {
            Events::All(on) => *on,
            Events::Only(list) => list.iter().any(|e| e.eq_ignore_ascii_case(name)),
        }
    }

    pub fn any(&self) -> bool {
        match self {
            Events::All(on) => *on,
            Events::Only(list) => !list.is_empty(),
        }
    }
}

impl Notify {
    pub fn anything(&self) -> bool {
        self.desktop.any()
            || self.bell.any()
            || self.osc.any()
            || self.chime
            || !self.phone.is_empty()
            || self.speak.any()
    }

    pub fn sound_for(&self, kind: crate::view::NoticeKind) -> Option<String> {
        use crate::view::NoticeKind::*;
        if !self.chime {
            return None;
        }
        let s = match kind {
            Waiting => &self.chime_waiting,
            Done => &self.chime_done,
            Error => &self.chime_error,
            _ => return None,
        };
        (!s.is_empty()).then(|| s.clone())
    }
}

pub const RECENT: u64 = 3600;

fn duration(s: &str) -> Option<u64> {
    let s = s.trim();
    if s.eq_ignore_ascii_case("off") {
        return Some(0);
    }
    let unit = match s.chars().last()? {
        's' => 1,
        'm' => 60,
        'h' => 3600,
        'd' => 86_400,
        _ => return None,
    };
    s[..s.len() - 1]
        .trim()
        .parse::<u64>()
        .ok()?
        .checked_mul(unit)
}

impl Config {
    pub fn agent(&self) -> crate::model::Agent {
        match self.agent.as_deref() {
            Some(a) if a.eq_ignore_ascii_case("codex") => crate::model::Agent::Codex,
            _ => crate::model::Agent::Claude,
        }
    }

    pub fn recent(&self) -> u64 {
        match &self.recent {
            Some(toml::Value::String(s)) => duration(s),
            Some(toml::Value::Integer(n)) => u64::try_from(*n).ok(),
            Some(toml::Value::Boolean(false)) => Some(0),
            _ => None,
        }
        .unwrap_or(RECENT)
    }

    pub fn mascot(&self) -> Option<String> {
        match self.mascot.as_deref() {
            Some("off") | Some("") => None,
            Some(m) if crate::ui::mascot::by_name(m).is_some() => Some(m.to_string()),
            _ => Some(crate::ui::mascot::DEFAULT.into()),
        }
    }

    pub fn background(&self) -> Option<&str> {
        match self.background.as_deref() {
            Some("default") | Some("") => None,
            Some(c) => Some(c),
            None => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Keys {
    pub next: String,
    pub prev: String,
    pub waiting: String,
    pub new_session: String,
    pub new_project: String,
    pub sidebar: String,
    pub focus: String,
    pub quit: String,
    pub split: String,
    pub close_column: String,
    pub search: String,
    pub mark: String,
    pub shell: String,
    pub prompts: String,
    pub inbox: String,
    pub ask: String,
    pub speak: String,
}

impl Default for Keys {
    fn default() -> Self {
        Keys {
            next: "C-j".into(),
            prev: "C-k".into(),
            waiting: "C-g".into(),
            new_session: "C-n".into(),
            new_project: "C-o".into(),
            sidebar: "C-b".into(),
            focus: "C-Space".into(),
            quit: "C-q".into(),
            split: "C-\\".into(),
            close_column: "C-w".into(),
            search: "C-f".into(),
            mark: "C-x".into(),
            shell: "C-t".into(),
            prompts: "C-p".into(),
            inbox: "C-y".into(),
            ask: "M-a".into(),
            speak: "M-v".into(),
        }
    }
}

impl Keys {
    pub fn bindings(&self) -> Vec<(&str, &'static str)> {
        [
            (self.next.as_str(), "next"),
            (self.prev.as_str(), "prev"),
            (self.waiting.as_str(), "waiting"),
            (self.new_session.as_str(), "new-session"),
            (self.new_project.as_str(), "new-project"),
            (self.sidebar.as_str(), "toggle-sidebar"),
            (self.focus.as_str(), "toggle-focus"),
            (self.quit.as_str(), "quit"),
            (self.split.as_str(), "split"),
            (self.search.as_str(), "search"),
            (self.mark.as_str(), "mark"),
            (self.shell.as_str(), "shell"),
            (self.prompts.as_str(), "prompts"),
            (self.inbox.as_str(), "inbox"),
            (self.ask.as_str(), "ask"),
            (self.speak.as_str(), "speak"),
        ]
        .into_iter()
        .filter(|(k, _)| !k.is_empty())
        .collect()
    }
}

pub fn load(path: &Path) -> Result<Config> {
    match std::fs::read_to_string(path) {
        Ok(s) => toml::from_str(&s).with_context(|| format!("parsing {}", path.display())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Config::default()),
        Err(e) => Err(e).with_context(|| format!("reading {}", path.display())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recent_window() {
        let secs = |s: &str| toml::from_str::<Config>(s).unwrap().recent();
        assert_eq!(secs(""), RECENT);
        assert_eq!(secs("recent = \"30m\""), 1800);
        assert_eq!(secs("recent = \"4h\""), 14_400);
        assert_eq!(secs("recent = \"1d\""), 86_400);
        assert_eq!(secs("recent = 90"), 90);
        assert_eq!(secs("recent = \"off\""), 0);
        assert_eq!(secs("recent = false"), 0);
        assert_eq!(secs("recent = \"soon\""), RECENT);
        assert_eq!(secs("recent = \"1é\""), RECENT);
    }

    #[test]
    fn partial_override() {
        let c: Config = toml::from_str("[keys]\nfocus = \"C-]\"\n").unwrap();
        assert_eq!(c.keys.focus, "C-]");
        assert_eq!(c.keys.next, "C-j");
    }

    #[test]
    fn notify_events_take_a_switch_or_a_list() {
        use crate::view::NoticeKind::*;
        let c: Config =
            toml::from_str("[notify]\ndesktop = false\nbell = [\"waiting\", \"Error\"]\n").unwrap();
        assert!(!c.notify.desktop.on(Waiting));
        assert!(c.notify.bell.on(Waiting) && c.notify.bell.on(Error) && !c.notify.bell.on(Done));
        assert!(!c.notify.osc.any());
        let d: Config = toml::from_str("[notify]\ndesktop = true\n").unwrap();
        assert!(d.notify.desktop.on(Done));
    }
}
