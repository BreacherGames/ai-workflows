use anyhow::{Context, Result, bail};
use std::process::Command;

pub fn add(source: &str, skill: Option<&str>) -> Result<()> {
    validate_source(source)?;
    run_skills(&add_args(source, skill))
}

pub fn find(query: Option<&str>) -> Result<()> {
    match query {
        Some(query) => run_skills(&["find", query]),
        None => run_skills(&["find"]),
    }
}

/// Always `-g`: skills.sh defaults to the current project, and general skills
/// must never land in a product repo.
fn add_args<'a>(source: &'a str, skill: Option<&'a str>) -> Vec<&'a str> {
    let mut command = vec!["add", source, "-g"];
    if let Some(skill) = skill {
        command.extend(["--skill", skill]);
    }
    command
}

fn validate_source(source: &str) -> Result<()> {
    let source = source.trim();
    if source.is_empty() {
        bail!("source is empty");
    }
    let ok = source.contains('/')
        || source.starts_with("http://")
        || source.starts_with("https://")
        || source.starts_with('.');
    if !ok {
        bail!(
            "expected a GitHub source like owner/repo.\n\
             For the Breacher pack use: aiw install\n\
             For one skill from a repo use: aiw add owner/repo --skill name"
        );
    }
    Ok(())
}

fn run_skills(args: &[&str]) -> Result<()> {
    let display = format!("npx skills {}", args.join(" "));
    println!("running {display}");
    let status = npx_skills(args)
        .status()
        .context("failed to run npx skills. Install Node.js so npx is on PATH")?;
    if !status.success() {
        bail!("{display} failed with {status}");
    }
    Ok(())
}

fn npx_skills(args: &[&str]) -> Command {
    let mut command = if cfg!(windows) {
        let mut cmd = Command::new("cmd");
        cmd.args(["/C", "npx", "--yes", "skills"]);
        cmd
    } else {
        let mut cmd = Command::new("npx");
        cmd.args(["--yes", "skills"]);
        cmd
    };
    command.args(args);
    command
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_source_accepts_owner_repo() {
        assert!(validate_source("owner/repo").is_ok());
        assert!(validate_source("https://github.com/o/r").is_ok());
    }

    #[test]
    fn validate_source_rejects_bare_name() {
        assert!(validate_source("tdd").is_err());
        assert!(validate_source("").is_err());
    }

    #[test]
    fn add_always_installs_at_user_level() {
        assert_eq!(
            add_args("owner/repo", Some("tdd")),
            ["add", "owner/repo", "-g", "--skill", "tdd"]
        );
    }
}
