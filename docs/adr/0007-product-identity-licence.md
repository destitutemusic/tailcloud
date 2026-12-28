# Product identity: TailCloud, `app.tailcloud`, Apache-2.0 at launch

The product ships under the display name **TailCloud**, binary name `tailcloud`, and reverse-DNS identifier **`app.tailcloud`** (the Tauri identifier, desktop data directory, iOS bundle ID and Android package). The repository stays private while v1 is built and is published as **Apache-2.0** at launch, which makes GitHub Releases on `destitutemusic/tailcloud` the public download page and update-manifest host; no website or docs site is needed for v1.

## Considered Options

- **Closed source** — would need a separate public releases repo or static site for installers and `latest.json`.
- **Open source from day one** — not needed while the product is unbuilt.
- **`io.github.destitutemusic.tailcloud` as identifier** — avoids relying on a domain but is longer; `app.tailcloud` chosen instead.

## Consequences

- At launch: repository made public, `LICENSE` (Apache-2.0) added, README becomes the public documentation, GitHub Releases carries artifacts, checksums and `latest.json`.
- The owner should register `tailcloud.app` when convenient (not required to use the identifier). A GitHub account named `Tailcloud` already exists, so the canonical repo is `destitutemusic/tailcloud`.
- Display name, identifier and licence are fixed for v1; changing the bundle ID later would orphan app data and store listings.
