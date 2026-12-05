use super::place;
use crate::grok;
use crate::legacy;
use crate::link;
use crate::pack::{self, Pack, Skill};
use crate::paths::{self, Homes};
use anyhow::Result;
use std::fs;
use std::path::Path;

#[derive(Debug, Default)]
pub(crate) struct Report {
    pub(crate) lines: Vec<String>,
    pub(crate) problems: usize,
    pub(crate) wired: bool,
}

impl Report {
    fn say(&mut self, line: impl Into<String>) {
        self.lines.push(line.into());
    }

    fn problem(&mut self, line: impl Into<String>) {
        self.problems += 1;
        self.lines.push(format!("problem: {}", line.into()));
    }
}

pub(crate) fn diagnose(homes: &Homes, pack: &Pack) -> Result<Report> {
    let skills = pack.skills()?;
    let mut report = Report::default();
    report.say(format!("aiw {}", env!("CARGO_PKG_VERSION")));
    report.say(format!("clone {}", paths::posix(&pack.root)));
    report.say(format!("skills {}", skills.len()));
    match pack::recorded(homes) {
        Some(recorded) if paths::same(&recorded, &pack.root) => report.say("recorded clone ok"),
        Some(recorded) => report.problem(format!(
            "recorded clone is {}; run aiw install from the clone you use",
            paths::posix(&recorded)
        )),
        None => report.say("recorded clone none"),
    }
    check_grok(&mut report, homes, pack);
    check_skills(
        &mut report,
        "agents",
        &homes.agents_skills(),
        homes,
        pack,
        &skills,
    );
    let claude = check_skills(
        &mut report,
        "claude",
        &homes.claude_skills(),
        homes,
        pack,
        &skills,
    );
    check_claude_rule(&mut report, homes, pack, claude);
    for line in manual_rule_notes(homes, pack)? {
        report.say(line);
    }
    for finding in legacy::scan(homes, Some(pack)) {
        let line = format!("legacy {} {}", homes.show(&finding.path), finding.what);
        if finding.removable {
            report.problem(format!("{line} (aiw clean-legacy removes it)"));
        } else {
            report.say(line);
        }
    }
    Ok(report)
}

fn check_grok(report: &mut Report, homes: &Homes, pack: &Pack) {
    let config = homes.grok_config();
    let shown = homes.show(&config);
    match grok::status(&config, pack, &homes.home) {
        Err(err) => report.problem(format!("grok {shown}: {err:#}")),
        Ok(status) => match (status.skills, status.rules) {
            (true, true) => {
                report.wired = true;
                report.say(format!("grok ok {shown}"));
            }
            (false, false) => report.say(format!("grok not wired {shown}")),
            (skills, rules) => {
                report.wired = true;
                report.problem(format!(
                    "grok partial {shown}: [skills] paths {}, [paths] extra_rule_dirs {}",
                    mark(skills),
                    mark(rules)
                ));
            }
        },
    }
}

fn mark(ok: bool) -> &'static str {
    if ok { "ok" } else { "missing" }
}

/// Returns true when aiw has anything in `dir`.
fn check_skills(
    report: &mut Report,
    label: &str,
    dir: &Path,
    homes: &Homes,
    pack: &Pack,
    skills: &[Skill],
) -> bool {
    let mut current = 0;
    let mut copies = 0;
    let mut issues = Vec::new();
    let mut missing = Vec::new();
    let mut foreign = Vec::new();
    for skill in skills {
        let dest = dir.join(&skill.name);
        match state(&dest, &pack.skill_dir(&skill.name), pack) {
            State::Linked => current += 1,
            State::Copy { current: true } => {
                current += 1;
                copies += 1;
            }
            State::Copy { current: false } => {
                issues.push(format!("{} stale copy, run aiw update", homes.show(&dest)));
            }
            State::Missing => missing.push(skill.name.as_str()),
            State::Foreign(why) => foreign.push(format!("{} {why}", homes.show(&dest))),
        }
    }
    for path in place::stale(dir, pack, skills) {
        issues.push(format!(
            "{} is a skill no longer in the clone, run aiw update",
            homes.show(&path)
        ));
    }
    let shown = homes.show(dir);
    if current == 0 && issues.is_empty() {
        report.say(format!("{label} not wired {shown}"));
        for line in foreign {
            report.say(format!("  note {line}"));
        }
        return false;
    }
    report.wired = true;
    let detail = if copies > 0 {
        format!(" ({copies} copies, refreshed only by aiw update)")
    } else {
        String::new()
    };
    report.say(format!(
        "{label} {shown} {current}/{} point at the clone{detail}",
        skills.len()
    ));
    for name in missing {
        report.problem(format!("{label} {name} missing, run aiw install"));
    }
    for line in issues.into_iter().chain(foreign) {
        report.problem(format!("{label} {line}"));
    }
    true
}

