# App stack: Tauri 2 with a Rust core and React/TypeScript UI

TailCloud v1 must ship on Windows, macOS, Linux, Android and iOS from one codebase, with a tray-resident desktop host that talks to the local Tailscale daemon and a WebDAV client on every platform. We chose **Tauri 2**: a reusable Rust core crate (`crates/tailcloud-core`: protocol types, Tailscale LocalAPI/CLI client, Taildrive WebDAV client, host file service, link server and access controls) behind a React + TypeScript + Vite + Tailwind UI shared by desktop and mobile builds. The core stays a standalone library so a Flutter shell remains possible if Tauri mobile fails its device or App Store spikes.

## Considered Options

- **Flutter** — strongest mobile UX and a single language, but a third-party tray, more desktop-native glue and larger bundles; kept as the fallback shell for the same Rust core.
- **Kotlin Multiplatform + Compose** — one language and first-party desktop tray, but a JVM desktop footprint and no cross-compilation.
- **Electron, React Native, .NET MAUI, native per platform** — no single-codebase path to all five platforms.

## Consequences

- One monorepo: pnpm workspace (`apps/tailcloud`, a Tauri 2 project covering all five platforms) plus Cargo workspace (`crates/tailcloud-core`). The host service runs in-process on the desktop app's Rust side; mobile builds compile the host side out (phones are clients only). A headless `tailcloud-cli` can be added later against the same crate.
- Rust is the only systems language; no Node runtime ships.
- Support floor: Windows 10 1809+, macOS 13+, Ubuntu 22.04+ / Fedora 38+ class (webkit2gtk-4.1) x86_64, Android 10+ (API 29+), iOS 16+, Tailscale 1.64+ (tested against 1.104).
- Desktop ships direct (notarised macOS, signed Windows installer, distro package/AppImage for Linux); Android as a signed APK for direct install (Google Play later); iOS via the App Store / TestFlight.
- Risks to spike early: Taildrive's cleartext HTTP on iOS/Android (ATS and cleartext exceptions), iOS guideline 4.2 / 4.2.3(i) for a Tailscale-dependent client, macOS sandbox versus a persistent host.
