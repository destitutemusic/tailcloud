# TailCloud

**A private cloud for your files — powered by Tailscale, shareable by link.**

TailCloud turns a drive or folder on your computer into a personal cloud: your other devices on [Tailscale](https://tailscale.com) see it as a network drive, and you can send any file or folder to someone outside your tailnet as a link they can download from (or upload to).

> **Status: pre-spec scaffold.** No implementation yet. The product spec, architecture decisions and tickets are being written first (see `docs/`).

## The user story

1. Install Tailscale.
2. Install TailCloud and point it at a drive or folder.
3. The host appears to every other device on the tailnet that has TailCloud installed.
4. Share a file or folder outside the tailnet as a link — the recipient downloads or uploads, with no account and no Tailscale.

It is a self-hosted blend of Dropbox (files on your devices), Google Drive (sharing) and WeTransfer (transfer links), using Tailscale for connectivity.

## What matters

- **Simple:** attaching a drive makes it available; sharing is a link.
- **Safe:** nothing is exposed to the public internet except the specific shared thing; no port forwarding; links are bounded (expiry, caps, revocation).
- **Secure by default:** encrypted transport, sensible defaults, minimal public attack surface.

## Repo layout

- `docs/idea.md` — the raw idea and open questions (input to planning)
- `docs/adr/` — architecture decision records (as decisions land)
- `GLOSSARY.md` — shared domain vocabulary (when written)
- `.claude/skills/`, `.agents/skills/` — Matt Pocock's engineering skills, vendored project-locally (provenance in `skills-lock.json`)

## Planning workflow (Matt Pocock skills)

Planning happens before implementation, using the skills vendored in this repo:

- `/grill-with-docs` — interview, sharpen the domain model, update `GLOSSARY.md` and ADRs
- `/to-spec` — turn the idea into a spec
- `/to-tickets` — split the spec into implementable tickets
- `/implement-spec`, `/tdd`, `/code-review` — build and review slices later

## Development

Nothing to build yet — stack undecided by design, pending the spec.
