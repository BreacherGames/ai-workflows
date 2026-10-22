# ai-workflows

AI workflow pack used across Breacher Games. Cursor skills for the daily loop, plus an always-on engineering rule.

Contributions welcome (issues and PRs).

## Daily loop

```text
start-branch → investigate → implement → review → fix-ci → commit → open-pr → release
```

Also: `unit-test`, `annotate`, `pr-description`.

## Install

```bash
cargo install --path .
aiw install
```

Restart Cursor after install. To vendor into a repo (commit `.ai-workflows/` and `.cursor/`):

```bash
aiw install --scope project --project /path/to/app
```

Open ecosystem via [skills.sh](https://skills.sh). Requires Node.js so `npx` is on PATH:

```bash
aiw add owner/repo
aiw find tdd
```

Also available: `aiw update`, `aiw remove`, `aiw list`, `aiw doctor`.

## License

See [LICENSE](LICENSE). Free to use and share. Do not sell this pack as a product.
