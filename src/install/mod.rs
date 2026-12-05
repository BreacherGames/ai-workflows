mod doctor;
mod place;

use crate::agent::Agent;
use crate::pack::{self, Lookup, Pack, Skill};
use crate::paths::{self, Homes};
use crate::{grok, legacy, link};
use anyhow::{Context, Result, bail};
use place::{Mode, Placed};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

pub fn list(path: Option<&Path>) -> Result<()> {
    let homes = Homes::detect()?;
    let pack = pack::resolve(path, &homes, Lookup::Installed)?;
    let skills = pack.skills()?;
    println!("clone {}", paths::posix(&pack.root));
    println!("skills {}", skills.len());
    for skill in &skills {
        println!("{} - {}", skill.name, skill.description);
    }
    Ok(())
}

pub fn rule(path: Option<&Path>) -> Result<()> {
    let homes = Homes::detect()?;
    let pack = pack::resolve(path, &homes, Lookup::Installed)?;
    print!("{}", pack.rule()?);
    Ok(())
}

pub fn install(path: Option<&Path>, agents: &[Agent], copy: bool) -> Result<()> {
    let homes = Homes::detect()?;
    let pack = pack::resolve(path, &homes, Lookup::Install)?;
    run_install(&homes, &pack, agents, Mode::from_flag(copy))
}

pub fn update(path: Option<&Path>, agents: &[Agent], copy: bool) -> Result<()> {
    let homes = Homes::detect()?;
    let pack = pack::resolve(path, &homes, Lookup::Installed)?;
    git_pull(&pack)?;
    run_install(&homes, &pack, agents, Mode::from_flag(copy))
}

pub fn remove(path: Option<&Path>, agents: &[Agent]) -> Result<()> {
    let homes = Homes::detect()?;
    let pack = pack::resolve(path, &homes, Lookup::Installed)?;
    println!("clone {}", paths::posix(&pack.root));
    let selected = if agents.is_empty() {
        Agent::ALL.to_vec()
    } else {
        requested(agents)
    };
    unwire(&homes, &pack, &selected)?;
    if agents.is_empty() && pack::forget(&homes, &pack)? {
        println!("forgot recorded clone");
    }
    println!("done.");
    Ok(())
}

pub fn doctor(path: Option<&Path>) -> Result<()> {
    let homes = Homes::detect()?;
    let pack = pack::resolve(path, &homes, Lookup::Installed)?;
    let report = doctor::diagnose(&homes, &pack)?;
    for line in &report.lines {
        println!("{line}");
    }
    if report.problems > 0 {
        bail!("doctor found {} problem(s)", report.problems);
    }
    if !report.wired {
        println!("nothing wired yet: run aiw install");
    }
    Ok(())
}

pub fn clean_legacy(path: Option<&Path>, delete: bool) -> Result<()> {
    let homes = Homes::detect()?;
    let pack = match path {
        Some(path) => Some(Pack::open(path)?),
        None => pack::resolve(None, &homes, Lookup::Installed).ok(),
    };
    let findings = legacy::scan(&homes, pack.as_ref());
    if findings.is_empty() {
        println!("no legacy aiw files found");
        return Ok(());
    }
    for finding in &findings {
        let action = if finding.removable { "remove" } else { "keep" };
        println!("{action} {} - {}", homes.show(&finding.path), finding.what);
    }
    if !delete {
        println!("dry run. rerun with --yes to delete the paths marked remove.");
        return Ok(());
    }
    for finding in findings.iter().filter(|finding| finding.removable) {
        legacy::delete(&finding.path)?;
        println!("removed {}", homes.show(&finding.path));
    }
    Ok(())
}

fn run_install(homes: &Homes, pack: &Pack, agents: &[Agent], mode: Mode) -> Result<()> {
    let skills = pack.skills()?;
    println!("clone {}", paths::posix(&pack.root));
    let mut conflicts = 0;
    for agent in select(homes, agents) {
        conflicts += wire(homes, pack, &skills, agent, mode)?;
    }
    pack::record(homes, pack)?;
    for line in doctor::manual_rule_notes(homes, pack)? {
        println!("{line}");
    }
    if conflicts > 0 {
        bail!(
            "{conflicts} path(s) left untouched because aiw did not create them. \
             Move them away, then run aiw install again"
        );
    }
    println!("done. restart your AI tools to load skills and rules.");
    Ok(())
}

fn requested(agents: &[Agent]) -> Vec<Agent> {
    Agent::ALL
        .into_iter()
        .filter(|agent| agents.contains(agent))
        .collect()
}

/// Explicit `--agent` wins. Otherwise `~/.agents/skills` always, Grok and
/// Claude Code only when their home folder exists.
fn select(homes: &Homes, agents: &[Agent]) -> Vec<Agent> {
    if !agents.is_empty() {
        return requested(agents);
    }
    let mut selected = Vec::new();
    for agent in Agent::ALL {
        let home = match agent {
            Agent::Grok => Some(&homes.grok),
            Agent::Claude => Some(&homes.claude),
            Agent::Agents => None,
        };
        match home {
            Some(dir) if !dir.is_dir() => println!(
                "skip {} ({} not found; use --agent {} to wire it anyway)",
                agent.name(),
                homes.show(dir),
                agent.name()
            ),
            _ => selected.push(agent),
        }
    }
    selected
}

