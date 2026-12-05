use crate::agent::Agent;
use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Debug, Parser)]
#[command(
    name = "aiw",
    version,
    about = "Wire the Breacher Games AI workflow pack from your local clone into your AI tools"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Point your AI tools at the clone (Grok, ~/.agents/skills, Claude Code)
    Install(InstallArgs),
    /// git pull the clone, then wire it again
    Update(InstallArgs),
    /// Unwire the clone from your AI tools
    #[command(alias = "uninstall")]
    Remove(RemoveArgs),
    /// List skills in the clone
    List(PathArgs),
    /// Print the always-on rule, for tools where it must be pasted by hand
    Rule(PathArgs),
    /// Check that each AI tool points at the clone
    Doctor(PathArgs),
    /// Find files left by the old Cursor-only install (dry run unless --yes)
    CleanLegacy(CleanArgs),
    /// Add a skill via skills.sh, at user level (never into the current repo)
    Add(AddArgs),
    /// Search skills.sh
    Find(FindArgs),
}

#[derive(Debug, Clone, Parser)]
pub struct PathArgs {
    /// ai-workflows clone (default: the clone aiw was built from or last installed)
    #[arg(long)]
    pub path: Option<PathBuf>,
}

#[derive(Debug, Clone, Parser)]
pub struct InstallArgs {
    #[command(flatten)]
    pub pack: PathArgs,

    /// Only these tools (default: ~/.agents/skills, plus grok and claude when installed)
    #[arg(long, value_enum, value_delimiter = ',')]
    pub agent: Vec<Agent>,

    /// Copy skill folders instead of linking them (copies only refresh on aiw update)
    #[arg(long)]
    pub copy: bool,
}

#[derive(Debug, Clone, Parser)]
pub struct RemoveArgs {
    #[command(flatten)]
    pub pack: PathArgs,

    /// Only these tools (default: all)
    #[arg(long, value_enum, value_delimiter = ',')]
    pub agent: Vec<Agent>,
}

#[derive(Debug, Clone, Parser)]
pub struct CleanArgs {
    #[command(flatten)]
    pub pack: PathArgs,

    /// Delete the files marked remove instead of only listing them
    #[arg(long)]
    pub yes: bool,
}

#[derive(Debug, Clone, Parser)]
pub struct AddArgs {
    /// GitHub source, for example owner/repo
    pub source: String,

    #[arg(long, short = 's')]
    pub skill: Option<String>,
}

#[derive(Debug, Clone, Parser)]
pub struct FindArgs {
    pub query: Option<String>,
}
