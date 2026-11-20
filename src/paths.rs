use std::ffi::OsString;
use std::path::{Path, PathBuf};

pub fn home() -> PathBuf {
    if let Some(h) = std::env::var_os("PEBL_HOME") {
        return PathBuf::from(h);
    }
    dirs::home_dir()
        .unwrap_or_else(|| PathBuf::from("."))
        .join(".pebl")
}

pub fn state() -> PathBuf {
    home().join("state.json")
}

pub fn config() -> PathBuf {
    home().join("config.toml")
}

pub fn sock() -> PathBuf {
    if let Some(s) = std::env::var_os("PEBL_SOCK") {
        return PathBuf::from(s);
    }
    home().join("pebl.sock")
}

pub fn update_cache() -> PathBuf {
    home().join("update.json")
}

pub fn statusline_dir() -> PathBuf {
    home().join("statusline")
}

pub fn events_log() -> PathBuf {
    home().join("events.log")
}

pub fn daemon_log() -> PathBuf {
    home().join("daemon.log")
}

pub fn claude_settings() -> PathBuf {
    home().join("claude-settings.json")
}

pub fn tmux_conf() -> PathBuf {
    home().join("tmux.conf")
}

pub fn timeline() -> PathBuf {
    home().join("timeline")
}

pub fn recipes() -> PathBuf {
    home().join("recipes")
}

pub fn reviews() -> PathBuf {
    home().join("reviews")
}

pub fn memory() -> PathBuf {
    home().join("memory")
}

pub fn prompts() -> PathBuf {
    home().join("prompts")
}

pub fn worktrees() -> PathBuf {
    home().join("worktrees")
}

pub fn tmux_socket() -> String {
    std::env::var("PEBL_TMUX_SOCKET").unwrap_or_else(|_| "pebl".into())
}

pub fn claude_dir() -> Option<PathBuf> {
    claude_dir_from(
        std::env::var_os("CLAUDE_CONFIG_DIR"),
        dirs::home_dir().as_deref(),
    )
}

pub fn claude_projects() -> Option<PathBuf> {
    claude_dir().map(|d| d.join("projects"))
}

fn claude_dir_from(var: Option<OsString>, home: Option<&Path>) -> Option<PathBuf> {
    match var.filter(|v| !v.is_empty()) {
        Some(v) => {
            let p = PathBuf::from(v);
            match (p.strip_prefix("~"), home) {
                (Ok(rest), Some(h)) => Some(h.join(rest)),
                _ => Some(p),
            }
        }
        None => home.map(|h| h.join(".claude")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn claude_dir_defaults_to_home() {
        let home = Path::new("/u/me");
        assert_eq!(
            claude_dir_from(None, Some(home)),
            Some(PathBuf::from("/u/me/.claude"))
        );
        assert_eq!(
            claude_dir_from(Some("".into()), Some(home)),
            Some(PathBuf::from("/u/me/.claude"))
        );
        assert_eq!(claude_dir_from(None, None), None);
    }

    #[test]
    fn claude_dir_follows_config_dir_env() {
        let home = Path::new("/u/me");
        assert_eq!(
            claude_dir_from(Some("/work/claude".into()), Some(home)),
            Some(PathBuf::from("/work/claude"))
        );
        assert_eq!(
            claude_dir_from(Some("~/.claude-work".into()), Some(home)),
            Some(PathBuf::from("/u/me/.claude-work"))
        );
        assert_eq!(
            claude_dir_from(Some("/work/claude".into()), None),
            Some(PathBuf::from("/work/claude"))
        );
    }
}
