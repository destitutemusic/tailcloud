# Host discovery and identity: existing Tailscale node, fixed port 47800, LocalAPI `whois`

Every TailCloud app stays on the user's existing Tailscale node. A desktop Host serves its app service on a fixed unprivileged TCP port (**47800**) bound only to its Tailscale IPs (plain HTTP inside WireGuard), where `GET /tailcloud/v1/hello` is a small unauthenticated marker and every other request is authenticated by calling LocalAPI `whois` on the TCP source and allowed only for devices owned by members of the Host's own tailnet (shared-in guests and tagged devices rejected). This guarantee applies to the 47800 service; Taildrive file access follows Tailscale policy grants. Desktop Clients discover Hosts by enumerating peers through LocalAPI `status` and probing `<MagicDNSName>:47800`; phones have no LocalAPI and instead learn Hosts from Host-initiated announcements to a listener the mobile app runs on the same port while it is open.

## Considered Options

- **Tailscale Services** — named lookup via `tailscale service list`, but needs tagged hosts, admin-console definition and approval, TCP only, no Funnel, and mobile cannot list them; not zero-config.
- **Serve-only discovery / HTTPS paths** — needs operator/root to write Serve config, collides with existing Serve handlers on 443/8443, and still leaves mobile without LocalAPI.
- **mDNS / DNS-SD** — not advertised on the tailnet; MagicDNS registers hostnames only.
- **Embedded `tsnet` node per app** — avoids the fixed port but adds a second Tailscale node and its own login; kept as the fallback if the mobile listener spike fails.
- **Manual hostname entry** — contradicts auto-discovery.

## Consequences

- Port 47800 must be free on a Host; if taken the Host shows a clear error and does not switch ports (discovery depends on the fixed port). ACLs or a host firewall blocking 47800 simply hide the Host — the client shows "No hosts found" with a hint.
- Authorization scope on 47800: devices owned by members of the Host's own tailnet only. Shared-in devices from another tailnet and tagged devices are rejected in v1. Tailnet Link Request callers appear in host logs and alerts under their Tailscale name (`LoginName`); public Share Link logs use the trusted `X-Forwarded-For` Recipient IP. An admin who explicitly grants tagged devices on Taildrive is outside TailCloud's enforcement.
- Client side: WireGuard plus the MagicDNS name tie the peer to a tailnet node; desktop Clients can additionally `whois` the Host. Mobile trusts that connection and pins the Host's node id from the first hello, asking the user to confirm if the id for a name changes.
- Probes use a ~800 ms timeout and run at app start, on Tailscale peer-state change, and on a slow (~30 s) timer. The Host list is memory-only; an unreachable Host stays listed as Offline (last seen) rather than disappearing; a peer that does not answer the hello marker is ignored.
- The mobile listener exists only while the app is open in the foreground; the Host announces to it on startup, on Tailscale peer-state change and every ≈30 s by POSTing the same `/tailcloud/v1/hello` marker (app id, protocol version, role `host`, display name, node id, MagicDNS name) to the mobile device's Tailscale IP on 47800. Announcements are unauthenticated presence only; Link Requests still require the 47800 `whois` gate. This needs a device spike on iOS and Android with explicit pass/fail exit criteria before being relied on (`tsnet` is the fallback).
- Probing reveals TailCloud's presence to tailnet peers (the hello marker is readable by any tailnet member); keep the response minimal and rate-limit probes.