fn wire(homes: &Homes, pack: &Pack, skills: &[Skill], agent: Agent, mode: Mode) -> Result<usize> {
    match agent {
        Agent::Grok => {
            let config = homes.grok_config();
            let changed = grok::wire(&config, pack, &homes.home)?;
            println!(
                "grok {} {}",
                homes.show(&config),
                if changed { "updated" } else { "already wired" }
            );
            println!("  [skills] paths has {}", grok::entry(&pack.skills_dir()));
            println!(
                "  [paths] extra_rule_dirs has {}",
                grok::entry(&pack.rules_dir())
            );
            Ok(0)
        }
        Agent::Agents => wire_skills("agents", &homes.agents_skills(), homes, pack, skills, mode),
        Agent::Claude => {
            let conflicts =
                wire_skills("claude", &homes.claude_skills(), homes, pack, skills, mode)?;
            let dest = homes.claude_rules_link();
            let placed = place::place(&pack.rules_dir(), &dest, pack, mode)?;
            println!("claude rule {} {}", homes.show(&dest), placed.describe());
            Ok(conflicts + usize::from(placed.is_conflict()))
        }
    }
}

fn wire_skills(
    label: &str,
    dir: &Path,
    homes: &Homes,
    pack: &Pack,
    skills: &[Skill],
    mode: Mode,
) -> Result<usize> {
    fs::create_dir_all(dir).with_context(|| format!("create {}", dir.display()))?;
    for stale in place::prune(dir, pack, skills)? {
        println!(
            "  removed {} (skill no longer in the clone)",
            homes.show(&stale)
        );
    }
    let mut conflicts = 0;
    let mut placed_count = 0;
    let mut junctions = false;
    for skill in skills {
        let dest = dir.join(&skill.name);
        let placed = place::place(&pack.skill_dir(&skill.name), &dest, pack, mode)?;
        match placed {
            Placed::Conflict(_) => {
                conflicts += 1;
                println!("  {} {}", homes.show(&dest), placed.describe());
            }
            Placed::Linked(link::Kind::Junction) => {
                junctions = true;
                placed_count += 1;
            }
            _ => placed_count += 1,
        }
    }
    let how = match mode {
        Mode::Link => "linked",
        Mode::Copy => "copied",
    };
    println!(
        "{label} {} {placed_count}/{} skills {how}",
        homes.show(dir),
        skills.len()
    );
    if junctions {
        println!(
            "  Windows refused symlinks (Developer Mode is off), so aiw used directory junctions"
        );
    }
    Ok(conflicts)
}

fn unwire(homes: &Homes, pack: &Pack, agents: &[Agent]) -> Result<()> {
    for agent in agents {
        match agent {
            Agent::Grok => {
                let config = homes.grok_config();
                if grok::unwire(&config, pack, &homes.home)? {
                    println!("grok {} unwired", homes.show(&config));
                }
            }
            Agent::Agents => unwire_skills(&homes.agents_skills(), homes, pack)?,
            Agent::Claude => {
                unwire_skills(&homes.claude_skills(), homes, pack)?;
                let dest = homes.claude_rules_link();
                if place::owned(&dest, &pack.rules_dir(), pack) {
                    place::delete_owned(&dest)?;
                    println!("removed {}", homes.show(&dest));
                }
            }
        }
    }
    Ok(())
}

fn unwire_skills(dir: &Path, homes: &Homes, pack: &Pack) -> Result<()> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Ok(());
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| place::owned(path, &pack.skills_dir(), pack))
        .collect();
    found.sort();
    for path in found {
        place::delete_owned(&path)?;
        println!("removed {}", homes.show(&path));
    }
    Ok(())
}

