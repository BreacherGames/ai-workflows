use clap::ValueEnum;

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum Agent {
    /// Grok Build: ~/.grok/config.toml points at the clone
    Grok,
    /// ~/.agents/skills, read by Cursor, Codex, GitHub Copilot and Grok
    Agents,
    /// Claude Code: ~/.claude/skills and ~/.claude/rules
    Claude,
}

impl Agent {
    pub const ALL: [Agent; 3] = [Agent::Grok, Agent::Agents, Agent::Claude];

    pub fn name(self) -> &'static str {
        match self {
            Self::Grok => "grok",
            Self::Agents => "agents",
            Self::Claude => "claude",
        }
    }
}
