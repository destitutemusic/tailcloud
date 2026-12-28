# Tailscale Funnel as a public-link transport: consumer-app integration

**Date:** 2026-12-28
**Status:** Research notes, not decisions. This file extends §1 of
[`tailscale-transport-facts.md`](tailscale-transport-facts.md); base facts about Funnel,
Serve, URL formatting, reset behaviour and LocalAPI permissions are there and are only
referenced here. This file focuses on what a consumer app must do to expose download/upload
links on a user's own machine, and on what it cannot automate.

## Scope and method

- **Question:** what a consumer app running on an ordinary user's machine must do to serve
  public download/upload links via Tailscale Funnel, and which parts are automatable.
- **Primary sources:** official Tailscale docs under `https://tailscale.com/docs/...` (page
  validation dates noted in the source list), Tailscale's public policy/terms pages, the
  Tailscale source at commit `b3c6c81757947c70eb17104a2c5403dfbf3580a5` (local clone), and
  the local `tailscale` CLI version `1.104.7`.
- **Local checks (read-only):** `tailscale version`, `tailscale serve status`, `tailscale
  funnel status`, `tailscale status --json`, and `tailscale {serve,funnel,status,set}
  --help`. No Serve/Funnel configuration was changed. This host is
  `user-lenovo-thinkpadt430s.tail08cbc4.ts.net`; Serve is configured on 443 and 8443
  (tailnet-only), port 10000 has no local listener, and `Self` capabilities include
  `funnel`, `https`, and `https://tailscale.com/cap/funnel-ports?ports=443,8443,10000`.
  The admin-console default toggle was not checked.
- **Labels:** **FACT** = verified from a cited primary source; **INFERENCE** = follows from a
  cited fact but is not stated verbatim; **UNCERTAIN** = sources conflict or only indirectly
  support it; **COULD NOT VERIFY** = not found in the sources checked. Absence of a
  documented limit is not proof that no limit exists.

---

## 1. Enabling Funnel for an ordinary user

### Required tailnet state

