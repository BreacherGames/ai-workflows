use crate::paths::{self, Homes, RULE_FILE};
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct Skill {
    pub name: String,
    pub description: String,
}

struct Frontmatter {
    name: String,
    description: String,
}

/// The local ai-workflows clone. The only source AIs read from.
#[derive(Debug, Clone)]
pub struct Pack {
    pub root: PathBuf,
}

/// What a command looks for first when no `--path` is given.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Lookup {
    /// The clone aiw runs from or was built from, then the recorded one.
    Install,
    /// The recorded clone first.
    Installed,
}

impl Pack {
    pub fn open(root: &Path) -> Result<Self> {
        if !is_pack(root) {
            bail!(
                "{} is not an ai-workflows clone (needs skills/ and rules/{RULE_FILE})",
                paths::posix(root)
            );
        }
        let root = fs::canonicalize(root).with_context(|| format!("resolve {}", root.display()))?;
        Ok(Self {
            root: paths::plain(&root),
        })
    }

    pub fn skills_dir(&self) -> PathBuf {
        self.root.join("skills")
    }

    pub fn rules_dir(&self) -> PathBuf {
        self.root.join("rules")
    }

    pub fn skill_dir(&self, name: &str) -> PathBuf {
        self.skills_dir().join(name)
    }

    pub fn rule(&self) -> Result<String> {
        let path = self.rules_dir().join(RULE_FILE);
        fs::read_to_string(&path).with_context(|| format!("read {}", path.display()))
    }

    pub fn skills(&self) -> Result<Vec<Skill>> {
        let dir = self.skills_dir();
        let mut skills = Vec::new();
        for entry in fs::read_dir(&dir).with_context(|| format!("read {}", dir.display()))? {
            let entry = entry?;
            if !entry.file_type()?.is_dir() {
                continue;
            }
            let name = entry
                .file_name()
                .to_str()
                .context("invalid skill directory name")?
                .to_string();
            let relative = format!("{name}/SKILL.md");
            let markdown = fs::read_to_string(entry.path().join("SKILL.md"))
                .with_context(|| format!("missing skills/{relative}"))?;
            let frontmatter = parse_frontmatter(&markdown)
                .with_context(|| format!("parse frontmatter in skills/{relative}"))?;
            if frontmatter.name != name {
                bail!(
                    "skill folder {name} does not match frontmatter name {}",
                    frontmatter.name
                );
            }
            skills.push(Skill {
                name,
                description: collapse_whitespace(&frontmatter.description),
            });
        }
        skills.sort_by(|left, right| left.name.cmp(&right.name));
        if skills.is_empty() {
            bail!("no skills found in {}", paths::posix(&dir));
        }
        Ok(skills)
    }
}

pub fn is_pack(dir: &Path) -> bool {
    dir.join("skills").is_dir() && dir.join("rules").join(RULE_FILE).is_file()
}

pub fn resolve(explicit: Option<&Path>, homes: &Homes, lookup: Lookup) -> Result<Pack> {
    if let Some(path) = explicit {
        return Pack::open(path);
    }
    let recorded = recorded(homes);
    let mut candidates: Vec<PathBuf> = Vec::new();
    if lookup == Lookup::Installed {
        candidates.extend(recorded.clone());
    }
    if let Ok(exe) = std::env::current_exe() {
        candidates.extend(exe.ancestors().skip(1).map(Path::to_path_buf));
    }
    candidates.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")));
    if lookup == Lookup::Install {
        candidates.extend(recorded);
    }
    match candidates.iter().find(|dir| is_pack(dir)) {
        Some(dir) => Pack::open(dir),
        None => bail!(
            "could not find the ai-workflows clone (a folder with skills/ and rules/{RULE_FILE}).\n\
             Run aiw from the clone, or pass --path <clone>"
        ),
    }
}

pub fn recorded(homes: &Homes) -> Option<PathBuf> {
    let text = fs::read_to_string(homes.state_file()).ok()?;
    let text = text.trim();
    (!text.is_empty()).then(|| PathBuf::from(text))
}

pub fn record(homes: &Homes, pack: &Pack) -> Result<()> {
    write_text(&homes.state_file(), &paths::posix(&pack.root))
}

/// Drop the recorded clone if it is `pack`. Returns true when something was removed.
pub fn forget(homes: &Homes, pack: &Pack) -> Result<bool> {
    let Some(recorded) = recorded(homes) else {
        return Ok(false);
    };
    if !paths::same(&recorded, &pack.root) {
        return Ok(false);
    }
    fs::remove_file(homes.state_file())?;
    if homes.data.is_dir() && fs::read_dir(&homes.data)?.next().is_none() {
        fs::remove_dir(&homes.data)?;
    }
    Ok(true)
}

pub fn write_text(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let body = if text.ends_with('\n') {
        text.to_string()
    } else {
        format!("{text}\n")
    };
    fs::write(path, body).with_context(|| format!("write {}", path.display()))
}

fn parse_frontmatter(markdown: &str) -> Result<Frontmatter> {
    let rest = markdown
        .strip_prefix("---\n")
        .or_else(|| markdown.strip_prefix("---\r\n"))
        .context("SKILL.md must start with YAML frontmatter")?;
    let end = rest
        .find("\n---\n")
        .or_else(|| rest.find("\n---\r\n"))
        .context("SKILL.md frontmatter is not closed")?;
    parse_frontmatter_yaml(&rest[..end])
}

