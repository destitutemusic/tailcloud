# Tailscale terms and architecture for a hosted TailCloud host node

**Date:** 2026-12-31
**Ticket:** destitutemusic/tailcloud#55
**Status:** Research notes for the hosted-storage decision. **Not legal advice.** This reports what Tailscale's published terms and documentation say; interpretation questions are flagged for a lawyer.

## Bottom line

- No clause in Tailscale's Terms of Service, Acceptable Use Policy or public documentation expressly permits *or* forbids a third party operating a paid node inside a customer's tailnet. The licence in the Terms runs to the Tailscale customer and its Permitted Users, "solely for your own personal use or internal business purposes"; Tailscale's own documentation contemplates "contractors" being invited to a tailnet.[35][45]
- The permitted shape is therefore the customer's: the customer contracts with Tailscale, owns the tailnet and the node, and authorises the operator as a Permitted User or by giving the operator a credential the customer generated. What would block the model is the operator selling or renting *use of Tailscale*, or using its own tailnet as the product being rented.[35][38]
- If the operator wants to resell Tailscale, manage customers' Tailscale accounts, or be the party contracting for the Tailscale service, the only Tailscale instrument found is the Channel Partner Agreement (Reseller/MSP), which requires a signed Purchasing Document and imposes substantial obligations.[38][39]
- Technically, a **customer-owned tagged node** is the clean fit: the customer's admin generates a tagged, pre-approved, non-ephemeral auth key (or an OAuth `auth_keys` credential); the node is owned by the customer's tailnet, does not take a user seat, counts as one tagged resource, and the customer can delete it at any time.[40][41][43]
- Funnel is available on every plan but is **beta**, has non-configurable bandwidth limits with no published number, is `.ts.net`-only, listens only on 443/8443/10000, and is documented as best for temporary sharing. Tailscale's SLA excludes pre-release features, so a paid service should not promise Funnel-dependent throughput or uptime.[49][50][55]
- The threat model changes sharply. TailCloud v1 trusts the Host OS, adds no encryption beyond the OS, and treats a compromised host as out of scope; when the host is the operator's machine, the operator becomes the trust anchor for plaintext files, link tokens and logs, and the customer cannot verify that trust.[61] Under UK GDPR the operator is likely a processor (or a controller if it sets purposes), which requires a written data-processing contract with the customer.[58]

## Scope and method

- Primary sources are Tailscale's legal pages, pricing/plan FAQ, documentation, changelog and blog, fetched on 2026-12-31. Page text is saved under the report's `pages/` directory and verbatim quotes are attached to each source in the shared ledger.
- Tailscale's Terms of Service were last updated 2026-08-25.[35]
- The Acceptable Use Policy is dated 2025-06-30 and the Channel Partner Agreement 2025-01-31.[36][38]
- The Funnel page was last validated 2026-01-20 and the Taildrive page 2026-01-05.[49][24]
- Pricing and product descriptions are a snapshot and Tailscale reserves the right to change plans and fees.[35]

## 1. What the terms permit and restrict

### 1.1 The licence is the customer's, for its own use

