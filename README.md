# TailCloud

**A private cloud for your files — powered by Tailscale, shareable by link.**

TailCloud turns a drive or folder on your computer into a personal cloud: your other devices on [Tailscale](https://tailscale.com) see it as a network drive, and you can send any file or folder to someone outside your tailnet as a link they can download from (or upload to).

> **Status: early v1 build.** The spec, architecture decisions and user flows are written in `docs/`. The monorepo workspace, Tauri 2 desktop app, Host onboarding (Tailscale check, folder attach, guided Taildrive policy step), Shared Folders backed by the Tailscale CLI and a local SQLite store, the 47800 Host app service (`GET /tailcloud/v1/hello` plus `whois`-gated Link Request routes), desktop host discovery with the Devices list and port-busy screen, Host announcements for the mobile listener, the Taildrive WebDAV client with Client browsing and Host local folder views, Download Links end to end (Share Link store, loopback link server, Funnel port choice/mount lifecycle, Share sheet and Links tab), optional password protection (Argon2id hashes, password prompt, 1-hour HttpOnly session cookies, per-link/IP lockout and per-IP rate limiting), Drop Links with streamed uploads (`.part` files, atomic collision-safe renames, startup cleanup, 4-per-link concurrency and disk-floor checks), Host link management (edit label/expiry/password, per-link activity logs with trusted `X-Forwarded-For` IPs, clear/delete, desktop alerts, per-folder Link Request settings, and unified live links for granted Client Link Requests), Client Link Requests (Share → Request a link with policy-driven options, My requests with statuses, and copyable granted URLs), and Client-only mobile builds for Android and iOS (47800 hello listener, Host node-id pinning, mobile Hosts list, Taildrive root-discovery file actions, OS share-sheet intake, Link Requests and My requests) are in place; later tickets add audit/update work and the remaining v1 surfaces.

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
- Rust 1.94+ (`rust-toolchain.toml` pins the stable channel with rustfmt and clippy).
- On Linux, the Tauri 2 system libraries: `webkit2gtk-4.1`, GTK 3, libsoup 3, librsvg, OpenSSL, `pkg-config`, and `ayatana-appindicator3` for the tray.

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

Desktop smoke tests (clean-launch Welcome, seeded Home, host discovery against a local hello responder, and the port-47800-busy screen with a fake Tailscale CLI):

```sh
pnpm --filter @tailcloud/app tauri build --debug --no-bundle
xvfb-run -a node scripts/desktop-smoke.mjs   # on Linux; needs a display otherwise
```

The smoke run uses `TAILCLOUD_DATA_DIR` for an isolated store and `TAILCLOUD_DISABLE_AUTOSTART=1` so it never changes the machine's login items. Its fake Tailscale CLI reports the seeded `documents` share in `drive list` so seeded Host Shared Folders stay available, and points `TAILCLOUD_TAILSCALE_SOCKET` at a nonexistent path so smoke never reads or writes the machine's real ServeConfig. The Taildrive WebDAV client, Client browsing, Download/Drop Links link server, password/rate-limit protection, Client Link Requests and Funnel reconciliation have loopback seam and mocked-command UI coverage in `cargo test` and `pnpm test`. Drop Link uploads stream into `.tailcloud-upload-<random>.part` files in the target folder and atomically rename on completion; startup cleanup removes only orphaned files matching that exact name pattern, leaving ordinary `.part` files alone. Desktop link alerts use Tauri's native notification plugin and read the `alertsEnabled` setting at notification time; the Links tab refreshes live expiry status from an injected UI clock every 30 seconds.

CI (`.github/workflows/ci.yml`) runs rustfmt, clippy, `cargo test`, `pnpm lint`, `pnpm typecheck`, `pnpm test`, the Linux desktop smoke test, builds the app on Linux, Windows and macOS, builds an Android debug APK (artifact) and builds the iOS simulator app on every push and pull request. The mobile device spike exit criteria and current pending status are in `docs/research/mobile-device-spike.md`.

## Planning workflow (Matt Pocock skills)

Planning happens before feature implementation, using the skills vendored in this repo:

- `/grill-with-docs` — interview, sharpen the domain model, update `GLOSSARY.md` and ADRs
- `/to-spec` — turn the idea into a spec
- `/to-tickets` — split the spec into implementable tickets
- `/implement-spec`, `/tdd`, `/code-review` — build and review slices
