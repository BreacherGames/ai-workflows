use crate::link;
use crate::pack::{self, Pack, Skill};
use crate::paths::{self, COPY_MARKER};
use anyhow::{Context, Result};
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Link,
    Copy,
}

impl Mode {
    pub(crate) fn from_flag(copy: bool) -> Self {
        if copy { Self::Copy } else { Self::Link }
    }
}

pub(crate) enum Placed {
    Linked(link::Kind),
    Kept,
    Copied,
    Conflict(String),
}

impl Placed {
    pub(crate) fn describe(&self) -> String {
        match self {
            Self::Linked(kind) => format!("linked ({})", kind.label()),
            Self::Kept => "already linked".to_string(),
            Self::Copied => "copied".to_string(),
            Self::Conflict(why) => format!("skipped: {why}"),
        }
    }

    pub(crate) fn is_conflict(&self) -> bool {
        matches!(self, Self::Conflict(_))
    }
}

/// Only replaces what aiw itself put there.
pub(crate) fn place(target: &Path, dest: &Path, pack: &Pack, mode: Mode) -> Result<Placed> {
    if let Some(current) = link::target_of(dest) {
        if !paths::same(&current, target) {
            return Ok(Placed::Conflict(format!(
                "links to {}",
                paths::posix(&current)
            )));
        }
        if mode == Mode::Link {
            return Ok(Placed::Kept);
        }
        link::remove_link(dest)?;
    } else if fs::symlink_metadata(dest).is_ok() {
        if !owned_copy(dest, pack) && !link::same_tree(dest, target) {
            return Ok(Placed::Conflict(
                "exists and was not written by aiw".to_string(),
            ));
        }
        fs::remove_dir_all(dest).with_context(|| format!("remove {}", dest.display()))?;
    }
    match mode {
        Mode::Link => {
            let kind = link::link_dir(target, dest).with_context(|| {
                format!(
                    "could not link {}. Rerun with --copy to copy instead \
                     (copies only refresh on aiw update)",
                    dest.display()
                )
            })?;
            Ok(Placed::Linked(kind))
        }
        Mode::Copy => {
            link::copy_dir(target, dest)?;
            pack::write_text(&dest.join(COPY_MARKER), &paths::posix(&pack.root))?;
            Ok(Placed::Copied)
        }
    }
}

pub(crate) fn owned_copy(dir: &Path, pack: &Pack) -> bool {
    link::target_of(dir).is_none()
        && fs::read_to_string(dir.join(COPY_MARKER))
            .is_ok_and(|text| paths::same(Path::new(text.trim()), &pack.root))
}

pub(crate) fn owned(path: &Path, within: &Path, pack: &Pack) -> bool {
    match link::target_of(path) {
        Some(target) => paths::inside(&target, within),
        None => owned_copy(path, pack),
    }
}

pub(crate) fn delete_owned(path: &Path) -> Result<()> {
    if link::target_of(path).is_some() {
        link::remove_link(path)
    } else {
        fs::remove_dir_all(path).with_context(|| format!("remove {}", path.display()))
    }
}

pub(crate) fn stale(dir: &Path, pack: &Pack, skills: &[Skill]) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let name = path
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or_default();
            !skills.iter().any(|skill| skill.name == name) && owned(path, &pack.skills_dir(), pack)
        })
        .collect();
    found.sort();
    found
}

pub(crate) fn prune(dir: &Path, pack: &Pack, skills: &[Skill]) -> Result<Vec<PathBuf>> {
    let found = stale(dir, pack, skills);
    for path in &found {
        delete_owned(path)?;
    }
    Ok(found)
}
