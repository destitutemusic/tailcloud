# Release checklist

Release workflow: `.github/workflows/release.yml` (triggers on `v*` tags and
manual `workflow_dispatch`). The owner cuts tags and publishes releases;
agents and the release workflow create only **draft** GitHub Releases.
Support floors and artifact/architecture mapping are in
`docs/os-support-matrix.md`; signing key names and owner account steps are in
`docs/release-signing-secrets.md`; iOS TestFlight/App Store is in
`docs/release-ios-testflight.md`.

## 1. Pre-release gates (owner/developer)

- [ ] All tests pass locally and in CI on the release commit:
  - `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace -- --test-threads=2`
  - `pnpm lint`, `pnpm typecheck`, `pnpm test`, `pnpm build`
  - Desktop smoke (`xvfb-run -a node scripts/desktop-smoke.mjs` on Linux)
- [ ] Version bumped consistently before tagging: workspace `Cargo.toml`,
  `apps/tailcloud/src-tauri/tauri.conf.json`, root `package.json` and
  `apps/tailcloud/package.json`. The release workflow **rejects a tag that
  does not match `v<tauri.conf.json version>`**.
- [ ] Release/changelog entry written for the tag (notes for the draft GitHub
  Release are generated from the tag; summarize user-visible changes and
  security/update notes).
- [ ] Updater signing secret configured (`TAURI_SIGNING_PRIVATE_KEY`, and
  `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` if the key is password-protected).
  Without it, tagged releases fail at the manifest step (workflow_dispatch
  still builds unsigned assets + checksums in dry-run mode).
- [ ] Android signing secrets configured (`ANDROID_KEY_BASE64`,
  `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD`) for update-compatible APKs.
  Without them, the workflow generates an ephemeral key with a warning.
- [ ] Smoke launch on each desktop OS before distribution:
  - Linux: `xvfb-run -a node scripts/desktop-smoke.mjs` or launch the
    AppImage/`.deb` build and verify the Welcome/Home screens.
  - Windows: launch the unsigned NSIS-installed app on Windows 10 1809+ x64
    (expect SmartScreen warning until Authenticode signing is configured).
  - macOS: open the unsigned `.dmg`/app on macOS 13+ (universal) and confirm
    the Welcome screen (expect Gatekeeper warning until Developer ID signing
    and notarisation are configured).
- [ ] No signing material or credentials in the diff (`git diff --check`,
  review `gen/android/keystore.properties`, `*.jks`, `*.key`, `.env*` absent).
  `TAILCLOUD_SMOKE_*`/fake Tailscale hooks only in test/smoke scripts.

## 2. Tag policy

- Pre-releases: `v1.0.0-rc.N` (for example `v1.0.0-rc.1`) → SemVer
  pre-release; the workflow marks the draft release as pre-release when the
  tag contains `-`.
- Stable: `v1.0.0` (or later SemVer) after testing the RC; stable releases
  are not marked pre-release.
- Never force-push or move a published tag. Tags are pushed by the owner
  only; this development workflow does not push tags or publish releases.
- The release workflow can also be run with `workflow_dispatch` (optional
  `tag` input defaulting to `v<version>`) to validate builds without creating
  a tag. Without updater signing secrets it is a dry run: assets and
  checksums are uploaded as workflow artifacts and no draft release is
  created. The unsigned dry run tolerates a missing platform build (for
  example a macOS runner cancelled for capacity): it writes
  `SHA256SUMS.txt` for the artifacts that were collected, lists the missing
  platform in the run summary, and fails only if no product artifacts were
  collected at all. Signed builds and tagged releases remain strict and
  require all platforms and `latest.json`.

## 3. Workflow outputs and draft release promotion

Running the workflow on a `v*` tag (or `workflow_dispatch` with updater
signing configured) downloads all platform builds and produces (an unsigned
`workflow_dispatch` dry run produces the artifacts for the platforms that
built, without `.sig` files or `latest.json`):

- `TailCloud_<version>_x64-setup.exe` (Windows NSIS, unsigned at the
  no-account boundary) and `.exe.sig` when updater signing is configured.
- `TailCloud_<version>_universal.dmg` (macOS installer, unsigned at the
  no-account boundary), `TailCloud...app.tar.gz` updater bundle and `.sig`.
- `TailCloud_<version>_amd64.AppImage` + `.sig` and
  `TailCloud_<version>_amd64.deb` + `.sig` (Linux x86_64; the `.deb.sig`
  updater signature is emitted when updater signing is configured).
- `TailCloud_<version>_arm64.apk` (Android arm64 release APK, signed).
- `TailCloud-ios-simulator.zip` (iOS simulator app, unsigned debug).
- `SHA256SUMS.txt` covering all artifacts (and `latest.json` when present).
- `latest.json` Tauri updater manifest, verified by
  `scripts/release-manifest.mjs verify` against the embedded public key
  before upload. Platform keys: `windows-x86_64`, `linux-x86_64`,
  `darwin-aarch64` and `darwin-x86_64` (both macOS keys point at the
  universal `.app.tar.gz`).

The workflow then creates (or updates) a **draft** GitHub Release with all
files. Drafts are not public and are not served by the updater endpoint.

**Promotion (owner):**

```sh
# Review the draft, then publish it:
gh release edit v1.0.0-rc.1 --draft=false
# Pre-release drafts keep --prerelease; stable releases leave it off.
```

- `latest.json` is attached to every release; the app's stable endpoint is
  `https://github.com/destitutemusic/tailcloud/releases/latest/download/latest.json`.
  GitHub's "latest" resolves only the newest published, non-prerelease
  release, so `v1.0.0-rc.N` pre-releases are for manual testing/distribution
  until a stable release is published (stable channel only in v1).
- Verify after publishing: download the artifacts, check `SHA256SUMS.txt`,
  confirm `latest.json` downloads from the release and is valid with the
  embedded public key (`node scripts/release-manifest.mjs verify --manifest latest.json --assets <downloaded-artifacts-dir>`), and check the release
  notes include the Gatekeeper/SmartScreen caveat until OS signing is enabled.

## 4. What is verified automatically vs owner-gated

Verified automatically in this repository / CI (no owner accounts needed):

- Rust/frontend tests and smoke, Windows core tests, release workflow YAML
  build jobs on `workflow_dispatch`, unsigned Windows/macOS/Linux installers
  build, Android APK signed (owner keystore or ephemeral), iOS simulator
  build, `SHA256SUMS.txt`, `latest.json` generation/verification with the
  local updater keypair, and the in-app updater decision/signature/UI tests.

Owner-gated (cannot be completed until accounts/certs exist; see
`docs/release-signing-secrets.md`):

- Windows Authenticode cert/Azure Trusted Signing and SmartScreen trust.
- Apple Developer Program, Developer ID certificate, notarisation and
  Gatekeeper trust for macOS `.dmg`.
- iOS device signing, TestFlight and App Store submission.
- Google Play Console listing/upload and a persistent Android upload key.
- Cutting/pushing a real `v*` tag and promoting the draft release.

Gatekeeper and SmartScreen warnings are expected for the unsigned macOS and
Windows builds at this boundary; see `docs/release-signing-secrets.md`.
