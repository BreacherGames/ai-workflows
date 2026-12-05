use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

pub const RULE_FILE: &str = "engineering.md";
/// Folder aiw links under `~/.claude/rules/`, pointing at `<clone>/rules`.
pub const CLAUDE_RULES_LINK: &str = "ai-workflows";
/// Written inside folders that `--copy` created, holding the clone path.
pub const COPY_MARKER: &str = ".aiw-copy";
const LEGACY_CURSOR_RULE: &str = "engineering.mdc";

#[derive(Debug, Clone)]
pub struct Homes {
    pub home: PathBuf,
    pub grok: PathBuf,
    pub agents: PathBuf,
    pub claude: PathBuf,
    pub cursor: PathBuf,
    pub codex: PathBuf,
    pub copilot: PathBuf,
    pub data: PathBuf,
}

impl Homes {
    pub fn detect() -> Result<Self> {
        let home = dirs::home_dir().context("could not resolve home directory")?;
        let data = dirs::data_local_dir()
            .context("could not resolve local data directory")?
            .join("aiw");
        Ok(Self {
            grok: env_dir("GROK_HOME").unwrap_or_else(|| home.join(".grok")),
            agents: home.join(".agents"),
            claude: env_dir("CLAUDE_CONFIG_DIR").unwrap_or_else(|| home.join(".claude")),
            cursor: home.join(".cursor"),
            codex: env_dir("CODEX_HOME").unwrap_or_else(|| home.join(".codex")),
            copilot: env_dir("COPILOT_HOME").unwrap_or_else(|| home.join(".copilot")),
            data,
            home,
        })
    }

    #[cfg(test)]
    pub fn under(root: &Path) -> Self {
        Self {
            home: root.to_path_buf(),
            grok: root.join(".grok"),
            agents: root.join(".agents"),
            claude: root.join(".claude"),
            cursor: root.join(".cursor"),
            codex: root.join(".codex"),
            copilot: root.join(".copilot"),
            data: root.join("data").join("aiw"),
        }
    }

    pub fn grok_config(&self) -> PathBuf {
        self.grok.join("config.toml")
    }

    pub fn agents_skills(&self) -> PathBuf {
        self.agents.join("skills")
    }

    pub fn claude_skills(&self) -> PathBuf {
        self.claude.join("skills")
    }

    pub fn claude_rules_link(&self) -> PathBuf {
        self.claude.join("rules").join(CLAUDE_RULES_LINK)
    }

    pub fn codex_rule(&self) -> PathBuf {
        self.codex.join("AGENTS.md")
    }

    pub fn copilot_rule(&self) -> PathBuf {
        self.copilot.join("copilot-instructions.md")
    }

    pub fn state_file(&self) -> PathBuf {
        self.data.join("clone")
    }

    pub fn legacy_cursor_skills(&self) -> PathBuf {
        self.cursor.join("skills")
    }

    pub fn legacy_cursor_rule(&self) -> PathBuf {
        self.cursor.join("rules").join(LEGACY_CURSOR_RULE)
    }

    pub fn legacy_pack(&self) -> PathBuf {
        self.data.join("pack")
    }

    /// Path for output: `~/...` under home, forward slashes.
    pub fn show(&self, path: &Path) -> String {
        match path.strip_prefix(&self.home) {
            Ok(rest) => format!("~/{}", posix(rest)),
            Err(_) => posix(path),
        }
    }
}

fn env_dir(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

pub fn posix(path: &Path) -> String {
    plain(path).to_string_lossy().replace('\\', "/")
}

/// Drop the Windows verbatim prefix (`\\?\C:\...`) that `canonicalize` adds.
pub fn plain(path: &Path) -> PathBuf {
    let text = path.to_string_lossy();
    match text.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with(r"UNC\") => PathBuf::from(rest),
        _ => path.to_path_buf(),
    }
}

/// Expand a leading `~/` the way Grok reads config paths.
pub fn expand(entry: &str, home: &Path) -> PathBuf {
    match entry.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(entry),
    }
}

pub fn same(left: &Path, right: &Path) -> bool {
    key(left) == key(right)
}

/// True when `path` is `root` or below it.
pub fn inside(path: &Path, root: &Path) -> bool {
    let path = key(path);
    let root = key(root);
    path == root || path.starts_with(&format!("{root}/"))
}

fn key(path: &Path) -> String {
    let text = posix(path);
    let text = text.trim_end_matches('/');
    if cfg!(windows) {
        text.to_lowercase()
    } else {
        text.to_string()
    }
}

#[cfg(test)]
pub fn scratch(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("aiw-test-{}-{name}", std::process::id()));
    if dir.exists() {
        std::fs::remove_dir_all(&dir).unwrap();
    }
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plain_drops_verbatim_prefix() {
        assert_eq!(plain(Path::new(r"\\?\C:\a\b")), PathBuf::from(r"C:\a\b"));
        assert_eq!(
            plain(Path::new(r"\\?\UNC\host\share")),
            PathBuf::from(r"\\?\UNC\host\share")
        );
    }

    #[test]
    fn same_ignores_separators_and_trailing_slash() {
        assert!(same(Path::new("/a/b/"), Path::new("/a/b")));
        assert!(same(Path::new(r"C:\a\b"), Path::new("C:/a/b")));
        assert!(!same(Path::new("/a/b"), Path::new("/a/bc")));
    }

    #[test]
    fn inside_matches_root_and_children_only() {
        assert!(inside(Path::new("/a/b/c"), Path::new("/a/b")));
        assert!(inside(Path::new("/a/b"), Path::new("/a/b")));
        assert!(!inside(Path::new("/a/bc"), Path::new("/a/b")));
    }

    #[test]
    fn expand_handles_tilde() {
        assert_eq!(
            expand("~/x/skills", Path::new("/home/u")),
            Path::new("/home/u").join("x/skills")
        );
        assert_eq!(
            expand("/opt/x", Path::new("/home/u")),
            PathBuf::from("/opt/x")
        );
    }

    #[test]
    fn show_shortens_home() {
        let homes = Homes::under(Path::new("/home/u"));
        assert_eq!(homes.show(&homes.agents_skills()), "~/.agents/skills");
        assert_eq!(homes.show(Path::new("/opt/x")), "/opt/x");
    }
}