fn git_pull(pack: &Pack) -> Result<()> {
    println!("running git pull --ff-only in {}", paths::posix(&pack.root));
    let status = Command::new("git")
        .arg("-C")
        .arg(&pack.root)
        .args(["pull", "--ff-only"])
        .status()
        .context("failed to run git. Install git so it is on PATH")?;
    if !status.success() {
        bail!("git pull --ff-only failed with {status}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::COPY_MARKER;

    fn fixture(name: &str) -> (Homes, Pack) {
        let root = paths::scratch(name);
        let pack = pack::fixture(&root);
        (Homes::under(&root.join("home")), pack)
    }

    #[test]
    fn install_wires_every_tool_and_doctor_agrees() {
        let (homes, pack) = fixture("install");
        run_install(&homes, &pack, &Agent::ALL, Mode::Link).unwrap();

        let report = doctor::diagnose(&homes, &pack).unwrap();
        assert_eq!(report.problems, 0, "{:#?}", report.lines);
        assert!(report.wired);
        let target = link::target_of(&homes.agents_skills().join("demo")).expect("link");
        assert!(paths::same(&target, &pack.skill_dir("demo")));
        let rule = link::target_of(&homes.claude_rules_link()).expect("rule link");
        assert!(paths::same(&rule, &pack.rules_dir()));
        assert!(
            grok::status(&homes.grok_config(), &pack, &homes.home)
                .unwrap()
                .skills
        );
        assert!(paths::same(&pack::recorded(&homes).unwrap(), &pack.root));

        run_install(&homes, &pack, &Agent::ALL, Mode::Link).unwrap();
        assert_eq!(doctor::diagnose(&homes, &pack).unwrap().problems, 0);

        unwire(&homes, &pack, &Agent::ALL).unwrap();
        for dir in [homes.agents_skills(), homes.claude_skills()] {
            assert_eq!(fs::read_dir(&dir).unwrap().count(), 0, "{}", dir.display());
        }
        assert!(fs::symlink_metadata(homes.claude_rules_link()).is_err());
        assert!(pack.skill_dir("demo").join("SKILL.md").is_file());
        assert!(pack.rules_dir().join(paths::RULE_FILE).is_file());
        let report = doctor::diagnose(&homes, &pack).unwrap();
        assert!(!report.wired, "{:#?}", report.lines);
        assert_eq!(report.problems, 0, "{:#?}", report.lines);
    }

    #[test]
    fn doctor_flags_partial_wiring() {
        let (homes, pack) = fixture("partial");
        run_install(&homes, &pack, &[Agent::Agents], Mode::Link).unwrap();
        link::remove_link(&homes.agents_skills().join("demo")).unwrap();
        pack::write_text(
            &homes.grok_config(),
            &format!(
                "[skills]\npaths = [\"{}\"]\n",
                grok::entry(&pack.skills_dir())
            ),
        )
        .unwrap();
        let report = doctor::diagnose(&homes, &pack).unwrap();
        assert_eq!(report.problems, 2, "{:#?}", report.lines);
    }

    #[test]
    fn update_prunes_skills_removed_from_the_clone() {
        let (homes, pack) = fixture("prune");
        run_install(&homes, &pack, &[Agent::Agents], Mode::Link).unwrap();
        fs::remove_dir_all(pack.skill_dir("other")).unwrap();
        assert!(doctor::diagnose(&homes, &pack).unwrap().problems > 0);
        run_install(&homes, &pack, &[Agent::Agents], Mode::Link).unwrap();
        assert!(fs::symlink_metadata(homes.agents_skills().join("other")).is_err());
        assert_eq!(doctor::diagnose(&homes, &pack).unwrap().problems, 0);
    }

    #[test]
    fn install_leaves_folders_it_did_not_create() {
        let (homes, pack) = fixture("foreign");
        let mine = homes.agents_skills().join("demo").join("SKILL.md");
        pack::write_text(&mine, "mine\n").unwrap();
        assert!(run_install(&homes, &pack, &[Agent::Agents], Mode::Link).is_err());
        assert_eq!(fs::read_to_string(&mine).unwrap(), "mine\n");
        assert!(doctor::diagnose(&homes, &pack).unwrap().problems > 0);
        unwire(&homes, &pack, &[Agent::Agents]).unwrap();
        assert_eq!(fs::read_to_string(&mine).unwrap(), "mine\n");
    }

    #[test]
    fn copy_mode_is_tracked_and_refreshed() {
        let (homes, pack) = fixture("copy");
        run_install(&homes, &pack, &[Agent::Agents], Mode::Copy).unwrap();
        let dest = homes.agents_skills().join("demo");
        assert!(link::target_of(&dest).is_none());
        assert!(dest.join(COPY_MARKER).is_file());
        assert_eq!(doctor::diagnose(&homes, &pack).unwrap().problems, 0);

        pack::write_text(
            &pack.skill_dir("demo").join("SKILL.md"),
            "---\nname: demo\ndescription: v2\n---\n",
        )
        .unwrap();
        assert_eq!(doctor::diagnose(&homes, &pack).unwrap().problems, 1);
        run_install(&homes, &pack, &[Agent::Agents], Mode::Copy).unwrap();
        assert_eq!(doctor::diagnose(&homes, &pack).unwrap().problems, 0);

        run_install(&homes, &pack, &[Agent::Agents], Mode::Link).unwrap();
        assert!(link::target_of(&dest).is_some());
        unwire(&homes, &pack, &[Agent::Agents]).unwrap();
        assert!(fs::symlink_metadata(&dest).is_err());
    }

    #[test]
    fn default_selection_skips_missing_tool_homes() {
        let (homes, _) = fixture("select");
        assert_eq!(select(&homes, &[]), [Agent::Agents]);
        fs::create_dir_all(&homes.grok).unwrap();
        assert_eq!(select(&homes, &[]), [Agent::Grok, Agent::Agents]);
        assert_eq!(
            select(&homes, &[Agent::Claude, Agent::Grok]),
            [Agent::Grok, Agent::Claude]
        );
    }
}
