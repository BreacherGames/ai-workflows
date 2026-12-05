use crate::paths::{self, COPY_MARKER};
use anyhow::{Context, Result};
use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Symlink,
    /// Windows directory junction, used when symlinks need Developer Mode.
    #[cfg_attr(not(windows), allow(dead_code))]
    Junction,
}

impl Kind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Symlink => "symlink",
            Self::Junction => "junction",
        }
    }
}

pub fn link_dir(target: &Path, link: &Path) -> Result<Kind> {
    if let Some(parent) = link.parent() {
        fs::create_dir_all(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    create(target, link)
}

#[cfg(unix)]
fn create(target: &Path, link: &Path) -> Result<Kind> {
    std::os::unix::fs::symlink(target, link)
        .with_context(|| format!("symlink {} -> {}", link.display(), target.display()))?;
    Ok(Kind::Symlink)
}

#[cfg(windows)]
fn create(target: &Path, link: &Path) -> Result<Kind> {
    const ERROR_PRIVILEGE_NOT_HELD: i32 = 1314;
    match std::os::windows::fs::symlink_dir(target, link) {
        Ok(()) => Ok(Kind::Symlink),
        Err(err) if err.raw_os_error() == Some(ERROR_PRIVILEGE_NOT_HELD) => {
            junction(target, link)?;
            Ok(Kind::Junction)
        }
        Err(err) => {
            Err(err).with_context(|| format!("symlink {} -> {}", link.display(), target.display()))
        }
    }
}

#[cfg(windows)]
fn junction(target: &Path, link: &Path) -> Result<()> {
    use std::os::windows::process::CommandExt;
    let output = std::process::Command::new("cmd")
        .raw_arg(format!(
            "/S /C \"mklink /J \"{}\" \"{}\"\"",
            link.display(),
            target.display()
        ))
        .output()
        .context("run mklink /J")?;
    if !output.status.success() || target_of(link).is_none() {
        anyhow::bail!(
            "mklink /J {} failed: {}{}",
            link.display(),
            String::from_utf8_lossy(&output.stdout).trim(),
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
    Ok(())
}

/// Where a symlink or junction points, made absolute. None for anything else.
pub fn target_of(path: &Path) -> Option<PathBuf> {
    let meta = fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_symlink() {
        return None;
    }
    let target = fs::read_link(path).ok()?;
    let target = if target.is_absolute() {
        target
    } else {
        path.parent()?.join(target)
    };
    Some(paths::plain(&target))
}

/// Remove a link without touching what it points at.
pub fn remove_link(path: &Path) -> Result<()> {
    unlink(path).with_context(|| format!("remove link {}", path.display()))
}

#[cfg(windows)]
fn unlink(path: &Path) -> io::Result<()> {
    use std::os::windows::fs::FileTypeExt;
    if fs::symlink_metadata(path)?.file_type().is_symlink_dir() {
        fs::remove_dir(path)
    } else {
        fs::remove_file(path)
    }
}

#[cfg(unix)]
fn unlink(path: &Path) -> io::Result<()> {
    fs::remove_file(path)
}

pub fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to).with_context(|| format!("create {}", to.display()))?;
    for entry in fs::read_dir(from).with_context(|| format!("read {}", from.display()))? {
        let entry = entry?;
        let dest = to.join(entry.file_name());
        if entry.path().is_dir() {
            copy_dir(&entry.path(), &dest)?;
        } else {
            fs::copy(entry.path(), &dest)
                .with_context(|| format!("copy {}", entry.path().display()))?;
        }
    }
    Ok(())
}

/// Same files with the same bytes, ignoring the `--copy` marker.
pub fn same_tree(left: &Path, right: &Path) -> bool {
    compare(left, right).unwrap_or(false)
}

fn compare(left: &Path, right: &Path) -> io::Result<bool> {
    let left_entries = listing(left)?;
    let right_entries = listing(right)?;
    if left_entries != right_entries {
        return Ok(false);
    }
    for (name, is_dir) in &left_entries {
        let (left_path, right_path) = (left.join(name), right.join(name));
        let equal = if *is_dir {
            compare(&left_path, &right_path)?
        } else {
            fs::read(&left_path)? == fs::read(&right_path)?
        };
        if !equal {
            return Ok(false);
        }
    }
    Ok(true)
}

fn listing(dir: &Path) -> io::Result<Vec<(OsString, bool)>> {
    let mut entries = Vec::new();
    for entry in fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_name() == COPY_MARKER {
            continue;
        }
        entries.push((entry.file_name(), entry.path().is_dir()));
    }
    entries.sort();
    Ok(entries)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_points_at_target_and_removal_keeps_it() {
        let root = paths::scratch("link");
        let target = root.join("target");
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("SKILL.md"), "body\n").unwrap();
        let link = root.join("links").join("demo");

        link_dir(&target, &link).unwrap();
        let resolved = target_of(&link).expect("is a link");
        assert!(paths::same(&resolved, &target));
        assert_eq!(fs::read_to_string(link.join("SKILL.md")).unwrap(), "body\n");
        assert!(target_of(&target).is_none());

        remove_link(&link).unwrap();
        assert!(fs::symlink_metadata(&link).is_err());
        assert!(target.join("SKILL.md").is_file());
    }

    #[test]
    fn same_tree_compares_bytes_and_ignores_marker() {
        let root = paths::scratch("same-tree");
        let (left, right) = (root.join("left"), root.join("right"));
        for dir in [&left, &right] {
            fs::create_dir_all(dir.join("sub")).unwrap();
            fs::write(dir.join("SKILL.md"), "a\n").unwrap();
            fs::write(dir.join("sub").join("x.md"), "x\n").unwrap();
        }
        fs::write(right.join(COPY_MARKER), "clone\n").unwrap();
        assert!(same_tree(&left, &right));
        fs::write(right.join("sub").join("x.md"), "changed\n").unwrap();
        assert!(!same_tree(&left, &right));
        assert!(!same_tree(&left, &root.join("missing")));
    }
}
