//! Grok Build reads extra skill and rule folders from `~/.grok/config.toml`:
//! `[skills] paths` (walked for `SKILL.md`) and `[paths] extra_rule_dirs`
//! (every `*.md` directly inside; absolute or `~/` entries only).

use crate::pack::Pack;
use crate::paths;
use anyhow::{Context, Result, bail};
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use toml_edit::{Array, DocumentMut, Item, Value};

type Slot = (&'static str, &'static str);

const SKILLS: Slot = ("skills", "paths");
const RULES: Slot = ("paths", "extra_rule_dirs");

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Status {
    pub skills: bool,
    pub rules: bool,
}

/// The config entry aiw writes for `dir`: absolute, forward slashes.
pub fn entry(dir: &Path) -> String {
    paths::posix(dir)
}

pub fn status(config: &Path, pack: &Pack, home: &Path) -> Result<Status> {
    let doc = load(config)?;
    Ok(Status {
        skills: contains(&doc, SKILLS, &pack.skills_dir(), home)?,
        rules: contains(&doc, RULES, &pack.rules_dir(), home)?,
    })
}

/// Add the clone to the config, keeping every other setting. Returns true if the file changed.
pub fn wire(config: &Path, pack: &Pack, home: &Path) -> Result<bool> {
    let mut doc = load(config)?;
    let mut changed = add(&mut doc, SKILLS, &pack.skills_dir(), home)?;
    changed |= add(&mut doc, RULES, &pack.rules_dir(), home)?;
    if changed {
        save(config, &doc)?;
    }
    Ok(changed)
}

/// Remove the clone's entries only. Returns true if the file changed.
pub fn unwire(config: &Path, pack: &Pack, home: &Path) -> Result<bool> {
    if !config.is_file() {
        return Ok(false);
    }
    let mut doc = load(config)?;
    let mut changed = remove(&mut doc, SKILLS, &pack.skills_dir(), home)?;
    changed |= remove(&mut doc, RULES, &pack.rules_dir(), home)?;
    if changed {
        save(config, &doc)?;
    }
    Ok(changed)
}

fn load(config: &Path) -> Result<DocumentMut> {
    match fs::read_to_string(config) {
        Ok(text) => text
            .parse::<DocumentMut>()
            .with_context(|| format!("parse {}", config.display())),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(DocumentMut::new()),
        Err(err) => Err(err).with_context(|| format!("read {}", config.display())),
    }
}

fn save(config: &Path, doc: &DocumentMut) -> Result<()> {
    if let Some(parent) = config.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(config, doc.to_string()).with_context(|| format!("write {}", config.display()))
}

fn array(doc: &DocumentMut, (table, key): Slot) -> Result<Option<&Array>> {
    let Some(item) = doc.get(table) else {
        return Ok(None);
    };
    let Some(table_like) = item.as_table_like() else {
        bail!("`{table}` in config.toml is not a table; fix it by hand");
    };
    match table_like.get(key) {
        None => Ok(None),
        Some(item) => item.as_array().map(Some).with_context(|| {
            format!("`{table}.{key}` in config.toml is not an array; fix it by hand")
        }),
    }
}

fn contains(doc: &DocumentMut, slot: Slot, dir: &Path, home: &Path) -> Result<bool> {
    Ok(
        array(doc, slot)?
            .is_some_and(|values| values.iter().any(|value| matches(value, dir, home))),
    )
}

fn matches(value: &Value, dir: &Path, home: &Path) -> bool {
    value
        .as_str()
        .is_some_and(|text| paths::same(&paths::expand(text, home), dir))
}

fn add(doc: &mut DocumentMut, slot: Slot, dir: &Path, home: &Path) -> Result<bool> {
    if contains(doc, slot, dir, home)? {
        return Ok(false);
    }
    let (table, key) = slot;
    let table_like = doc
        .entry(table)
        .or_insert(toml_edit::table())
        .as_table_like_mut()
        .with_context(|| format!("`{table}` in config.toml is not a table; fix it by hand"))?;
    let values = table_like
        .entry(key)
        .or_insert(Item::Value(Array::new().into()))
        .as_array_mut()
        .with_context(|| {
            format!("`{table}.{key}` in config.toml is not an array; fix it by hand")
        })?;
    values.push(entry(dir));
    Ok(true)
}