- **FACT:** Funnel requires Tailscale v1.38.3+, MagicDNS enabled, HTTPS enabled with valid
  certificates, and a `funnel` node attribute in the tailnet policy file. ([Funnel docs,
  "Requirements and limitations"](https://tailscale.com/docs/features/tailscale-funnel#requirements-and-limitations))
- **FACT:** MagicDNS is enabled by default for tailnets created on or after 2022-10-20; it
  can be enabled on the DNS page of the admin console. ([MagicDNS docs, "Enabling
  MagicDNS"](https://tailscale.com/docs/features/magicdns#enabling-magicdns))
- **FACT:** The Funnel docs say Funnel is disabled by default and is enabled through the
  `tailscale funnel` command; the command prompts the user to approve enabling Funnel,
  after which Tailscale creates HTTPS certificates and updates the tailnet policy file.
  ([Funnel docs, "Get started with Funnel" / "Enable Funnel"](https://tailscale.com/docs/features/tailscale-funnel#get-started-with-funnel);
  [Funnel docs, "Funnel node attribute"](https://tailscale.com/docs/features/tailscale-funnel#funnel-node-attribute))
- **FACT:** The Funnel use-case guide says MagicDNS and HTTPS certificates "are enabled by
  default for new tailnets"; the HTTPS guide still documents enabling HTTPS manually on the
  DNS page and acknowledging the Certificate Transparency warning. If either is missing,
  the CLI's enablement flow attempts to enable it. ([Share a local development server with
  the internet](https://tailscale.com/docs/use-cases/application-testing/share-local-dev-server-with-internet);
  [Enabling HTTPS, "Configure HTTPS"](https://tailscale.com/docs/how-to/set-up-https-certificates#configure-https);
  [serve CLI enablement call](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_v2.go#L463-L476))
- **FACT:** The CLI's default Funnel approval adds a policy entry whose target is
  `autogroup:member`, so it lets any member of that tailnet use Funnel, not only the
  requesting device's user. Only an Owner, Admin, or Network admin can edit the policy file
  manually to restrict this. ([Funnel docs, "Funnel node attribute"](https://tailscale.com/docs/features/tailscale-funnel#funnel-node-attribute);
  [Funnel docs, "Access controls"](https://tailscale.com/docs/features/tailscale-funnel#access-controls))
- **FACT:** On a tailnet where the `funnel` attribute is absent and the user cannot approve
  the control-plane flow, the CLI fails rather than enabling it; the docs show the
  non-admin case as `Funnel is not enabled on your tailnet. Contact your administrator.`
  ([Share a local development server with the internet](https://tailscale.com/docs/use-cases/application-testing/share-local-dev-server-with-internet);
  [`verifyFunnelEnabled`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/funnel.go#L139-L162))

### The first-run approval is not headless

- **FACT:** `tailscale funnel` calls `verifyFunnelEnabled`, which calls
  `enableFeatureInteractive(ctx, "funnel", HTTPS, Funnel)`. If those capabilities are absent,
  it calls the control-plane feature query and prints the returned text and URL. If the
  response says `ShouldWait`, the CLI watches the IPN bus until the capabilities appear;
  otherwise it prints the instructions and exits. ([`verifyFunnelEnabled`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/funnel.go#L139-L162);
  [`enableFeatureInteractive`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_legacy.go#L797-L877))
- **FACT:** `--yes` is not consulted in that enablement path. Its only use in the current
  serve/funnel CLI is suppressing the prompt before deleting multiple web handlers on a
  port. It therefore does not make first-run Funnel/HTTPS/policy approval non-interactive.
  ([flag definition](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_v2.go#L242-L255);
  [only `e.yes` prompt check](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_v2.go#L1596-L1600);
  [`enableFeatureInteractive`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_legacy.go#L797-L877))
- **FACT:** LocalAPI exposes the same query as
  `POST /localapi/v0/query-feature?feature=funnel`; it returns `{Complete, Text, URL,
  ShouldWait}` and explicitly does not enable the feature itself. It requires LocalAPI read
  permission. ([`serveQueryFeature`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L1626-L1670);
  [`QueryFeatureResponse`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/tailcfg/tailcfg.go#L2953-L2984);
  [handler registration](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L138-L140))
- **FACT (source):** The CLI also reports missing prerequisites through
  `NodeCanFunnel`/`CheckFunnelPort`: HTTPS not enabled → `HTTPS must be enabled`;
  missing attribute → `"funnel" node attribute not set`; disallowed port → `port N is not
  allowed for funnel; allowed ports are: ...`. ([`NodeCanFunnel` / `CheckFunnelPort`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/serve.go#L666-L759))

**Consequence for TailCloud:** treat Funnel enablement as an interactive one-time onboarding
step. A background daemon cannot silently grant the node attribute or HTTPS on a fresh
tailnet; it must surface the approval URL, wait for the capability to appear on the node,
and handle the "contact your administrator" case. On a personal tailnet where the user is
the owner, the CLI approval should make the user an admin-equivalent approver; on a managed
or restricted tailnet, the app must not assume it can enable Funnel at all.

---

## 2. Choosing and managing a port without taking over the user's services

### Funnel ownership is per host:port, and it publicizes the whole port

- **FACT:** `ServeConfig` holds `TCP` (ports), `Web` (handlers keyed by `host:port` and
  mount path), `AllowFunnel` (map of `host:port` to bool), and `Foreground` (ephemeral
  per-session config). Funnel permission is stored per `host:port`, not per path. ([`ServeConfig`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/serve.go#L53-L85))
- **FACT:** Incoming Funnel connections are accepted based only on
  `HasFunnelForTarget(target)` for the target `host:port`; the connection is then dispatched
  to `tcpHandlerForServe`, whose web handler routes by mount path to whichever Serve handler
  matches. There is no per-path Funnel check. ([`HandleIngressTCPConn`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/serve.go#L471-L531);
  [`tcpHandlerForServe`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/serve.go#L651-L673);
  [`serveWebHandler`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/serve.go#L1345-L1385))
- **FACT:** The docs state the same policy consequence: a port is either completely private
  (most recent `serve`) or completely public (most recent `funnel`). ([Funnel docs, "Requirements and limitations"](https://tailscale.com/docs/features/tailscale-funnel#requirements-and-limitations))
- **FACT:** The allowed Funnel ports are documented as `443`, `8443`, `10000`; the client
  actually parses the allowed set from a node capability
  `https://tailscale.com/cap/funnel-ports?ports=...` and denies anything outside it. On this
  host the capability advertises `443,8443,10000`. ([Funnel docs, "Requirements and limitations"](https://tailscale.com/docs/features/tailscale-funnel#requirements-and-limitations);
  [`CheckFunnelPort`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/serve.go#L681-L759);
  [`nodecap.FunnelPorts`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/tailcfg/nodecap/nodecap.go#L103-L107))
- **FACT:** `--https` is the default mode and defaults to port 443 when no port flag is given.
  On a host with an existing Serve handler on 443, a bare `tailscale funnel <target>` would
  target 443 and make that whole port public. Always pass `--https=<chosen-port>` explicitly.
  ([CLI flag parsing](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_v2.go#L1417-L1451);
  [base research §1](tailscale-transport-facts.md#1-funnel))

### Selection and update procedure

1. **Read the current state.** Use `tailscale serve status --json` / `tailscale funnel
   status --json`, or `GET /localapi/v0/serve-config`, and inspect the `TCP`, `Web`, and
   `AllowFunnel` entries for the node's current FQDN. Check the `Self` capabilities in
   `tailscale status --json` for the `funnel`, `https`, and `funnel-ports` capabilities.
   ([Serve CLI status docs](https://tailscale.com/docs/reference/tailscale-cli/serve#get-the-status);
   [LocalAPI serve-config](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/serve.go#L26-L84);
   [status types](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnstate/ipnstate.go#L248-L340))
2. **Reuse your own handler if it already exists.** Identify TailCloud's entry by its
   configured path and loopback target; if it is present and `AllowFunnel[host:port]` is
   true, re-verify reachability instead of creating a second mount. Adding a handler is a
   read-modify-write operation.
3. **Prefer a port not present in `TCP` or `AllowFunnel`.** On this reference host Serve is
   already private on 443 and 8443, so the only free Funnel port is `10000`; public URLs will
   include `:10000`. ([Funnel docs](https://tailscale.com/docs/features/tailscale-funnel#requirements-and-limitations);
   [port default](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_v2.go#L1417-L1451);
   [live local check](#scope-and-method))
4. **If no allowed port is free, stop and ask the user.** Do not turn a Serve-private port
   public just to make room: adding Funnel on that `host:port` exposes every existing mount
   on that port, not only TailCloud's path. Sharing a port is only non-expanding if that port
   is already public Funnel for the user's own service, and even then it couples TailCloud's
   URL to that service; a dedicated port is the safer product default. ([whole-port
   consequence above](#funnel-ownership-is-per-hostport-and-it-publicizes-the-whole-port))
5. **Avoid backend-listener collisions independently.** Tailscale listens on the selected
   port on the node's tailnet address (or all interfaces for a privileged port on sandboxed
   macOS); the app's backend should listen on an unrelated loopback port (explicitly
   `127.0.0.1`), not on 443/8443/10000. If binding the selected port fails, the daemon logs
   and retries with backoff rather than returning a configuration error; probe the public URL
   after setup and fall back to another allowed port if it never comes up. ([listener bind/retry](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/serve.go#L196-L264);
   [sandboxed privileged-port bind](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/serve.go#L221-L229);
   [proxy target docs and base research §2](tailscale-transport-facts.md#2-serve))
6. **Write the whole config with optimistic concurrency.** The CLI does GET, edits the
   returned `ServeConfig`, and sets it back carrying the ETag; the LocalAPI POST requires
   `If-Match` with that ETag and returns `412 Precondition Failed` if another writer changed
   the config. Passing an empty ETag skips the check and overwrites the entire config, so a
   direct LocalAPI client must carry the ETag and retry on conflict. ([LocalAPI
   serve-config](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/serve.go#L46-L84);
   [`SetServeConfig` ETag semantics](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/serve.go#L346-L387);
   [CLI conflict message](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_v2.go#L537-L551))
7. **Use a unique mount path.** `--set-path` mounts under a path (e.g. `/s`) and Serve strips
   the mount prefix before proxying. Setting a handler on the same mount replaces the old
   handler; setting a different mount preserves siblings but, on a Funnel port, makes them
   all public. A unique app prefix avoids colliding with a user's `/` handler. ([`SetWebHandler`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/serve.go#L438-L480);
   [path stripping source](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/serve.go#L1367-L1381);
   [base research §2](tailscale-transport-facts.md#2-serve))
8. **Remove only your own mount.** Turn it off with the original flags plus `off`, including
   `--set-path`; all original flags are required and the target can be omitted. Omitting
   `--set-path` targets *all* handlers on that port and prompts before deleting more than
   one; a single mount removal cascades Funnel off when no mounts remain on that port. Never
   call `serve reset` or `funnel reset`: both write an empty `ServeConfig` and wipe all
   Serve/Funnel configuration. ([`removeWebServe`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_v2.go#L1552-L1609);
   [`RemoveWebHandler` cleanup](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/serve.go#L547-L575);
   [reset implementation](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_legacy.go#L759-L765);
   [Funnel CLI off docs](https://tailscale.com/docs/reference/tailscale-cli/funnel#turn-tailscale-funnel-off))
9. **Always run in background mode for a service.** Without `--bg`, configuration is stored
   in a foreground IPN-bus session and discarded when that session ends; `--bg` persists it in
   `tailscaled`'s state store and it resumes after reboot/`tailscale down`/`up`. If TailCloud
   crashes after installing a `--bg` Funnel mount, the mount stays installed (and the port
   stays public at the relay) even though the backend is down; clean up explicitly and
   reconcile your entries on startup. ([foreground/background lifecycle](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_v2.go#L492-L512);
   [`ServeConfig.Foreground` comment](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/serve.go#L71-L78);
   [Funnel CLI reboot docs](https://tailscale.com/docs/reference/tailscale-cli/funnel#effects-of-rebooting-and-restarting))

### Example commands on the reference host

```shell
# Backend should bind explicitly to 127.0.0.1:<appPort>; choose 10000 because 443/8443 are Serve-private.
tailscale funnel --bg --yes --https=10000 --set-path=/s http://127.0.0.1:8787
tailscale funnel status --json

# Remove only TailCloud's mount (all original flags; target omitted).
tailscale funnel --https=10000 --set-path=/s off
```

The first invocation on a tailnet that lacks Funnel/HTTPS approval will still enter the
interactive enablement flow despite `--yes`; `--yes` only suppresses the multi-handler delete
prompt. ([source above](#the-first-run-approval-is-not-headless))

**If all three allowed ports are already in use**, options are: ask the user to free or
reconfigure one; use a different host; or run TailCloud as its own `tsnet` node with
`ListenFunnel`, which has its own ServeConfig and node name (at the cost of a second Tailscale
node and its own auth). `tsnet` is an architectural alternative, not a way to reuse the
user's existing node. ([tsnet `ListenFunnel`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/tsnet/tsnet.go#L1641-L1670);
  [tsnet docs](https://tailscale.com/docs/features/tsnet))

---

## 3. URL shape and stability

- **FACT:** The public URL is built from the node's MagicDNS FQDN
  `<machine>.<tailnet>.ts.net`; the CLI prints `https://<host>` with `:<port>` appended unless
  the HTTPS port is 443, and appends the mount path from `--set-path`. Therefore port 10000
  yields `https://<machine>.<tailnet>.ts.net:10000/<mount>`. ([`messageForPort`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_v2.go#L1068-L1091);
  [Funnel CLI `--set-path`](https://tailscale.com/docs/reference/tailscale-cli/funnel#use-https-and-http-servers);
  [base research §1](tailscale-transport-facts.md#1-funnel))
- **FACT:** Funnel can only use names in the tailnet's `ts.net` domain; custom domains are
  not supported. A CNAME to a `.ts.net` Funnel name fails TLS because the certificate and
  SNI routing are for the `.ts.net` name. ([Funnel docs, limitations](https://tailscale.com/docs/features/tailscale-funnel#requirements-and-limitations);
  [Tailscale issue #16478](https://github.com/tailscale/tailscale/issues/16478))
- **FACT (source nuance — do not rely on):** the source contains a "BYO Funnel domain" ACME
  path (`isBYOFunnelDomain`) that can issue a certificate for a non-`ts.net` SNI name on
  `:443` via TLS-ALPN-01 when Funnel TLS termination is configured. This is not documented
  in the Funnel docs, which still state `ts.net`-only names; treat custom domains as
  unsupported/UNCERTAIN for v1 and do not design links around it. ([`isBYOFunnelDomain`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/feature/acme/cert.go#L307-L363);
  [Funnel docs limitation](https://tailscale.com/docs/features/tailscale-funnel#requirements-and-limitations))
- **FACT:** Machine names feed MagicDNS; changing a machine name changes its MagicDNS FQDN.
  A tailnet DNS name can be switched between its default random `tail<ID>.ts.net` and a
  randomized name, but doing so can break existing MagicDNS/HTTPS/share links; after a
  randomized name has been used for HTTPS certificates it cannot be regenerated, only switched
  back to the default. ([MagicDNS docs, "Assigning and editing machine names"](https://tailscale.com/docs/features/magicdns#assigning-and-editing-machine-names);
  [Tailnet names docs, "Generate a new tailnet DNS name"](https://tailscale.com/docs/concepts/tailnet-name#generate-a-new-tailnet-dns-name))
- **INFERENCE:** Public link stability depends on the user not renaming the device or tailnet
  and on the device retaining its Tailscale identity. TailCloud should persist the URL it
  generated and detect FQDN changes (and recreate the Funnel entry after a machine rename);
  old links cannot be guaranteed to survive a rename.

---

## 4. TLS certificates and Certificate Transparency exposure

- **FACT:** In Funnel HTTPS reverse-proxy mode, Tailscale's daemon on the node terminates TLS
  using an automatically provisioned certificate; the Funnel relay only forwards encrypted
  TCP and cannot decrypt the traffic. ([Funnel docs, "How Funnel works"](https://tailscale.com/docs/features/tailscale-funnel#how-funnel-works);
  [Funnel CLI docs, "Use HTTPS and HTTP servers"](https://tailscale.com/docs/reference/tailscale-cli/funnel#use-https-and-http-servers))
- **FACT:** Enabling HTTPS publishes the full machine FQDN (machine name plus tailnet DNS
  name) in the public Certificate Transparency ledger; Tailscale warns not to enable HTTPS if
  machine names contain sensitive information. The tailnet name can be randomized so that the
  certificate domain does not expose an organization name, email address, or GitHub username,
  but the machine name is still public. ([Enabling HTTPS, "Machine names in the public
  ledger"](https://tailscale.com/docs/how-to/set-up-https-certificates#machine-names-in-the-public-ledger))
  **COULD NOT VERIFY:** whether Funnel-specific certificate issuance differs from `tailscale
  cert` in what it logs; the HTTPS docs describe the same certificate/CT model and warn that
  only devices where certificates are obtained have names in the ledger.
- **FACT:** Certificates have a 90-day lifetime; the daemon-managed ACME path issues and
  renews certificates automatically, with renewal checks around two-thirds of lifetime (or
  ACME renewal-info timing), unlike `tailscale cert` files which the user must renew. Funnel
  therefore does not require TailCloud to manage certificate files. ([Enabling HTTPS,
  "Provision TLS certificates"](https://tailscale.com/docs/how-to/set-up-https-certificates#provision-tls-certificates-for-your-devices);
  [renewal timing](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/feature/acme/cert.go#L287-L305);
  [Funnel CLI automatic TLS](https://tailscale.com/docs/reference/tailscale-cli/funnel#use-https-and-http-servers))
- **FACT:** Public DNS for a new Funnel name can take up to 10 minutes to appear, and
  frequent certificate requests can hit Let's Encrypt rate limits and force a wait of up to
  34 hours. Avoid certificate churn from repeated renames/reconfigurations and do not promise
  instant link availability on first enable. ([Funnel docs, troubleshooting and warning](https://tailscale.com/docs/features/tailscale-funnel#troubleshooting);
  [Enabling HTTPS rate-limit note](https://tailscale.com/docs/how-to/set-up-https-certificates#provision-tls-certificates-for-your-devices))
- **FACT:** Funnel hides the host's IP from recipients because public DNS points at the
  Funnel relay, not the device; the relay proxies over Tailscale. This is privacy-preserving
  for the host IP but does not hide the FQDN from CT or from recipients. ([Funnel docs,
  "How Funnel works"](https://tailscale.com/docs/features/tailscale-funnel#how-funnel-works))

**Product consequence:** TailCloud links will expose the user's device name and tailnet DNS
name in the URL and in public CT. Warn users before enabling HTTPS/Funnel if their machine
name is personal or identifying; suggest a neutral device name (and optionally a randomized
tailnet name). Do not promise custom-domain links via Funnel for v1.

---

## 5. Bandwidth, capacity, beta status and terms limits

### Bandwidth: documented limit, no published number

- **FACT:** The Funnel docs state: "Traffic sent over a Funnel is subject to non-configurable
  bandwidth limits." They do not state a numeric rate, monthly allowance, connection count, or
  request/upload-size limit. ([Funnel docs, "Requirements and limitations"](https://tailscale.com/docs/features/tailscale-funnel#requirements-and-limitations))
- **COULD NOT VERIFY:** No concrete Funnel bandwidth number was found in the Funnel docs,
  `tailscale funnel` CLI docs, pricing page, Terms of Service, Acceptable Use Policy, or
  Special Terms. A search of those pages found "bandwidth" only in the Funnel limitation
  sentence; the pricing page and ToS discuss seats/plans, not Funnel throughput or transfer
  caps. ([Pricing](https://tailscale.com/pricing); [Terms of Service](https://tailscale.com/terms);
  [Acceptable Use Policy](https://tailscale.com/tailscale-aup);
  [Special Terms](https://tailscale.com/special-terms))
- **FACT (Tailscale maintainer statement):** In Tailscale issue #21994, a Tailscale
  contributor wrote that every Funnel byte passes through Tailscale's Funnel relay servers,
  that "that path is rate limited, and the limit is not configurable", and that "Funnel is
  meant for low-volume public access: a demo, a webhook receiver, a static page, or a one-off
  file share." The same thread's closing stated sustained video streaming is outside that
  use. ([tailscale/tailscale issue #21994](https://github.com/tailscale/tailscale/issues/21994))
- **FACT (user measurements, not a specification):** Independent issue reports describe
  highly variable Funnel throughput (roughly 0.5–10 Mbps in one Frankfurt ingress report;
  tens of KB/s in another), far below direct tailnet throughput; these are measurements of
  specific paths/times, not published limits. Plan capacity for low, variable throughput and
  test from the target user's region. ([issue #22576](https://github.com/tailscale/tailscale/issues/22576);
  [issue #22486](https://github.com/tailscale/tailscale/issues/22486);
  [issue #21994](https://github.com/tailscale/tailscale/issues/21994))
- **FACT:** Funnel is in **beta** and available on all plans; Tailscale's release-stage
  policy says beta features are for testing, may have breaking changes with some warning, and
  have "no technical support obligations" (service warranties not applicable). ([Funnel docs
  note](https://tailscale.com/docs/features/tailscale-funnel); [Release stages](https://tailscale.com/docs/reference/tailscale-release-stages))

### Terms that matter to a shipped consumer product

- **FACT:** Tailscale's Personal plan is free and "only suitable for non-commercial use of
  Tailscale"; business use is auto-enrolled in a paid trial/plan. The Terms grant use "solely
  for your own personal use or internal business purposes (as applicable depending on your
  Plan)" and prohibit commercially exploiting, reselling, or renting the Services. ([Pricing
  FAQ](https://tailscale.com/pricing); [Terms of Service §2.1, §2.3](https://tailscale.com/terms))
- **FACT:** The Acceptable Use Policy prohibits "excessive, bulk activity" such as spam and
  "interfering with, disrupting, or creating an undue burden on the Tailscale Solution or the
  networks, servers, systems or services connected to" it, and gives Tailscale discretion to
  suspend or terminate accounts. ([Acceptable Use Policy](https://tailscale.com/tailscale-aup))
- **FACT:** The Services are provided "as is" and "as available" with a warranty disclaimer;
  the SLA's listed core systems (website/docs, admin console, API, coordination server, DERP
  relay servers, package server) do not include Funnel ingress, and beta features have no
  service-warranty obligation. ([Terms §8.3](https://tailscale.com/terms);
  [Service Level Agreement](https://tailscale.com/legal/sla);
  [Release stages](https://tailscale.com/docs/reference/tailscale-release-stages))
- **UNCERTAIN / risk flag:** TailCloud is a commercial product that would rely on each user's
  own Tailscale account and Funnel relay service. Whether a given user's file-sharing activity
  is "personal use" under the free Personal plan, and whether TailCloud's commercial offering
  or traffic levels are compatible with the AUP, requires legal/product review of Tailscale's
  terms; do not assume free-plan Funnel traffic is a commercially safe, SLA-backed transport.
  The Terms also prohibit developing or commercializing a product that competes with the
  Services, which is worth reviewing with counsel given TailCloud's positioning. ([Terms
  §2.3](https://tailscale.com/terms); [Pricing FAQ](https://tailscale.com/pricing))

**Product consequence:** treat Funnel as a best-effort, low-throughput, beta public edge, not
as a CDN/file-transfer backbone. Cap file sizes/concurrency, show clear upload/download
progress and retry semantics, avoid promising a transfer speed, and have a fallback transport
decision for large files or heavy usage. There is no published numeric cap to design against.

---

## 6. Offline, sleeping, logged-out and rebooted hosts

- **FACT:** A recipient can access a Funnel resource only while the device is online, the
  service is running, and Funnel is running. Funnel is for ephemeral sharing; the URL is
  stable, but availability is not. ([Funnel vs. sharing devices](https://tailscale.com/docs/reference/funnel-vs-sharing);
  [Funnel docs, "How Funnel works"](https://tailscale.com/docs/features/tailscale-funnel#how-funnel-works))
- **FACT:** With `--bg`, Funnel "runs persistently in the background until you turn it off";
  after reboot or `tailscale down`/`tailscale up`, it automatically resumes sharing. Without
  `--bg`, the user must restart Funnel after reboot or Tailscale restart. ([Funnel CLI docs,
  "Effects of rebooting and restarting"](https://tailscale.com/docs/reference/tailscale-cli/funnel#effects-of-rebooting-and-restarting))
- **INFERENCE (crash/stale mount):** Because `--bg` configuration lives in `tailscaled`, an
  app crash does not remove its Funnel mount. The port remains enabled at the relay while the
  backend is unreachable; the app must reconcile/clean up its own entries on startup. ([`ServeConfig` persistence](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/serve.go#L53-L85);
  [background mode lifecycle](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_v2.go#L492-L512))
- **FACT:** Tailscale runs in different session contexts by OS: on Linux `tailscaled` is a
  system daemon and remains available when no user is logged in; on macOS the client runs
  within the user login session (running it as a standalone system daemon is not currently
  supported); on Windows the client runs within the user login session by default and
  disconnects when the user signs out or the device restarts until a user logs in again. On
  Windows, unattended mode (`tailscale set --unattended=true`, the tray setting, or the
  `UnattendedMode` policy) keeps Tailscale running after logout/restart, and the account that
  enabled it owns the configuration; other users cannot switch profiles or change
  configuration while it is enabled. ([Keep Tailscale running when I'm not logged in](https://tailscale.com/docs/how-to/run-unattended);
  [macOS variants comparison](https://tailscale.com/docs/concepts/macos-variants))
- **FACT:** Tailscale recommends disabling key expiry for unattended/always-on devices that
  must stay connected; by default node keys expire after 180 days and require interactive
  re-authentication. ([Unattended docs, "Manage key expiry"](https://tailscale.com/docs/how-to/run-unattended#manage-key-expiry))
- **INFERENCE:** Sleep/suspend and network loss stop `tailscaled`/the backend and therefore
  stop public requests; Tailscale's docs do not say that Funnel queues or buffers requests,
  and a recipient's request fails while the host is asleep. When the host wakes and
  `tailscaled` reconnects, a persisted `--bg` Funnel configuration should resume with the same
  URL, but the docs do not explicitly describe a sleep/wake case; test on the target OS.
  ([Funnel availability requirement](https://tailscale.com/docs/reference/funnel-vs-sharing);
  [`--bg` persistence](https://tailscale.com/docs/reference/tailscale-cli/funnel#effects-of-rebooting-and-restarting))
- **UNCERTAIN:** The exact HTTP error a recipient sees when the host is offline or the local
  backend is down is not documented. Tailscale issue reports show HTTP 502 in several
  backend-unavailable/tunnel-not-forwarding cases; treat 502/503/timeout as expected failure
  modes and do not rely on a specific status page. ([issue #11849](https://github.com/tailscale/tailscale/issues/11849);
  [issue #12105](https://github.com/tailscale/tailscale/issues/12105))
- **INFERENCE (app down while tailscaled up):** If TailCloud uses a `--bg` Funnel mount and
  then the app stops/crashes, the tailscaled-side Funnel configuration remains; requests
  reach the relay and fail at the dead backend. TailCloud must health-check its backend,
  reconcile stale entries on startup, and remove its mount on clean uninstall. ([ServeConfig
  persistence](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/serve.go#L53-L85);
  [foreground/background lifecycle](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_v2.go#L492-L512))

**Product consequence:** a public link is not an always-on service. Recipients can hit dead
links whenever the user's machine sleeps, loses network, logs out (macOS/Windows), or
Tailscaled is stopped. Onboarding should explain this, and the host app should offer
keep-awake/autostart guidance, Windows unattended mode where appropriate, and clear "host is
offline" status to the link owner. Do not build a paid "24/7 download link" promise on a
consumer laptop with Funnel alone.

---

## 7. CGNAT and IPv6

- **FACT:** Funnel requires no port forwarding, public DNS records, or public IP address on
  the device; public DNS resolves the Funnel name to a Funnel relay server, and the relay
  establishes a TCP proxy to the device over Tailscale. Tailscale also supports connections
  over IPv4 or IPv6, with and without NAT, multi-layer NAT, or CGNAT. ([Share a local
  development server with the internet](https://tailscale.com/docs/use-cases/application-testing/share-local-dev-server-with-internet);
  [Funnel docs, "How Funnel works"](https://tailscale.com/docs/features/tailscale-funnel#how-funnel-works);
  [Tailscale IPv6 support](https://tailscale.com/docs/concepts/ipv6);
  [IPv4 vs. IPv6 FAQ](https://tailscale.com/docs/reference/faq/ipv6))
- **INFERENCE:** A host behind ISP CGNAT is not a blocker for Funnel: the public side enters
  Tailscale's relay, and the host only needs its normal outbound Tailscale connectivity. The
  Funnel docs do not use the word "CGNAT" for this case, but the documented no-public-IP /
  no-port-forwarding model implies it.
- **FACT:** Tailscale's own overlay addresses use the CGNAT range `100.64.0.0/10`; on Linux
  the client installs a drop rule for that range, which can conflict with an ISP/VPN/LAN
  that also uses `100.64.0.0/10`. The `disable-linux-cgnat-drop-rule` node attribute disables
  the rule, with a spoofing-risk tradeoff. This is separate from ISP CGNAT, but relevant to a
  consumer-host environment. ([CGNAT interoperability](https://tailscale.com/docs/reference/cgnat-interoperability);
  [What are these 100.x.y.z addresses?](https://tailscale.com/docs/concepts/tailscale-ip-addresses))
- **UNCERTAIN (IPv6 ingress):** Official Funnel docs do not state whether public Funnel
  ingress publishes A and AAAA records or supports IPv6-only recipients. A Tailscale issue
  report about intermittent A-record NXDOMAIN states that the Funnel hostname's AAAA record
  continued to resolve, which is evidence that Funnel names can have AAAA records but not a
  documented guarantee. A Tailscale host does not need public IPv6 because the public
  connection terminates at Tailscale's relay; recipient-side IPv6-only access should be
  tested rather than promised. ([issue #20892](https://github.com/tailscale/tailscale/issues/20892);
  [Tailscale IPv6 support](https://tailscale.com/docs/concepts/ipv6))

**Product consequence:** TailCloud generally does not need router setup or a public IP for a
CGNAT user, which is a major onboarding advantage. Do not assume IPv6-only recipient support
without testing; a dual-stack relay/DNS path or IPv4 fallback is prudent until verified.

---

## 8. Automating `tailscale funnel` by OS (CLI and LocalAPI)

### OS matrix

| OS | CLI entry point | LocalAPI transport | Permissions/notes |
|---|---|---|---|
| **Linux** | `tailscale` on `$PATH`; on this host `/usr/sbin/tailscale` | Unix socket `/run/tailscale/tailscaled.sock` (default in source is `/var/run/tailscale/tailscaled.sock`; packaged unit uses `/run/...`) | Write requires root, the daemon's UID if non-root, or the configured operator. `tailscale set --operator=<unix-user>` lets a non-root user manage Serve/Funnel **port targets** without `sudo`; serving files/directories/Unix sockets still requires root. `--socket=<path>` selects a non-default daemon socket. ([CLI location](https://tailscale.com/docs/reference/tailscale-cli); [base research §6](tailscale-transport-facts.md#6-host-service-on-linux); [operator docs](https://tailscale.com/docs/reference/tailscale-cli#set); [paths](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/paths/paths.go#L53-L92)) |
| **Windows** | `tailscale.exe` in Command Prompt; official unattended docs show `C:\Program Files\Tailscale\tailscale.exe` | Named pipe `\\.\pipe\ProtectedPrefix\Administrators\Tailscale\tailscaled` | Port forwarding does not require an Administrator console; serving file/dir/Unix socket does. The pipe is under the admin-only creation prefix, and the server allows the current user (or SYSTEM) to connect; other users are blocked by the current-user check, including in server/unattended mode. No Unix `--operator` flag; Windows uses its own user model. `--unattended` (`tailscale set --unattended=true`) keeps Tailscale running after logout/restart and makes the enabling user the config owner. ([CLI location](https://tailscale.com/docs/reference/tailscale-cli); [Unattended docs and path](https://tailscale.com/docs/how-to/run-unattended); [pipe/permissions source](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnserver/server.go#L336-L356); [current-user check](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/local.go#L5178-L5210); [default pipe path](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/paths/paths.go#L53-L58)) |
| **macOS** | Standalone app can install a launcher at `/usr/local/bin/tailscale`; App Store bundle CLI is `/Applications/Tailscale.app/Contents/MacOS/Tailscale`; scripts should set `TAILSCALE_BE_CLI=1` to avoid launching the GUI | Sandboxed GUI variants use loopback TCP plus a proof token, not a Unix socket: `/Library/Tailscale/ipnport`, `sameuserproof-$port` (read-write; root/admin group on macsys), `sameuserproof-ro-$port` (read-only for other local users); App Store variant's CLI discovers the token via `lsof` against the extension. | Forwarding a port does not require root; serving file/dir/Unix socket does. On sandboxed macOS, LocalAPI rejects ServeConfig changes containing path handlers or Unix socket targets (except an env override); port proxies are allowed. macOS Tailscale runs in the user login session and does not run before login; the open-source `tailscaled` variant can run before login and is the variant the comparison table lists as supporting Funnel. ([CLI location](https://tailscale.com/docs/reference/tailscale-cli); [macOS variants](https://tailscale.com/docs/concepts/macos-variants); [LocalAPI authorization](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/serve.go#L92-L125); [macOS proof files](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket_darwin.go#L315-L360); [App Store token lookup](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket_darwin.go#L448-L505); [unattended/session docs](https://tailscale.com/docs/how-to/run-unattended)) |
| **iOS / Android** | No CLI support | n/a | Funnel requires a platform that can run the Tailscale CLI; phones are not host candidates. ([CLI docs](https://tailscale.com/docs/reference/tailscale-cli); [Funnel docs](https://tailscale.com/docs/features/tailscale-funnel#requirements-and-limitations)) |

- **UNCERTAIN (macOS Funnel support conflict):** The Funnel docs' limitation says macOS
  Funnel requires an open-source Tailscale variant, and the macOS comparison table lists
  Funnel as "no" for both App Store and Standalone and "yes" only for open-source `tailscaled`.
  The Funnel CLI warning also says App Store/Standalone can "use Funnel to share ports but not
  files or directories"; source supports privileged-port binding and port-only LocalAPI
  config on sandboxed macOS, and an App Store issue report shows a Funnel port proxy on 443.
  For TailCloud's port-proxy-only design, current source and issue evidence suggest port
  Funnel may work on sandboxed macOS variants, but the documented support is contradictory;
  verify on the target variant before promising macOS support, or require/document the
  open-source variant. ([Funnel docs limitation](https://tailscale.com/docs/features/tailscale-funnel#requirements-and-limitations);
  [macOS variants comparison](https://tailscale.com/docs/concepts/macos-variants); [Funnel CLI
  warning](https://tailscale.com/docs/reference/tailscale-cli/funnel#use-https-and-http-servers);
  [sandboxed bind](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/serve.go#L221-L229);
  [issue #20739](https://github.com/tailscale/tailscale/issues/20739))

### Automation surface and gotchas

- **FACT:** Prefer the CLI for normal use: it performs the capability checks, the interactive
  enablement flow, URL formatting, and the read-modify-write of `ServeConfig` with ETag
  conflict reporting. Use LocalAPI directly only if you can reproduce that behavior. ([`runServeCombined`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_v2.go#L375-L571);
  [LocalAPI serve-config](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/serve.go#L26-L84))
- **FACT:** Direct LocalAPI endpoints useful to an app:
  - `GET /localapi/v0/serve-config` → current `ServeConfig` plus `Etag` header;
  - `POST /localapi/v0/serve-config` with full JSON config and `If-Match: <etag>` → update,
    `412` on conflict;
  - `POST /localapi/v0/query-feature?feature=funnel` → enablement instructions/URL, no
    mutation;
  - `GET /localapi/v0/status` (via the CLI/Go client) for `Self` capabilities/FQDN.
  ([`serveServeConfig`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/serve.go#L26-L84);
  [`serveQueryFeature`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L1626-L1670);
  [LocalAPI handler map](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L76-L115);
  [LocalAPI client `GetServeConfig`/`SetServeConfig`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/serve.go#L17-L64))
- **FACT:** The LocalAPI is explicitly not a stable public API: `/localapi/v0/` paths are
  described as "not necessarily stable APIs" and an "internal implementation detail"; the
  Go client's `GetServeConfig`/`SetServeConfig` carry an API-maturity warning that they may
  change between releases. Pin/feature-detect the Tailscale client version and treat both CLI
  JSON and LocalAPI as version-sensitive. ([LocalAPI stability comment](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L315-L323);
  [client maturity note](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/serve.go#L17-L23))
- **FACT:** Error conditions the app should handle: missing `funnel` attribute, HTTPS not
  enabled, port not in the allowed capability set, Shields Up enabled (setting a Funnel
  ServeConfig is rejected with `Unable to turn on Funnel while shields-up is enabled`, and
  enabling Shields Up while Funnel is on is rejected), and ETag conflict (`Another client is
  changing the serve config; please try again.`). ([`setServeConfigLocked`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/serve.go#L359-L368);
  [`CheckFunnelPort`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/serve.go#L681-L759);
  [CLI ETag message](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_v2.go#L537-L551))
- **FACT:** `tailscale status --json` includes `Self.CapMap`/`Self.Capabilities` with
  `funnel`, `https`, and the `funnel-ports` URL; the local check confirms this shape. Parse
  the capability/port set rather than assuming only the three documented ports if you want
  forward compatibility. ([status JSON types](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnstate/ipnstate.go#L248-L340);
  [local check](#scope-and-method))

**Automation bottom line:** TailCloud can automate port/capability detection, port choice,
Funnel mount creation/update/removal, URL construction, and status polling. It cannot
headlessly approve the first Funnel/HTTPS/policy enablement, make the host stay online
through sleep/logout, or obtain a custom domain/arbitrary port.

---

## 9. Access controls that can sit on top of Funnel

- **FACT:** Funnel is public: anyone with the URL can access the shared service. Tailscale
  tailnet access controls do not apply to Funnel public visitors; the `funnel` node attribute
  only controls which tailnet nodes/users may enable Funnel in the first place. ([Funnel vs.
  sharing devices](https://tailscale.com/docs/reference/funnel-vs-sharing); [Funnel docs,
  "Access controls"](https://tailscale.com/docs/features/tailscale-funnel#access-controls))
- **FACT:** Funnel requests do not receive `Tailscale-User-*` identity headers. Serve's
  identity-header code returns early for Funnel traffic and marks it with
  `Tailscale-Funnel-Request: ?1`; `X-Forwarded-For` is set to the original public source
  address rather than a tailnet identity. Do not treat any of these as authentication. ([Serve
  identity-header docs](https://tailscale.com/docs/features/tailscale-serve#identity-headers);
  [`addTailscaleIdentityHeaders`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/serve.go#L1229-L1260);
  [base research §4](tailscale-transport-facts.md#4-tailnet-identity-at-the-local-app))
- **FACT:** Funnel has no built-in authentication, per-link expiry, password, or request-rate
  limiting/ACL feature; Tailscale issue #13809 is an open feature request for Funnel
  rate-limiting/ASN filtering. The only built-in scarcity is the (unpublished) relay
  bandwidth limit. ([Funnel vs. sharing](https://tailscale.com/docs/reference/funnel-vs-sharing);
  [issue #13809](https://github.com/tailscale/tailscale/issues/13809); [issue #21994](https://github.com/tailscale/tailscale/issues/21994))
- **INFERENCE:** All of TailCloud's link safety must live in the app behind Funnel: high-entropy
  unguessable share tokens, expiry, revocation, optional password with a memory-hard KDF and
  rate limiting, per-link usage caps, per-IP/per-token request limits, upload size/quota
  limits, content-type/extension allowlists, quarantine of uploads, malware scanning,
  no directory listings, constant-time token comparison, path-traversal protection, security
  headers, and audit logging. Bind the backend to `127.0.0.1` and do not trust client-supplied
  identity headers. ([Funnel public-access model](https://tailscale.com/docs/features/tailscale-funnel#how-funnel-works);
  [Serve header stripping](https://tailscale.com/docs/features/tailscale-serve#identity-headers))
- **FACT (available overlay options):** A local identity-aware proxy or web auth layer (for
  example an OAuth/OIDC proxy) can sit behind Funnel if recipients are expected to
  authenticate, and app-level signed/password links remain the only option for the
  no-account recipient flow. Tailnet-only admin/private UI should stay on a separate Serve
  port (where Tailscale identity headers/ACLs work), not on the public Funnel port. ([Serve
  identity headers](https://tailscale.com/docs/features/tailscale-serve#identity-headers);
  [Funnel vs. sharing](https://tailscale.com/docs/reference/funnel-vs-sharing))
- **INFERENCE (port exposure):** Because Funnel is per `host:port`, the safest topology is a
  dedicated Funnel port with a single TailCloud handler and mount path. Never enable Funnel
  on a port that also serves unrelated private Serve apps; all mounts on that port become
  reachable by anyone who knows the Funnel hostname. ([whole-port
  consequence](#funnel-ownership-is-per-hostport-and-it-publicizes-the-whole-port))

---

## 10. Bottom line for TailCloud v1

- **What the app can automate:** detect node FQDN/capabilities/allowed ports and existing
  Serve/Funnel entries; choose a free allowed port (10000 on the reference host); add,
  update and remove its own background HTTPS reverse-proxy mount via CLI or LocalAPI with
  ETag; construct and verify the public URL; poll status; implement its own token/link access
  controls. ([§2](#choosing-and-managing-a-port-without-taking-over-the-users-services);
  [§8](#8-automating-tailscale-funnel-by-os-cli-and-localapi))
- **What it cannot automate:** first-run Funnel policy/HTTPS approval (browser/admin action;
  `--yes` does not skip it); host availability while asleep/logged out; bandwidth or uptime
  guarantees; arbitrary ports or custom domains; tailnet ACLs or Tailscale identity for
  public visitors; making a partially used port public without exposing the other mounts on
  it. ([§1](#1-enabling-funnel-for-an-ordinary-user); [§5](#5-bandwidth-capacity-beta-status-and-terms-limits);
  [§6](#6-offline-sleeping-logged-out-and-rebooted-hosts); [§9](#9-access-controls-that-can-sit-on-top-of-funnel))
- **Shipped-product risks to resolve in the spec:** (1) Funnel is beta, bandwidth-limited
  without a published number, and explicitly aimed at low-volume/one-off sharing — not a
  reliable large-file transfer service; (2) free Personal-plan/ToS commercial-use and AUP
  compatibility needs review; (3) macOS/Windows session/logout and sleep mean links are not
  always-on; (4) CT publishes the user's device/tailnet names; (5) macOS Funnel variant
  support is documented inconsistently; (6) the app must protect the whole-port/public
  surface and all link endpoints itself because Funnel provides no auth/ACLs. ([§4](#4-tls-certificates-and-certificate-transparency-exposure);
  [§5](#5-bandwidth-capacity-beta-status-and-terms-limits); [§6](#6-offline-sleeping-logged-out-and-rebooted-hosts);
  [§8](#8-automating-tailscale-funnel-by-os-cli-and-localapi); [§9](#9-access-controls-that-can-sit-on-top-of-funnel))

---

## Sources

### Official Tailscale documentation (last validated date from page where shown)

- [Tailscale Funnel](https://tailscale.com/docs/features/tailscale-funnel) (last validated Jan 20, 2026)
- [tailscale funnel command](https://tailscale.com/docs/reference/tailscale-cli/funnel) (last validated Jan 26, 2026)
- [Tailscale Funnel examples](https://tailscale.com/docs/reference/examples/funnel) (last validated Oct 14, 2025)
- [Funnel vs. sharing devices](https://tailscale.com/docs/reference/funnel-vs-sharing) (last validated Aug 3, 2025)
- [Tailscale Serve](https://tailscale.com/docs/features/tailscale-serve)
- [tailscale serve command](https://tailscale.com/docs/reference/tailscale-cli/serve)
- [Tailscale CLI](https://tailscale.com/docs/reference/tailscale-cli) (last validated Dec 3, 2026)
- [Enabling HTTPS](https://tailscale.com/docs/how-to/set-up-https-certificates) (last validated Dec 10, 2025)
- [MagicDNS](https://tailscale.com/docs/features/magicdns) (last validated Jan 5, 2026)
- [Tailnet names and types](https://tailscale.com/docs/concepts/tailnet-name) (last validated Jan 5, 2026)
- [Share a local development server with the internet](https://tailscale.com/docs/use-cases/application-testing/share-local-dev-server-with-internet) (last validated May 18, 2026)
- [Keep Tailscale running when I'm not logged in to my computer](https://tailscale.com/docs/how-to/run-unattended) (last validated Sep 25, 2026)
- [Three ways to run Tailscale on macOS](https://tailscale.com/docs/concepts/macos-variants) (last validated Jan 5, 2026)
- [Syntax reference for the tailnet policy file](https://tailscale.com/docs/reference/syntax/policy-file) (last validated Apr 8, 2026)
- [Tailscale IPv6 support](https://tailscale.com/docs/concepts/ipv6) (last validated Jan 12, 2026)
- [IPv4 vs. IPv6 FAQ](https://tailscale.com/docs/reference/faq/ipv6) (last validated Jan 5, 2026)
- [CGNAT interoperability](https://tailscale.com/docs/reference/cgnat-interoperability) (last validated Jul 1, 2026)
- [What are these 100.x.y.z addresses?](https://tailscale.com/docs/concepts/tailscale-ip-addresses)
- [Release stages](https://tailscale.com/docs/reference/tailscale-release-stages)
- [tsnet](https://tailscale.com/docs/features/tsnet)

### Terms, policy and pricing

- [Tailscale Terms of Service](https://tailscale.com/terms) (last updated Aug 25, 2026)
- [Tailscale Acceptable Use Policy](https://tailscale.com/tailscale-aup) (last updated Jun 30, 2025)
- [Tailscale Special Terms](https://tailscale.com/special-terms)
- [Tailscale pricing](https://tailscale.com/pricing)

### Tailscale GitHub source at commit `b3c6c81757947c70eb17104a2c5403dfbf3580a5`

- [Funnel enablement and port/access checks — `cmd/tailscale/cli/funnel.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/funnel.go#L139-L162)
- [Serve/Funnel CLI flow, flags and URL formatting — `cmd/tailscale/cli/serve_v2.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_v2.go#L375-L571)
- [Interactive feature enablement — `cmd/tailscale/cli/serve_legacy.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/cmd/tailscale/cli/serve_legacy.go#L797-L877)
- [ServeConfig, SetFunnel, RemoveWebHandler, funnel capability checks — `ipn/serve.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/serve.go#L53-L85)
- [SetServeConfig/ETag and ingress handling — `ipn/ipnlocal/serve.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnlocal/serve.go#L346-L531)
- [LocalAPI serve-config and authorization — `ipn/localapi/serve.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/serve.go#L26-L125)
- [LocalAPI query-feature — `ipn/localapi/localapi.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/localapi/localapi.go#L1626-L1670)
- [`QueryFeatureResponse` — `tailcfg/tailcfg.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/tailcfg/tailcfg.go#L2953-L2984)
- [Local client serve config methods — `client/local/serve.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/client/local/serve.go#L17-L64)
- [Funnel ports nodecap — `tailcfg/nodecap/nodecap.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/tailcfg/nodecap/nodecap.go#L103-L107)
- [BYO Funnel domain ACME path — `feature/acme/cert.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/feature/acme/cert.go#L307-L363)
- [macOS LocalAPI token/proof files — `safesocket/safesocket_darwin.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/safesocket_darwin.go#L315-L360)
- [Windows named-pipe permissions — `safesocket/pipe_windows.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/safesocket/pipe_windows.go#L105-L120)
- [Default socket/pipe paths — `paths/paths.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/paths/paths.go#L53-L92)
- [LocalAPI permissions/current-user check — `ipn/ipnserver/server.go`, `ipn/ipnlocal/local.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/ipn/ipnserver/server.go#L336-L356)
- [tsnet ListenFunnel — `tsnet/tsnet.go`](https://github.com/tailscale/tailscale/blob/b3c6c81757947c70eb17104a2c5403dfbf3580a5/tsnet/tsnet.go#L1641-L1670)

### Tailscale issue tracker (maintainer statements / user reports)

- [Issue #21994 — Funnel rate limited; low-volume use statement](https://github.com/tailscale/tailscale/issues/21994)
- [Issue #22576 — Funnel throughput measurements](https://github.com/tailscale/tailscale/issues/22576)
- [Issue #22486 — Funnel throughput measurements](https://github.com/tailscale/tailscale/issues/22486)
- [Issue #16478 — custom domain CNAME/TLS failure](https://github.com/tailscale/tailscale/issues/16478)
- [Issue #13809 — request for Funnel rate limiting/ASN filtering](https://github.com/tailscale/tailscale/issues/13809)
- [Issue #11849 — 502 reports / Funnel troubleshooting](https://github.com/tailscale/tailscale/issues/11849)
- [Issue #12105 — 502 after session logout](https://github.com/tailscale/tailscale/issues/12105)
- [Issue #20739 — macOS App Store Funnel report](https://github.com/tailscale/tailscale/issues/20739)
- [Issue #20892 — Funnel DNS A/AAAA behavior report](https://github.com/tailscale/tailscale/issues/20892)

### Local checks

- `/usr/sbin/tailscale version` → `1.104.7` (`tailscale commit: fb3b9b2964ace04490fbd65d4f26a0eaf362131f-dirty`)
- `/usr/sbin/tailscale serve status` → 443 and 8443 (tailnet only), both proxying to loopback
- `/usr/sbin/tailscale funnel status` → same entries, nothing public
- `/usr/sbin/tailscale status --json` → FQDN `user-lenovo-thinkpadt430s.tail08cbc4.ts.net.`; capabilities include `funnel`, `https`, `https://tailscale.com/cap/funnel-ports?ports=443,8443,10000`
- `ss -ltn` → no listener on port 10000
- Read-only CLI help for `serve`, `funnel`, `status`, `set`.
