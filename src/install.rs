use crate::cli::{Scope, ScopeArgs};
use crate::pack::{self, Skill};
use crate::paths;
use anyhow::{Context, Result, bail};
use std::fs;
use std::path::{Path, PathBuf};

pub fn list() -> Result<()> {
    let skills = pack::skills()?;
    println!("skills {}", skills.len());
    for skill in &skills {
        println!("{} - {}", skill.name, skill.description);
    }
    Ok(())
}

pub fn doctor() -> Result<()> {
    let skills = pack::skills()?;
    println!("aiw {}", env!("CARGO_PKG_VERSION"));
    println!("skills {}", skills.len());

    let user_pack = paths::user_pack_dir()?;
    println!(
        "user pack {} {}",
        if user_pack.is_dir() {
            "present"
        } else {
            "missing"
        },
        user_pack.display()
    );

    let skills_root = paths::cursor_user_skills()?;
    let installed = skills
        .iter()
        .filter(|skill| skills_root.join(&skill.name).join("SKILL.md").is_file())
        .count();
    println!("user skills {installed}/{}", skills.len());

    let rule = paths::cursor_user_rules()?.join(paths::ENGINEERING_MDC);
    println!(
        "user rule {} {}",
        if rule.is_file() { "present" } else { "missing" },
        rule.display()
    );
    println!("ecosystem use aiw add owner/repo via skills.sh");
    Ok(())
}

pub fn install(args: ScopeArgs) -> Result<()> {
    let skills = pack::skills()?;
    let target = Target::from_args(args)?;
    match &target {
        Target::User => {
            let pack_dir = paths::user_pack_dir()?;
            pack::materialize_vendor(&pack_dir)?;
            let skills_root = paths::cursor_user_skills()?;
            let rule_path = paths::cursor_user_rules()?.join(paths::ENGINEERING_MDC);
            let rules_ref = pack::posix(&pack_dir.join("rules").join("engineering.md"));
            write_cursor(
                &skills_root,
                &skills,
                &rule_path,
                &engineering_mdc(&rules_ref),
            )?;
            println!("pack {}", pack_dir.display());
            println!("skills {}", skills_root.display());
            println!("rule {}", rule_path.display());
            println!("done. restart Cursor to load skills and rules.");
        }
        Target::Project(project) => {
            let vendor = paths::project_vendor(project);
            pack::materialize_vendor(&vendor)?;
            write_vendor_readme(&vendor, &skills)?;
            let skills_root = paths::project_cursor_skills(project);
            let rule_path = paths::project_cursor_rules(project).join(paths::ENGINEERING_MDC);
            write_cursor(
                &skills_root,
                &skills,
                &rule_path,
                &engineering_mdc(".ai-workflows/rules/engineering.md"),
            )?;
            println!("vendored {}", vendor.display());
            println!("skills .cursor/skills/");
            println!("rule .cursor/rules/{}", paths::ENGINEERING_MDC);
            println!("done.");
        }
    }
    Ok(())
}

pub fn remove(args: ScopeArgs) -> Result<()> {
    let skills = pack::skills()?;
    match Target::from_args(args)? {
        Target::User => {
            remove_skills(&paths::cursor_user_skills()?, &skills)?;
            remove_if_exists(&paths::cursor_user_rules()?.join(paths::ENGINEERING_MDC))?;
            remove_if_exists(&paths::user_pack_dir()?)?;
            let data_dir = paths::user_data_dir()?;
            if data_dir.is_dir() && fs::read_dir(&data_dir)?.next().is_none() {
                fs::remove_dir(&data_dir)?;
            }
        }
        Target::Project(project) => {
            remove_skills(&paths::project_cursor_skills(&project), &skills)?;
            remove_if_exists(&paths::project_cursor_rules(&project).join(paths::ENGINEERING_MDC))?;
            remove_if_exists(&paths::project_vendor(&project))?;
        }
    }
    println!("done.");
    Ok(())
}

enum Target {
    User,
    Project(PathBuf),
}

impl Target {
    fn from_args(args: ScopeArgs) -> Result<Self> {
        match args.scope {
            Scope::User => Ok(Self::User),
            Scope::Project => {
                let Some(project) = args.project else {
                    bail!("--scope project requires --project <path>");
                };
                Ok(Self::Project(fs::canonicalize(&project).with_context(
                    || format!("resolve project {}", project.display()),
                )?))
            }
        }
    }
}

fn write_cursor(
    skills_root: &Path,
    skills: &[Skill],
    rule_path: &Path,
    rule_body: &str,
) -> Result<()> {
    fs::create_dir_all(skills_root)?;
    for skill in skills {
        pack::write_text(
            &skills_root.join(&skill.name).join("SKILL.md"),
            &skill.markdown,
        )?;
    }
    pack::write_text(rule_path, rule_body)
}

fn engineering_mdc(rules_ref: &str) -> String {
    format!(
        "---\n\
         description: Core engineering standards for AI assistants\n\
         alwaysApply: true\n\
         ---\n\n\
         Read and apply `{rules_ref}` for the whole session,\n\
         including the daily workflow loop. Prefer Cursor skills for structured tasks.\n"
    )
}

fn write_vendor_readme(vendor: &Path, skills: &[Skill]) -> Result<()> {
    let names: Vec<_> = skills.iter().map(|skill| skill.name.as_str()).collect();
    pack::write_text(
        &vendor.join("README.md"),
        &format!(
            "# ai-workflows\n\n\
             Vendored by aiw {}.\n\
             Skills: {}\n\n\
             Refresh with:\n\
             `aiw install --scope project --project <path>`\n\n\
             Or skills only:\n\
             `npx skills add BreacherGames/ai-workflows`\n\n\
             See LICENSE in this folder.\n",
            env!("CARGO_PKG_VERSION"),
            names.join(", "),
        ),
    )
}

fn remove_skills(skills_root: &Path, skills: &[Skill]) -> Result<()> {
    for skill in skills {
        remove_if_exists(&skills_root.join(&skill.name))?;
    }
    Ok(())
}

fn remove_if_exists(path: &Path) -> Result<()> {
    if path.is_file() {
        fs::remove_file(path)?;
        println!("removed {}", path.display());
    } else if path.is_dir() {
        fs::remove_dir_all(path)?;
        println!("removed {}", path.display());
    }
    Ok(())
}
