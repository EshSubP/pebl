use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Running,
    Waiting,
    Idle,
    Error,
    Exited,
}

impl Status {
    pub fn is_active(self) -> bool {
        matches!(self, Status::Running | Status::Waiting)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    #[default]
    Claude,
    Codex,
}

impl Agent {
    pub fn name(self) -> &'static str {
        match self {
            Agent::Claude => "Claude",
            Agent::Codex => "Codex",
        }
    }

    pub fn other(self) -> Agent {
        match self {
            Agent::Claude => Agent::Codex,
            Agent::Codex => Agent::Claude,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Project {
    pub id: String,
    pub name: String,
    pub path: PathBuf,
    #[serde(default = "yes")]
    pub open: bool,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Session {
    pub id: String,
    pub project: String,
    pub name: String,
    pub claude_id: String,
    #[serde(default)]
    pub pane: Option<String>,
    pub cwd: PathBuf,
    #[serde(default)]
    pub worktree: Option<PathBuf>,
    pub status: Status,
    pub since: u64,
    #[serde(default)]
    pub exit_code: Option<i32>,
    #[serde(default)]
    pub auto_name: bool,
    #[serde(default)]
    pub reviews: Option<String>,
    #[serde(default)]
    pub worked: Option<u64>,
    #[serde(default)]
    pub agent: Agent,
    #[serde(default)]
    pub transcript: Option<PathBuf>,
    #[serde(default)]
    pub profile: Option<String>,
}

impl Session {
    pub fn note_work(&mut self) {
        if self.status == Status::Running {
            self.worked = Some(now());
        }
    }

    pub fn is_recent(&self, at: u64, window: u64) -> bool {
        self.status == Status::Idle && self.worked.is_some_and(|w| at.saturating_sub(w) < window)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct State {
    #[serde(default)]
    pub projects: Vec<Project>,
    #[serde(default)]
    pub sessions: Vec<Session>,
    #[serde(default)]
    pub tasks: Vec<Task>,
    #[serde(default)]
    pub next_id: u64,
    #[serde(default)]
    pub used: std::collections::BTreeSet<String>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TaskState {
    Pending,
    Running,
    Review,
    Done,
    Failed,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Task {
    pub id: String,
    pub project: String,
    pub title: String,
    pub prompt: String,
    pub attempts: u8,
    pub state: TaskState,
    #[serde(default)]
    pub sessions: Vec<String>,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub runs: u32,
    #[serde(default)]
    pub plan: Vec<crate::recipes::Step>,
    #[serde(default)]
    pub at: usize,
    #[serde(default)]
    pub fixes: u8,
    #[serde(default)]
    pub reviewer: Option<String>,
    #[serde(default)]
    pub review_sent: bool,
    pub created: u64,
    #[serde(default)]
    pub started: Option<u64>,
    #[serde(default)]
    pub ended: Option<u64>,
}

impl Task {
    pub fn title_of(prompt: &str) -> String {
        let line = prompt
            .lines()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("task");
        let line = line.trim_start_matches(['-', '*', '#', ' ']);
        let line = line.strip_prefix("[ ]").unwrap_or(line).trim();
        line.chars().take(60).collect()
    }
}

fn yes() -> bool {
    true
}

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

impl State {
    pub fn fresh_id(&mut self, prefix: &str) -> String {
        self.next_id += 1;
        format!("{prefix}{}", self.next_id)
    }

    pub fn project(&self, id: &str) -> Option<&Project> {
        self.projects.iter().find(|p| p.id == id)
    }

    pub fn project_holding(&self, dir: &std::path::Path) -> Option<&Project> {
        let home = dirs::home_dir();
        self.projects
            .iter()
            .filter(|p| dir.starts_with(&p.path))
            .filter(|p| p.path == dir || Some(&p.path) != home.as_ref())
            .max_by_key(|p| p.path.components().count())
    }

    pub fn session(&self, id: &str) -> Option<&Session> {
        self.sessions.iter().find(|s| s.id == id)
    }

    pub fn session_mut(&mut self, id: &str) -> Option<&mut Session> {
        self.sessions.iter_mut().find(|s| s.id == id)
    }

    pub fn sessions_of<'a>(&'a self, project: &'a str) -> impl Iterator<Item = &'a Session> + 'a {
        self.sessions.iter().filter(move |s| s.project == project)
    }

    pub fn project_by_path(&self, path: &std::path::Path) -> Option<&Project> {
        self.projects.iter().find(|p| p.path == path)
    }

    pub fn add_project(&mut self, path: PathBuf, name: Option<String>) -> String {
        if let Some(p) = self.project_by_path(&path) {
            return p.id.clone();
        }
        let name = name.unwrap_or_else(|| folder_name(&path));
        let id = self.fresh_id("p");
        self.projects.push(Project {
            id: id.clone(),
            name,
            path,
            open: true,
        });
        id
    }

    pub fn move_project(&mut self, id: &str, by: i32) -> bool {
        let Some(i) = self.projects.iter().position(|p| p.id == id) else {
            return false;
        };
        let j = (i as i64 + by as i64).clamp(0, self.projects.len() as i64 - 1) as usize;
        if i == j {
            return false;
        }
        let p = self.projects.remove(i);
        self.projects.insert(j, p);
        true
    }

    pub fn add_task(&mut self, project: &str, prompt: &str, attempts: u8) -> String {
        let id = self.fresh_id("t");
        self.tasks.push(Task {
            id: id.clone(),
            project: project.into(),
            title: Task::title_of(prompt),
            prompt: prompt.trim().into(),
            attempts: attempts.clamp(1, 4),
            state: TaskState::Pending,
            sessions: Vec::new(),
            note: String::new(),
            runs: 0,
            plan: Vec::new(),
            at: 0,
            fixes: 0,
            reviewer: None,
            review_sent: false,
            created: now(),
            started: None,
            ended: None,
        });
        id
    }

    pub fn task_mut(&mut self, id: &str) -> Option<&mut Task> {
        self.tasks.iter_mut().find(|t| t.id == id)
    }

    pub fn set_status(&mut self, sid: &str, status: Status) -> bool {
        match self.session_mut(sid) {
            Some(s) if s.status != status => {
                s.note_work();
                s.status = status;
                s.since = now();
                true
            }
            _ => false,
        }
    }
}

pub fn folder_name(path: &std::path::Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

pub fn tilde(path: &std::path::Path) -> String {
    if let Some(home) = dirs::home_dir() {
        if let Ok(rest) = path.strip_prefix(&home) {
            if rest.as_os_str().is_empty() {
                return "~".into();
            }
            return format!("~/{}", rest.display());
        }
    }
    path.display().to_string()
}

pub fn utc_date(secs: u64) -> String {
    let days = (secs / 86_400) as i64;
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}")
}

pub fn short_count(n: u64) -> String {
    match n {
        0..=999 => n.to_string(),
        1_000..=999_999 => format!("{}k", (n + 500) / 1_000),
        _ => format!("{:.1}M", n as f64 / 1_000_000.0).replace(".0M", "M"),
    }
}

pub fn untilde(s: &str) -> PathBuf {
    if s == "~" {
        return dirs::home_dir().unwrap_or_default();
    }
    if let Some(rest) = s.strip_prefix("~/") {
        if let Some(home) = dirs::home_dir() {
            return home.join(rest);
        }
    }
    PathBuf::from(s)
}

pub fn age(secs: u64) -> String {
    match secs {
        0..=59 => format!("{secs}s"),
        60..=3599 => format!("{}m", secs / 60),
        3600..=86399 => format!("{}h", secs / 3600),
        _ => format!("{}d", secs / 86400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ages() {
        assert_eq!(age(14), "14s");
        assert_eq!(age(120), "2m");
        assert_eq!(age(3700), "1h");
        assert_eq!(age(3 * 86400), "3d");
    }

    #[test]
    fn the_closest_project_holds_a_folder_and_home_only_holds_itself() {
        let home = dirs::home_dir().unwrap();
        let mut st = State::default();
        let h = st.add_project(home.clone(), None);
        let code = st.add_project(PathBuf::from("/srv/code"), None);
        let api = st.add_project(PathBuf::from("/srv/code/api"), None);
        let id = |p: Option<&Project>| p.map(|p| p.id.clone());
        assert_eq!(
            id(st.project_holding(std::path::Path::new("/srv/code/api/src"))),
            Some(api)
        );
        assert_eq!(
            id(st.project_holding(std::path::Path::new("/srv/code/web"))),
            Some(code)
        );
        assert_eq!(id(st.project_holding(&home.join("sandbox"))), None);
        assert_eq!(id(st.project_holding(&home)), Some(h));
    }

    #[test]
    fn task_titles_come_from_the_first_line() {
        assert_eq!(
            Task::title_of("\n- [ ] Fix the rota export\nmore"),
            "Fix the rota export"
        );
        assert_eq!(Task::title_of("## Add dark mode"), "Add dark mode");
        assert_eq!(Task::title_of("   "), "task");
        let mut st = State::default();
        let id = st.add_task("p1", " do it ", 9);
        assert_eq!(st.tasks[0].attempts, 4);
        assert_eq!(st.task_mut(&id).unwrap().prompt, "do it");
    }

    #[test]
    fn moves_projects_within_bounds() {
        let mut st = State::default();
        let a = st.add_project("/x/a".into(), None);
        let b = st.add_project("/x/b".into(), None);
        st.add_project("/x/c".into(), None);
        let names = |st: &State| {
            st.projects
                .iter()
                .map(|p| p.name.clone())
                .collect::<Vec<_>>()
        };
        assert!(st.move_project(&a, 1));
        assert_eq!(names(&st), ["b", "a", "c"]);
        assert!(!st.move_project(&b, -1));
        assert!(st.move_project(&a, 5));
        assert_eq!(names(&st), ["b", "c", "a"]);
        assert!(!st.move_project("nope", 1));
    }

    #[test]
    fn add_project_dedupes_by_path() {
        let mut st = State::default();
        let a = st.add_project("/x/nova-api".into(), None);
        let b = st.add_project("/x/nova-api".into(), None);
        assert_eq!(a, b);
        assert_eq!(st.projects[0].name, "nova-api");
    }
}
