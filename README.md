# TailCloud

**A private cloud for your files — powered by Tailscale, shareable by link.**

TailCloud turns a drive or folder on your computer into a personal cloud: your other devices on [Tailscale](https://tailscale.com) see it as a network drive, and you can send any file or folder to someone outside your tailnet as a link they can download from (or upload to).

> **Status: v1 scaffold.** The spec, architecture decisions and user flows are written in `docs/`. The monorepo workspace, Tauri 2 desktop app shell, `tailcloud-core` Rust library skeleton and CI are in place; feature tickets add the Tailscale adapter, host service, discovery, Taildrive client and link server.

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

## Repository layout

- `apps/tailcloud` — Tauri 2 app for desktop and mobile: React + TypeScript + Vite + Tailwind UI in `src/`, Rust shell in `src-tauri/`. Identifier `app.tailcloud`, binary `tailcloud`.
- `crates/tailcloud-core` — Rust core library: Tailscale adapter, host file service, discovery, Taildrive client and public link server.
- `docs/` — `spec.md`, architecture decisions in `adr/`, `design/v1-user-flows.md`, research notes in `research/`, and the original `idea.md`.
- `GLOSSARY.md` — shared domain vocabulary.
- `.claude/skills/`, `.agents/skills/` — Matt Pocock's engineering skills, vendored project-locally (provenance in `skills-lock.json`).

## Development

Prerequisites:

- Node 22.12+ and pnpm 12 (pinned in `package.json`).
- Rust 1.92+ (Tauri 2.13 requires it; `rust-toolchain.toml` pins the stable channel with rustfmt and clippy).
- On Linux, the Tauri 2 system libraries: `webkit2gtk-4.1`, GTK 3, libsoup 3, librsvg, OpenSSL and `pkg-config`.

From a fresh clone:

```sh
pnpm install
cargo test --workspace
pnpm lint
pnpm typecheck
pnpm test
```

Run the desktop app:

```sh
pnpm --filter @tailcloud/app tauri dev     # dev app with Vite HMR
pnpm --filter @tailcloud/app tauri build   # release build (add --no-bundle for the binary only)
```

Frontend only: `pnpm dev` serves Vite at http://localhost:1420; `pnpm build` writes `apps/tailcloud/dist`.

CI (`.github/workflows/ci.yml`) runs rustfmt, clippy, `cargo test`, `pnpm lint`, `pnpm typecheck`, `pnpm test`, and builds the app on Linux, Windows and macOS on every push and pull request.

## Planning workflow (Matt Pocock skills)

Planning happens before feature implementation, using the skills vendored in this repo:

- `/grill-with-docs` — interview, sharpen the domain model, update `GLOSSARY.md` and ADRs
- `/to-spec` — turn the idea into a spec
- `/to-tickets` — split the spec into implementable tickets
- `/implement-spec`, `/tdd`, `/code-review` — build and review slices
