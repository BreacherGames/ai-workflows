use crate::cli::{AddArgs, FindArgs};
use anyhow::{Context, Result, bail};
use std::process::Command;

pub fn add(args: AddArgs) -> Result<()> {
    validate_source(&args.source)?;
    match args.skill.as_deref() {
        Some(skill) => run_skills(&["add", &args.source, "--skill", skill]),
        None => run_skills(&["add", &args.source]),
    }
}

pub fn find(args: FindArgs) -> Result<()> {
    match args.query.as_deref() {
        Some(query) => run_skills(&["find", query]),
        None => run_skills(&["find"]),
    }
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
}