- The Terms grant the customer and its Permitted Users access to the Services "solely for your own personal use or internal business purposes", including a limited, revocable, non-transferable licence to install the client software on endpoints.[35]
- "Permitted User" means "an individual human who is authorized by Customer to access, use, administer or manage Customer tailnets".[35] Tailscale's invite documentation says customers may add "friends, family, or contractors" to a tailnet; invited users count on the customer's bill even when they are paid users elsewhere, and "Tailscale bills for every active user on every tailnet"; a single user account may not be shared between people.[45]
- Admin/IT-admin roles are needed to generate keys, invite users or change policy.[40][45]
- The blocking clause is 2.3: the customer may not "commercially exploit any part of the Services", may not "frame, mirror, sell, resell, rent or lease use of the Services", and may not "develop, commercialize, license or sell any product, service or technology that could, directly or indirectly, compete with the Services".[35] The tension between 2.1 (use for the customer's own business) and 2.3 (no commercial exploitation or resale) is the central legal question for a paid hosted node; the Terms do not resolve it explicitly.
- Tailscale's Personal plan is "only suitable for non-commercial use", and a tailnet created with a custom domain is treated as business use and put on a trial.[23] A business customer using TailCloud for its business therefore needs a paid plan for its own tailnet; building a paid service on a free Personal tailnet would not fit the plan's stated purpose.
- The AUP adds general prohibitions on unlawful or malicious use, "creating an undue burden" on the Tailscale Solution, and "excessive, bulk activity". Tailscale says it has no general obligation to monitor but "retains full discretion" to suspend or terminate accounts.[36]
- Tailscale does not host, store, access or use Customer Traffic, and its Privacy Policy says it cannot access the content of traffic because it is end-to-end encrypted; for account data the customer is the data controller and Tailscale is the processor.[35][37] That is the baseline that a hosted-storage product changes (section 4).

### 1.2 Reseller/MSP route and marks

- The Channel Partner Agreement defines an MSP as "a Partner that sells and provides Managed Services to and on behalf of any Customer", and grants a "non-exclusive, revocable, non-transferable, non-sublicensable right and license to promote, market, resell, and/or provide Managed Services for the Tailscale Solution to Customers" under a Purchasing Document.[38]
- The CPA says "Partner has no right under this CPA to access or use the Tailscale Solution for Partner's own benefit or internal business purposes", requires MSP purchases through an executed Order Form, and makes the MSP the customer's "exclusive administrator" for the Tailscale Solution, providing all Level 1 support.[38]
- The MSP's customer terms must be "substantively the same terms, and terms that are at least as protective of Tailscale, as are in the MSA"; the MSP may not let a third party perform the Managed Services, operate as administrator of the customer's account, or view the customer's instance of the Tailscale Platform.[38]
- Tailscale's partnerships page markets both models — value-added reseller and MSP ("Integrate Tailscale into your managed service offerings") — and says the next step is to review and sign the appropriate partner agreement.[39]
- Partners may not register or use a domain, trademark, slogan or logo containing Tailscale marks or confusingly similar to them, and must comply with Tailscale's trademark/brand guidelines.[38] No standalone public trademark licence was found in the ToS or AUP; the site footer asserts Tailscale is a registered trademark.[35] Marketing that implies Tailscale endorsement would need its own permission.[unverified]

**Answer to the ticket's first question, as far as published terms go:** the Terms do not say "a third party may not operate a managed node for a customer"; they do contemplate contractors as the customer's Permitted Users, with the customer paying for those users. They also do not give the operator a standalone commercial right to use Tailscale for its own business. A provider that wants to *resell* Tailscale or *manage the customer's Tailscale account as a service* is directed to the Channel Partner/MSP route.

## 2. How a hosted node joins a customer's tailnet

### 2.1 Ownership follows the credential, not the hardware

- An auth key "authenticates a device to the specific tailnet in which the auth key was generated", and the owner of a device authenticated by an auth key is "either the user that created the auth key, or one or more tags that the user specified".[43]
- A user-owned device is owned by that user; "if the user is removed from the tailnet, so are all devices that they own".[43] A tagged device instead has the tag set as its identity, and tags are owned by the tag owners in policy (Owners, Admins and Network admins implicitly own all tags).[41][43]
- A node "belongs to only a single tailnet"; a device can hold multiple tailnet profiles, but each is a separate node with its own key.[43] A node therefore cannot be moved or reused across customers; the customer must remove and the operator re-authenticate a new node for each tailnet.
- For a hosted product the customer's admin should generate the credential, so the node is owned by the customer's tailnet and appears in the customer's Machines page.[43] The operator then runs the node but does not own it. The customer can delete the node or revoke the credential; if the operator used its own user account and is removed, all devices that user owns go too.[43]

### 2.2 Joining mechanisms compared

| Mechanism | What Tailscale does | Fit for a hosted host node |
|---|---|---|
| **Tagged auth key** | Auth key with tags makes the device assume the tag identity; tagged devices have key expiry disabled by default; key itself expires in 1–90 days.[40][41] | Best fit: one tag such as `tag:tailcloud-host`, owned by the customer's admins, generated by the customer. Counts as a tagged resource, not a user seat.[23] |
| **Reusable / pre-approved key** | Reusable keys connect multiple devices; pre-approved keys skip device approval when the tailnet requires approval.[40][42] | Reusable only if the customer accepts the risk (Tailscale warns they are dangerous if stolen); pre-approved is needed where device approval is on. Prefer a single-use key per host where operationally possible.[42] |
| **OAuth client (`auth_keys`)** | OAuth client owned by the tailnet, not an individual user; `auth_keys` scope must select one or more tags; API tokens last one hour; the client secret keeps working even if its creator loses tailnet access.[47] | Good for automation and key rotation, but it is a standing credential that can mint nodes until the customer deletes the OAuth client. Customer must own and revoke it.[47] |
| **Ephemeral auth key** | Ephemeral nodes are auto-removed "normally from 30 to 60 minutes after the last activity" and get a new IP when recreated; after four hours present they count as a standard tagged device.[48] | Not suitable for a persistent host. It would disappear after inactivity and change identity.[48] |
| **Node sharing (operator-owned node in operator tailnet)** | A machine cannot be shared with a tag or accessed by tagged machines on another tailnet; shared machines are quarantined and cannot start connections; sharing strips tags, groups and subnet information.[44] | Not a fit for TailCloud: Taildrive docs say a device shared into a tailnet, or shared to another tailnet, cannot access Taildrive folders there; and the node would stay in the operator's tailnet, making the operator the Tailscale customer and likely a reseller.[44][24] |

### 2.3 Policy changes the hosted node needs

- `nodeAttrs` can target a tag (`tag:server`), a user, a group or `*`; the Funnel example uses `autogroup:member`, but the target field accepts tags, so the customer can grant `funnel` to `tag:tailcloud-host` in policy.[56][49]
- When Funnel is enabled through the CLI, Tailscale by default lets `autogroup:member` use it and updates the policy file; a tagged host therefore needs a deliberate policy entry rather than the CLI default.[49]
- Taildrive is enabled by `drive:share` on the host and `drive:access` on clients, with sharing permissions expressed as grants using `tailscale.com/cap/drive`.[24] The docs' `autogroup:member` → `autogroup:self` snippet does not reach a tagged host; Tailscale's own example grants `autogroup:member` → `tag:fileserver` with `shares` and `ro`/`rw`.[24]
- TailCloud v1's 47800 service authorises the TCP source with `whois` and rejects "shared-in guests and tagged devices"; the app service is intended for devices owned by members of the Host's own tailnet.[62] A hosted host node can be tagged, but the customer's *client* devices must be user-owned members; a staff device that is tagged or shared in from another tailnet will be rejected by the v1 gate.[62]

### 2.4 Plans, prices and limits (customer and operator)

| Plan | Price | Users / seats | Tagged resources | Ephemeral resources |
|---|---|---|---|---|
| **Personal** | $0 | $0 for up to 6 users; non-commercial use only[23] | 50 included; $1/month each after[23] | 1,000 mins/month[23] |
| **Standard** | $8 per user/month | Unlimited users[23] | 50 included; $1/month each after[23] | 1,000 mins/month[23] |
| **Premium** | $18 per user/month | Unlimited users[23] | 50 included; $1/month each after[23] | 10,000 mins/month[23] |
| **Enterprise** | Custom | Custom[23] | Custom[23] | Custom[23] |

- The current pricing page lists Personal, Standard, Premium and Enterprise; **Personal Plus** is a legacy plan (existing users may keep it; the former Personal Plus had a 6-user maximum) and **Starter** is legacy, migrating to Standard.[23] A report using "Free/Personal Plus/Starter/Standard/Premium" is describing a mix of current and retired names.
- User devices are unlimited on every plan; the paid unit is a seat occupied by a user, with no hard limit on seats.[23] A tagged resource is a device owned by a tag rather than a user identity; ephemeral usage is a minute pool tied to lifespan.[23]
- A customer-owned tagged host node is one tagged resource: within the 50 included on the customer's tailnet, with no seat charge, unless the customer exceeds 50 tagged resources.[23] An operator human invited into the customer's tailnet instead occupies a seat that the customer pays for, on every tailnet they join.[23][45]
- The operator's own account: if the operator has its own tailnet for staff or machines, Personal is non-commercial, so a paid plan is needed for that business use.[23] If operator staff are only Permitted Users inside customer tailnets, the customer's plan pays those seats; a user account cannot be shared between staff.[45] The operator's own account still belongs to a home tailnet, so using a free Personal account for commercial work is an avoidable grey area; a paid operator plan is the safer footing.[unverified]
- By default a tailnet only allows Admin users to accept an invitation to join external tailnets, so an operator account that is to join customer tailnets needs the appropriate role or the customer/operator must enable joining external tailnets.[45]
- A hosting company does **not** appear to need a separate MSP agreement for the narrow customer-owned-node/contractor model, because the customer remains the Tailscale customer; it does need one if it resells Tailscale, manages customers' Tailscale as a service, or wants to be the party contracting for Tailscale.[38][39] This is an interpretation of the published terms, not a statement by Tailscale.

## 3. Funnel constraints for a paid hosted service

- Funnel is "currently in beta" and "available for all plans".[49] It requires MagicDNS, HTTPS enabled with valid certificates, and a `funnel` node attribute in the tailnet policy file; the node must be online and the local service running.[49][50]
- Public Funnel ports are only **443, 8443 and 10000**; the same port cannot be both Serve-private and Funnel-public at once.[49] TailCloud's 47800 is the local backend port, not a public Funnel port: the link server binds loopback and `tailscaled` proxies the chosen public Funnel port to it.[61][49]
- Funnel URLs can only use DNS names in the tailnet's own domain (`tailnet-name.ts.net`); custom domains are not supported; Funnel works only over TLS-encrypted connections.[49] The public URL therefore exposes the customer's tailnet DNS name and host name, not a provider-owned brand domain.[49]
- Traffic over Funnel is "subject to non-configurable bandwidth limits".[49] No numeric value is published in the Funnel documentation checked.[unverified]
- No Funnel-specific fair-use number was found in the pages checked.[unverified] The AUP's general prohibitions on "undue burden" and "excessive, bulk activity" apply to any use, and Tailscale reserves discretion to suspend or terminate.[36]
- Tailscale positions Funnel for "more ephemeral purposes", for "sharing a single resource ... temporarily", and says access only works while the device is online, the service is running and Funnel is running; it also says Funnel "doesn't work with other Tailscale features like subnet routers, exit nodes, or access controls".[50]
- The SLA covers "the current version of production instances" and expressly excludes "Any pre-release, staging environment, sandbox environment, or Research experiences"; it is only included for customers with a Silver or Gold support package under an Order Form.[55] Funnel's beta status therefore sits outside Tailscale's published availability commitment.[49][55]
- No Funnel-specific commercial-use clause was found in the pages checked.[unverified] The general ToS 2.3 restrictions and the plan's non-commercial Personal restriction still apply; a business using Funnel for a paid service needs a paid plan, not a free Personal tailnet.[35][23]
- On the published material, Funnel is technically usable as the public link transport but is not a service with committed bandwidth or uptime: it is beta, has non-configurable and unpublished throughput limits, only `.ts.net` names, and is documented for temporary single-resource sharing.[49][50][55] A paid hosted-storage offering should not contract for Funnel-dependent throughput or availability.[unverified]

## 4. Threat-model change: files on the operator's storage

### 4.1 What v1 assumes

- TailCloud v1's only internet-facing surface is the Funnel-backed link server; tailnet file access rides Taildrive and is governed by Tailscale policy grants; the 47800 service authenticates tailnet callers with LocalAPI `whois`.[61]
- V1 "trusts the Host OS and Tailscale itself" and puts "a compromised Host OS or malicious Tailscale/tailscaled, physical device access, a hostile tailnet admin, denial of service through Tailscale's relay or bandwidth limits, and malware scanning" out of scope.[61]
- V1 adds "no encryption to user files or its own store beyond the OS"; tokens, password hashes and activity logs (including recipient IPs and `LoginName`) stay in the app's local data directory with owner-only permissions; TailCloud "has no servers of its own".[61]

### 4.2 What changes when the host is the operator

- The trusted "Host OS" is now the operator's operating system and the operator's staff. The operator can read every file in plaintext, every file name, the link tokens, password hashes and the activity log, and can modify or delete any of it; the customer cannot verify what the operator's binary does or whether a copy was made.[61]
- Tailscale's end-to-end encryption protects transport, not storage: Tailscale says it cannot access the content of traffic.[37] Tailscale's control plane metadata includes device name, host name, IP address, public key and connection statistics, but not file content; the privacy exposure moves from "Tailscale cannot read it" to "the operator can".[37]
- The customer's admin retains control of the *node* (delete it, revoke auth key/OAuth client, change grants/policy) but not of the operator's copies, backups, logs or retention. Node deletion is an access control, not evidence of deletion.[43][47]
- Multi-tenancy becomes a first-class risk: one node belongs to one tailnet, so a provider serving several customers needs several nodes, and if they share one OS/disk the root boundary is the provider's, not each customer's.[43] Host compromise or a provider insider then crosses customer boundaries; v1's out-of-scope host-compromise assumption no longer protects each customer individually.
- The operator also becomes the party handling recipient uploads and link traffic. V1 already labels Drop uploads untrusted and stores recipient IPs in its local logs; when the host is the operator's, the operator is the one holding that personal data.[61]
- The operator's v1 gate also constrains deployment: the 47800 `whois` check rejects tagged and shared-in callers, so customer-side devices used to request links must be user-owned member devices.[62] Taildrive grants must be extended to the host tag; the guided `autogroup:member` → `autogroup:self` snippet is not enough for a tagged host.[24]

### 4.3 Privacy and UK data-protection implication

- Tailscale's Privacy Policy says that for customer data the customer is the controller and Tailscale the processor, and that Tailscale cannot access traffic content.[37] Tailscale's DPA therefore does not cover the operator-hosted files; the operator's own processor terms are needed.
- The ICO's guidance says processors act "on behalf of, and only on the instructions of, the relevant controller"; a party that "only act on a client's instructions" is "likely to be a processor", but an organisation that determines the purposes and means of processing is a controller regardless of how the contract describes it.[58]
- On the hosted model the operator would typically be a processor of the customer's files (the customer deciding what is stored and shared), but the operator may become a controller if it sets purposes such as scanning, retention, backups or analytics; the customer-facing contract must allocate that role and include the Article 28 processor terms.[58][unverified]
- The customer remains responsible for the legality of its traffic and compliance with the AUP under the Tailscale Terms; the operator cannot push that responsibility back to Tailscale.[35][36]

## 5. Does Tailscale compete on file storage?

- The closest Tailscale product is **Taildrive**: it "lets you persistently share folders with other users and devices" on a tailnet, via a WebDAV server in the client on `100.100.100.100:8080`, with shares governed by grants.[24] It is "currently in alpha"; the server component is desktop-only (Linux, macOS, Windows), and a device shared into or out of a tailnet cannot access Taildrive folders in that tailnet.[24]
- Taildrive is not a hosted-storage product: it runs on the customer's own devices inside the tailnet and has no public Funnel-style sharing or provider tenancy.[24] It does, however, cover the private "folders on my machines" use case that TailCloud's Taildrive layer addresses; it ships as part of the Tailscale client and no separate Taildrive price appears on the pricing page checked.[23][24]
- **Tailscale Services**, generally available since February 2026, publishes internal resources as named services with stable MagicDNS names/TailVIPs; hosts must use a tag-based identity, TCP is the only supported transport, and Services cannot initiate outgoing connections.[51][52] Services is a connectivity abstraction, not storage; it could give a hosted node a stable service name, but it is not a file-storage competitor.[51]
- The public changelog through December 2026 shows Taildrive fixes, removal of the `tailscale drive` CLI in favour of the client GUI, and "declarative node sharing" in alpha, but no Taildrive GA or hosted-storage launch.[54] Taildrive's docs were still labelled alpha on 2026-01-05.[24]
- No Tailscale-operated file-storage product or Taildrive GA announcement was found in the sources checked; this is a negative finding only.[unverified] A non-public roadmap cannot be ruled out.

## Implications for the hosted-storage plan

- **Commercial shape:** sell TailCloud managed hosting, not Tailscale access. The customer should remain the Tailscale customer on a paid plan, own the tailnet and the host node, and authorise the operator as a Permitted User; the operator should not resell, rent or bundle Tailscale, or use its own tailnet to provide the storage.[35][38]
- **Contract checks before launch:** obtain Tailscale's written position (via its partnerships team) on a contractor-operated, customer-owned node and on paid services using Funnel; if the operator will administer customers' Tailscale or resell it, negotiate the Channel Partner/MSP agreement first.[38][39]
- **Technical shape:** customer creates `tag:tailcloud-host` owned by its admins, generates a tagged, pre-approved, non-ephemeral auth key (or an `auth_keys` OAuth client) and gives it to the operator.[40][41][47]
- The customer adds `drive:share` and `funnel` node attributes for the tag plus a Taildrive grant from member devices to the tag; the operator runs the host and keeps no ownership of the node.[43][24][56]
- **Do not use:** ephemeral keys (the node disappears) or a free Personal tailnet for business use.[23][48]
- Operator-owned node sharing is also excluded: Taildrive does not work across a device share, and it would leave the node in the operator's tailnet, creating resale risk.[44][24]
- **Product/compliance work:** publish a DPA/processor terms, encryption-at-rest and backup policy, tenant isolation and deletion evidence, incident response, and a clear statement that Tailscale does not see file contents while the operator does.[37][58][61]
- **Funnel expectations:** do not promise uptime or bandwidth; treat Funnel as beta and design around its `.ts.net` URL, three ports, TLS-only and non-configurable limits; keep TailCloud's app-level link tokens and password protection because Funnel visitors have no tailnet identity.[49][50][55]
- **Open questions:** no published numeric Funnel bandwidth/fair-use limit; no explicit Tailscale statement on third-party managed nodes; no standalone trademark licence; no public Taildrive GA date or file-storage roadmap; legacy Personal Plus/Starter current pricing.[unverified]

## Sources

[23] https://tailscale.com/pricing — Tailscale pricing
[24] https://tailscale.com/docs/features/taildrive — Taildrive - Tailscale Docs
[35] https://tailscale.com/terms — Tailscale Terms of Service
[36] https://tailscale.com/tailscale-aup — Tailscale Acceptable Use Policy
[37] https://tailscale.com/privacy-policy — Tailscale Privacy Policy
[38] https://tailscale.com/channel-partner-agreement — Tailscale Channel Partner Agreement
[39] https://tailscale.com/partnerships — Tailscale Partnerships
[40] https://tailscale.com/docs/features/access-control/auth-keys — Tailscale auth keys
[41] https://tailscale.com/docs/features/tags — Tailscale tags
[42] https://tailscale.com/docs/features/access-control/device-management/device-approval — Tailscale device approval
[43] https://tailscale.com/docs/concepts/tailscale-identity — Tailscale identity
[44] https://tailscale.com/docs/features/sharing — Tailscale: share your machines with other users
[45] https://tailscale.com/docs/features/sharing/how-to/invite-any-user — Tailscale: invite any user to your tailnet
[47] https://tailscale.com/docs/features/oauth-clients — Tailscale OAuth clients
[48] https://tailscale.com/docs/features/ephemeral-nodes — Tailscale ephemeral nodes
[49] https://tailscale.com/docs/features/tailscale-funnel — Tailscale Funnel
[50] https://tailscale.com/docs/reference/funnel-vs-sharing — Funnel vs. sharing devices
[51] https://tailscale.com/docs/features/tailscale-services — Tailscale Services
[52] https://tailscale.com/blog/services-ga — Tailscale Services is now generally available
[54] https://tailscale.com/changelog — Tailscale changelog
[55] https://tailscale.com/sla — Tailscale Service Level Agreement
[56] https://tailscale.com/docs/reference/syntax/policy-file — Tailscale policy file syntax
[58] https://ico.org.uk/for-organisations/uk-gdpr-guidance-and-resources/controllers-and-processors/controllers-and-processors-a-guide — ICO: A guide to controllers and processors
[61] private:5b9a6c9ddabc — TailCloud ADR 0005: security, privacy and threat model (private input)
[62] private:fdf34d909f9c — TailCloud ADR 0004: host discovery and identity (private input)