fn parse_frontmatter_yaml(yaml: &str) -> Result<Frontmatter> {
    let mut name = None;
    let mut description_lines = Vec::new();
    let mut in_description = false;

    for line in yaml.lines() {
        if let Some(value) = line.strip_prefix("name:") {
            name = Some(value.trim().trim_matches('"').to_string());
            in_description = false;
            continue;
        }
        if let Some(rest) = line.strip_prefix("description:") {
            let rest = rest.trim();
            if rest == ">-" || rest == "|" || rest.is_empty() {
                in_description = true;
            } else {
                description_lines.push(rest.trim_matches('"').to_string());
                in_description = false;
            }
            continue;
        }
        if line.starts_with("disable-model-invocation:") {
            in_description = false;
            continue;
        }
        if in_description {
            description_lines.push(line.trim().to_string());
        }
    }

    Ok(Frontmatter {
        name: name.context("frontmatter missing name")?,
        description: description_lines.join(" "),
    })
}

fn collapse_whitespace(value: &str) -> String {
    value.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A two-skill clone under `root/clone`, for tests.
#[cfg(test)]
pub fn fixture(root: &Path) -> Pack {
    let clone = root.join("clone");
    for name in ["demo", "other"] {
        write_text(
            &clone.join("skills").join(name).join("SKILL.md"),
            &format!("---\nname: {name}\ndescription: The {name} skill.\n---\n\n# {name}\n"),
        )
        .unwrap();
    }
    write_text(
        &clone.join("rules").join(RULE_FILE),
        "# Engineering standards\n",
    )
    .unwrap();
    Pack::open(&clone).unwrap()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo() -> Pack {
        Pack::open(Path::new(env!("CARGO_MANIFEST_DIR"))).expect("repo is a pack")
    }

    #[test]
    fn skills_are_valid() {
        let pack = repo();
        let loaded = pack.skills().expect("skills");
        assert!(!loaded.is_empty());
        let mut names = Vec::new();
        for skill in &loaded {
            assert!(!skill.description.is_empty(), "{}", skill.name);
            let markdown =
                fs::read_to_string(pack.skill_dir(&skill.name).join("SKILL.md")).unwrap();
            let auto = skill.name == "verification-before-completion";
            assert_eq!(
                markdown.contains("disable-model-invocation: true"),
                !auto,
                "{}",
                skill.name
            );
            assert!(
                !names.contains(&skill.name),
                "duplicate skill {}",
                skill.name
            );
            names.push(skill.name.clone());
        }
        for required in ["commit", "implement", "open-pr", "start-branch"] {
            assert!(
                names.iter().any(|name| name == required),
                "missing skill {required}"
            );
        }
    }

    #[test]
    fn engineering_rule_exists() {
        let rule = repo().rule().unwrap();
        assert!(rule.contains("Daily loop"));
        assert!(rule.contains("Conventional Commits"));
    }

    #[test]
    fn skills_have_no_machine_paths() {
        let pack = repo();
        for skill in pack.skills().unwrap() {
            let markdown =
                fs::read_to_string(pack.skill_dir(&skill.name).join("SKILL.md")).unwrap();
            for needle in ["C:/", "C:\\", "/Users/", "/home/"] {
                assert!(
                    !markdown.contains(needle),
                    "{} contains {needle}",
                    skill.name
                );
            }
        }
    }

    #[test]
    fn open_rejects_a_folder_without_the_pack() {
        let root = paths::scratch("pack-open");
        assert!(Pack::open(&root).is_err());
        let pack = fixture(&root);
        assert_eq!(
            pack.skills()
                .unwrap()
                .iter()
                .map(|skill| skill.name.as_str())
                .collect::<Vec<_>>(),
            ["demo", "other"]
        );
    }

    #[test]
    fn resolve_prefers_explicit_path() {
        let root = paths::scratch("pack-resolve");
        let pack = fixture(&root);
        let homes = Homes::under(&root.join("home"));
        let found = resolve(Some(&pack.root), &homes, Lookup::Installed).unwrap();
        assert!(paths::same(&found.root, &pack.root));
        assert!(resolve(Some(&root.join("nope")), &homes, Lookup::Installed).is_err());
    }

    #[test]
    fn record_and_forget_round_trip() {
        let root = paths::scratch("pack-record");
        let pack = fixture(&root);
        let homes = Homes::under(&root.join("home"));
        record(&homes, &pack).unwrap();
        assert!(paths::same(&recorded(&homes).unwrap(), &pack.root));
        let found = resolve(None, &homes, Lookup::Installed).unwrap();
        assert!(paths::same(&found.root, &pack.root));
        assert!(forget(&homes, &pack).unwrap());
        assert!(recorded(&homes).is_none());
        assert!(!homes.data.exists());
    }

    #[test]
    fn parse_frontmatter_folded_description() {
        let markdown = "---\n\
name: demo\n\
description: >-\n\
  First line.\n\
  Second line.\n\
disable-model-invocation: true\n\
---\n\n# Demo\n";
        let fm = parse_frontmatter(markdown).unwrap();
        assert_eq!(fm.name, "demo");
        assert_eq!(
            collapse_whitespace(&fm.description),
            "First line. Second line."
        );
    }

    #[test]
    fn parse_frontmatter_rejects_missing_name() {
        assert!(parse_frontmatter("---\ndescription: only\n---\n\n# x\n").is_err());
    }
}