fn remove(doc: &mut DocumentMut, slot: Slot, dir: &Path, home: &Path) -> Result<bool> {
    if !contains(doc, slot, dir, home)? {
        return Ok(false);
    }
    let (table, key) = slot;
    let Some(table_like) = doc.get_mut(table).and_then(Item::as_table_like_mut) else {
        return Ok(false);
    };
    let Some(values) = table_like.get_mut(key).and_then(Item::as_array_mut) else {
        return Ok(false);
    };
    values.retain(|value| !matches(value, dir, home));
    if values.is_empty() {
        table_like.remove(key);
    }
    let table_empty = table_like.is_empty();
    if table_empty {
        doc.remove(table);
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack;

    const EXISTING: &str = "# my settings\n\
[cli]\n\
installer = \"npm\" # keep me\n\
\n\
[[marketplace.sources]]\n\
name = \"xAI Official\"\n\
\n\
[skills]\n\
paths = [\"~/team-skills\"]\n";

    #[test]
    fn wire_keeps_other_settings_and_is_idempotent() {
        let root = paths::scratch("grok-wire");
        let pack = pack::fixture(&root);
        let home = root.join("home");
        let config = home.join(".grok").join("config.toml");
        pack::write_text(&config, EXISTING).unwrap();

        assert!(wire(&config, &pack, &home).unwrap());
        let text = fs::read_to_string(&config).unwrap();
        for kept in [
            "# my settings",
            "installer = \"npm\" # keep me",
            "[[marketplace.sources]]",
            "\"~/team-skills\"",
        ] {
            assert!(text.contains(kept), "lost {kept}:\n{text}");
        }
        assert!(text.contains(&entry(&pack.skills_dir())), "{text}");
        assert!(text.contains("extra_rule_dirs"), "{text}");
        assert_eq!(
            status(&config, &pack, &home).unwrap(),
            Status {
                skills: true,
                rules: true
            }
        );

        assert!(!wire(&config, &pack, &home).unwrap());
        assert_eq!(fs::read_to_string(&config).unwrap(), text);

        assert!(unwire(&config, &pack, &home).unwrap());
        let text = fs::read_to_string(&config).unwrap();
        assert!(text.contains("\"~/team-skills\""), "{text}");
        assert!(!text.contains("extra_rule_dirs"), "{text}");
        assert_eq!(
            status(&config, &pack, &home).unwrap(),
            Status {
                skills: false,
                rules: false
            }
        );
    }

    #[test]
    fn wire_creates_a_missing_config() {
        let root = paths::scratch("grok-new");
        let pack = pack::fixture(&root);
        let config = root.join("home").join(".grok").join("config.toml");
        assert!(wire(&config, &pack, &root).unwrap());
        assert!(status(&config, &pack, &root).unwrap().skills);
        assert!(unwire(&config, &pack, &root).unwrap());
        assert_eq!(fs::read_to_string(&config).unwrap().trim(), "");
    }

    #[test]
    fn wire_refuses_a_non_array_value() {
        let root = paths::scratch("grok-bad");
        let pack = pack::fixture(&root);
        let config = root.join("config.toml");
        pack::write_text(&config, "[skills]\npaths = \"oops\"\n").unwrap();
        assert!(wire(&config, &pack, &root).is_err());
        assert_eq!(
            fs::read_to_string(&config).unwrap(),
            "[skills]\npaths = \"oops\"\n"
        );
    }

    #[test]
    fn tilde_entries_count_as_wired() {
        let root = paths::scratch("grok-tilde");
        let pack = pack::fixture(&root);
        let config = root.join("config.toml");
        pack::write_text(
            &config,
            "[skills]\npaths = [\"~/clone/skills\"]\n\n[paths]\nextra_rule_dirs = [\"~/clone/rules\"]\n",
        )
        .unwrap();
        let home = pack.root.parent().unwrap();
        assert!(!wire(&config, &pack, home).unwrap());
    }
}
