# AGENTS — TailCloud

Read `README.md` first, then `docs/idea.md`.

## Working agreements

- This repo is pre-spec. Do not add implementation code or pick a tech stack until a spec or ADR records the decision.
- Decisions go in `docs/adr/`; domain vocabulary goes in `GLOSSARY.md`; product requirements go in specs.
- Keep prose plain and short.

## Matt Pocock skills

Matt Pocock's engineering skills are vendored in this repo from https://github.com/mattpocock/skills (commit recorded in `skills-lock.json`):

- `.claude/skills/` — for Claude Code
- `.agents/skills/` — for Codex / Pi / other agents using the universal path

Use `/ask-matt` to pick the right skill. Run `/setup-matt-pocock-skills` once before first use of the engineering flow.

Repo conventions for the skills (issue tracker, triage labels, domain docs) are recorded in `CLAUDE.md` under `## Agent skills` and in `docs/agents/`.


<!-- BEGIN OpenRig MANAGED BLOCK: openrig-seat-skills.md -->
OpenRig seat skills: if `OPENRIG_SESSION_NAME` is set, run `rig skill loadout --seat self` and use the router skill it names; if it isn't set, this line doesn't apply to you.

<!-- END OpenRig MANAGED BLOCK: openrig-seat-skills.md -->
