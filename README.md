# ai-workflows

AI workflow pack used across Breacher Games. Skills for the daily loop, plus an always-on engineering rule, in the open [Agent Skills](https://agentskills.io) format so any coding agent can read them.

Contributions welcome (issues and PRs).

## Daily loop

```text
start-branch → investigate → implement → review → fix-ci → commit → open-pr → release
```

Also: `unit-test`, `annotate`, `pr-description`, and `verification-before-completion` (verify before claiming work is done).

## Layout

```text
skills/<name>/SKILL.md   # one workflow per skill
rules/engineering.md     # always-on rule
src/                     # aiw, the installer
```

Your local clone is the source. `aiw` points each AI tool at it instead of copying the pack. Linked tools pick up a `git pull` immediately; `aiw update` also pulls and wires new or removed skills.

Product repos do not get this pack. They keep their own `AGENTS.md`, `docs/`, and `.agents/skills/` for skills specific to that repo. `--scope project` is gone. If an older install vendored `.ai-workflows/` or the pack's skills under `.cursor/` into a repo, delete them there.

## Install

Requires Rust 1.85 or later.

```bash
git clone https://github.com/BreacherGames/ai-workflows
cd ai-workflows
cargo install --path . --locked
aiw install
```

`aiw` finds the clone it was built from. Otherwise pass `--path /path/to/ai-workflows`. `aiw install` records the clone for later commands.

| Tool | What `aiw install` does |
| ---- | ----------------------- |
| Grok Build | Adds `<clone>/skills` to `[skills] paths` and `<clone>/rules` to `[paths] extra_rule_dirs` in `~/.grok/config.toml`. Other settings are kept. |
| `~/.agents/skills` (Cursor, Codex, GitHub Copilot, Grok) | Links each skill to `<clone>/skills/<name>`. |
| Claude Code | Links each skill in `~/.claude/skills`, and `~/.claude/rules/ai-workflows` to `<clone>/rules`. |

Grok and Claude Code are wired when `~/.grok` or `~/.claude` exists. Choose tools with `--agent grok,agents,claude`. `aiw` never replaces a file or folder it did not create.

On Windows without Developer Mode, symlinks are refused, so `aiw` uses directory junctions. `--copy` copies the skill folders instead. Copies only refresh on `aiw update`.

`aiw` does not write the always-on rule for these tools. Paste the output of `aiw rule` yourself:

- Cursor: User Rules live in Cursor settings (Customize → Rules), not on disk.
- Codex: `~/.codex/AGENTS.md`.
- GitHub Copilot CLI: `~/.copilot/copilot-instructions.md`.

Restart your AI tools after install.

## Commands

- `aiw update`: `git pull --ff-only` in the clone, then wire again so new skills get linked and removed ones unlinked.
- `aiw remove` (or `aiw uninstall`): removes only what points at the clone.
- `aiw doctor`: checks that each tool really points at the clone, and flags files from the old install.
- `aiw clean-legacy`: lists what the old Cursor-only install left (copies and stubs in `~/.cursor/skills`, `~/.cursor/rules/engineering.mdc`, the vendored pack in the local data folder). Add `--yes` to delete them.
- `aiw list`, `aiw rule`.

Open ecosystem via [skills.sh](https://skills.sh). Requires Node.js so `npx` is on PATH. `aiw add` always installs at user level (`-g`), never into the current repo:

```bash
aiw add owner/repo
aiw find tdd
```

## License

See [LICENSE](LICENSE). Free to use and share. Do not sell this pack as a product.
