//! Files left by the old Cursor-only install: full copies or stubs in
//! `~/.cursor/skills`, the `~/.cursor/rules/engineering.mdc` stub, and the
//! vendored pack under the local data dir. aiw only reads them, except in
//! `aiw clean-legacy --yes`.

use crate::link;
use crate::pack::{self, Pack};
use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

/// Body line of the stubs older aiw versions wrote, e.g.
/// ``Read and follow [`C:/.../ai-workflows/prompts/commit.md`](...)``.
const STUB_MARK: &str = "Read and follow [`";
const STUB_PROMPTS: &str = "ai-workflows/prompts/";
/// Frontmatter and body of the `.mdc` stub every aiw version wrote.
const RULE_DESCRIPTION: &str = "description: Core engineering standards for AI assistants";
const RULE_MARK: &str = "Read and apply `";

#[derive(Debug, Clone)]
pub struct Finding {
    pub path: PathBuf,
    pub what: String,
    /// Written by aiw, safe for `clean-legacy --yes` to delete.
    pub removable: bool,
}

pub fn scan(homes: &crate::paths::Homes, pack: Option<&Pack>) -> Vec<Finding> {
    let mut findings = Vec::new();
    scan_cursor_skills(&homes.legacy_cursor_skills(), pack, &mut findings);
    scan_cursor_rule(&homes.legacy_cursor_rule(), &mut findings);
    let vendored = homes.legacy_pack();
    if pack::is_pack(&vendored) {
        findings.push(Finding {
            path: vendored,
            what: "pack copy vendored by the old aiw install".to_string(),
            removable: true,
        });
    }
    findings
}

pub fn delete(path: &Path) -> Result<()> {
    if path.is_dir() {
        fs::remove_dir_all(path)
    } else {
        fs::remove_file(path)
    }
    .with_context(|| format!("remove {}", path.display()))
}

fn scan_cursor_skills(dir: &Path, pack: Option<&Pack>, findings: &mut Vec<Finding>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut paths: Vec<PathBuf> = entries.flatten().map(|entry| entry.path()).collect();
    paths.sort();
    for path in paths {
        if link::target_of(&path).is_some() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let Ok(markdown) = fs::read_to_string(path.join("SKILL.md")) else {
            continue;
        };
        let source = pack
            .map(|pack| pack.skill_dir(name))
            .filter(|dir| dir.is_dir());
        let finding = if source
            .as_deref()
            .is_some_and(|source| link::same_tree(&path, source))
        {
            Some((
                "copy written by the old Cursor-only aiw install".to_string(),
                true,
            ))
        } else if let Some(target) = stub_target(&markdown, name) {
            Some((
                format!("old aiw stub pointing at {target}{}", missing(&target)),
                true,
            ))
        } else if source.is_some() {
            Some((
                "same name as a pack skill, not written by aiw; left alone".to_string(),
                false,
            ))
        } else {
            None
        };
        if let Some((what, removable)) = finding {
            findings.push(Finding {
                path,
                what,
                removable,
            });
        }
    }
}

fn scan_cursor_rule(path: &Path, findings: &mut Vec<Finding>) {
    let Ok(text) = fs::read_to_string(path) else {
        return;
    };
    if !text.starts_with("---") || !text.contains(RULE_DESCRIPTION) {
        return;
    }
    let Some(target) = text
        .split_once(RULE_MARK)
        .and_then(|(_, rest)| rest.split_once('`'))
        .map(|(target, _)| target.to_string())
    else {
        return;
    };
    findings.push(Finding {
        path: path.to_path_buf(),
        what: format!("old aiw .mdc stub pointing at {target}{}", missing(&target)),
        removable: true,
    });
}

fn stub_target(markdown: &str, name: &str) -> Option<String> {
    let declared = markdown
        .lines()
        .find_map(|line| line.strip_prefix("name:"))
        .map(|value| value.trim().trim_matches('"'))?;
    if declared != name {
        return None;
    }
    let (_, rest) = markdown.split_once(STUB_MARK)?;
    let (target, _) = rest.split_once("`]")?;
    target.contains(STUB_PROMPTS).then(|| target.to_string())
}

fn missing(target: &str) -> &'static str {
    if Path::new(target).exists() {
        ""
    } else {
        " (missing)"
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::{self, Homes};

    #[test]
    fn scan_finds_only_what_aiw_wrote() {
        let root = paths::scratch("legacy");
        let pack = pack::fixture(&root);
        let homes = Homes::under(&root.join("home"));
        let skills = homes.legacy_cursor_skills();

        pack::write_text(
            &skills.join("commit").join("SKILL.md"),
            "---\nname: commit\ndescription: x\n---\n\n# Commit\n\n\
             Read and follow [`C:/RuneInteractive/ai-workflows/prompts/commit.md`](C:/RuneInteractive/ai-workflows/prompts/commit.md).\n",
        )
        .unwrap();
        link::copy_dir(&pack.skill_dir("demo"), &skills.join("demo")).unwrap();
        pack::write_text(
            &skills.join("other").join("SKILL.md"),
            "---\nname: other\n---\nmine\n",
        )
        .unwrap();
        pack::write_text(
            &skills.join("unrelated").join("SKILL.md"),
            "---\nname: unrelated\n---\n",
        )
        .unwrap();
        pack::write_text(
            &homes.legacy_cursor_rule(),
            "---\ndescription: Core engineering standards for AI assistants\nalwaysApply: true\n---\n\n\
             Read and apply `C:/RuneInteractive/ai-workflows/rules/engineering.md` for the whole session,\n",
        )
        .unwrap();
        pack::write_text(
            &homes
                .legacy_pack()
                .join("skills")
                .join("x")
                .join("SKILL.md"),
            "x",
        )
        .unwrap();
        pack::write_text(
            &homes.legacy_pack().join("rules").join("engineering.md"),
            "x",
        )
        .unwrap();

        let findings = scan(&homes, Some(&pack));
        let summary: Vec<(String, bool)> = findings
            .iter()
            .map(|finding| (homes.show(&finding.path), finding.removable))
            .collect();
        assert_eq!(
            summary,
            [
                ("~/.cursor/skills/commit".to_string(), true),
                ("~/.cursor/skills/demo".to_string(), true),
                ("~/.cursor/skills/other".to_string(), false),
                ("~/.cursor/rules/engineering.mdc".to_string(), true),
                ("~/data/aiw/pack".to_string(), true),
            ]
        );
        assert!(
            findings[0].what.contains("(missing)"),
            "{}",
            findings[0].what
        );
        assert!(
            findings[3].what.contains("RuneInteractive"),
            "{}",
            findings[3].what
        );

        for finding in findings.iter().filter(|finding| finding.removable) {
            delete(&finding.path).unwrap();
        }
        assert!(skills.join("other").is_dir());
        assert!(skills.join("unrelated").is_dir());
        assert!(
            scan(&homes, Some(&pack))
                .iter()
                .all(|finding| !finding.removable)
        );
    }
}