fn check_claude_rule(report: &mut Report, homes: &Homes, pack: &Pack, claude_wired: bool) {
    let dest = homes.claude_rules_link();
    let shown = homes.show(&dest);
    match state(&dest, &pack.rules_dir(), pack) {
        State::Linked => {
            report.wired = true;
            report.say(format!("claude rule ok {shown}"));
        }
        State::Copy { current: true } => {
            report.wired = true;
            report.say(format!(
                "claude rule ok {shown} (copy, refreshed only by aiw update)"
            ));
        }
        State::Copy { current: false } => {
            report.problem(format!("claude rule {shown} stale copy, run aiw update"));
        }
        State::Missing if claude_wired => {
            report.problem(format!("claude rule {shown} missing, run aiw install"));
        }
        State::Missing => report.say(format!("claude rule not wired {shown}")),
        State::Foreign(why) => report.problem(format!("claude rule {shown} {why}")),
    }
}

enum State {
    Linked,
    Copy { current: bool },
    Missing,
    Foreign(String),
}

fn state(dest: &Path, target: &Path, pack: &Pack) -> State {
    if let Some(current) = link::target_of(dest) {
        return if paths::same(&current, target) {
            State::Linked
        } else {
            State::Foreign(format!("links to {}", paths::posix(&current)))
        };
    }
    if fs::symlink_metadata(dest).is_err() {
        return State::Missing;
    }
    if place::owned_copy(dest, pack) || link::same_tree(dest, target) {
        return State::Copy {
            current: link::same_tree(dest, target),
        };
    }
    State::Foreign("exists and differs from the clone".to_string())
}

/// Tools whose always-on rule aiw does not write: Cursor keeps User Rules in its
/// settings, Codex and Copilot CLI read one personal file that may hold other text.
pub(crate) fn manual_rule_notes(homes: &Homes, pack: &Pack) -> Result<Vec<String>> {
    let rule = pack.rule()?;
    let shared = homes.show(&homes.agents_skills());
    let mut lines = vec![format!(
        "cursor skills via {shared}. User Rules live in Cursor settings (Customize > Rules), \
         not on disk: paste the output of `aiw rule` there"
    )];
    for (name, file) in [
        ("codex", homes.codex_rule()),
        ("copilot", homes.copilot_rule()),
    ] {
        let state = match fs::read_to_string(&file) {
            Ok(text) if text.contains(rule.trim()) => {
                "has the rule (a copy: refresh it by hand after updates)"
            }
            Ok(_) => "exists without the rule: add the output of `aiw rule` by hand",
            Err(_) => {
                "absent, so the rule is not loaded: add the output of `aiw rule` there by hand"
            }
        };
        lines.push(format!(
            "{name} skills via {shared}. rule {} {state}",
            homes.show(&file)
        ));
    }
    Ok(lines)
}

#[cfg(test)]
mod tests {
    use super::manual_rule_notes;
    use crate::pack;
    use crate::paths::{self, Homes};

    #[test]
    fn manual_notes_never_claim_an_unwritten_rule() {
        let root = paths::scratch("notes");
        let pack = pack::fixture(&root);
        let homes = Homes::under(&root.join("home"));
        let notes = manual_rule_notes(&homes, &pack).unwrap();
        assert!(notes[1].contains("absent"), "{}", notes[1]);
        pack::write_text(&homes.codex_rule(), "# mine\n").unwrap();
        let notes = manual_rule_notes(&homes, &pack).unwrap();
        assert!(notes[1].contains("without the rule"), "{}", notes[1]);
    }
}
