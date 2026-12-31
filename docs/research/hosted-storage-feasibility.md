# Hosted TailCloud storage — feasibility and route to market

**Date:** 2026-12-31. **Map:** [TailCloud hosted storage — monetisation feasibility #53](https://github.com/destitutemusic/tailcloud/issues/53). **Research tickets:** #54 market, #55 Tailscale constraints, #56 costs, #57 legal/billing, #58 route to market. **Status:** research complete; the business-model decision is ticket #59.

This is desk research, not legal, tax or investment advice. Prices were read from official pricing pages on 2026-12-31 and will move. Detailed evidence and per-source quotes live in the five companion notes in `docs/research/` (market, Tailscale constraints, costs, legal-billing, go-to-market).

## The answer in brief

- **Feasible, with conditions.** A paid hosted-storage plan around the open-source TailCloud app looks like a viable small, bootstrapped subscription business. It is not a large business at consumer prices on its own: 100 paying customers at £6–£10 a month is roughly £7–12k a year before costs.
- **What we would sell is convenience, not storage.** Managed Nextcloud already costs €4.29/month excl. VAT for 1TB with 3 users [14], so a hosted TailCloud cannot win on price per TB. Its edge is a Tailscale-native, zero-configuration, always-on private cloud with managed share links and backups, sold to people who already use Tailscale but do not run a home server.
- **The architecture that fits is a customer-owned node in the customer's own tailnet.** The customer stays Tailscale's customer, owns the node, and authorises us as a Permitted User or contractor; we run the machine and hold the files. We must not resell Tailscale or share our own node into their tailnet, because the Terms forbid reselling or renting use of the Services and Taildrive does not work across shared-in devices [35][44][24].
- **The cost engine works at scale.** On the cheapest modelled setup — a Hetzner dedicated storage server with RAIDZ2 plus a Storage Box offsite backup — a 1,000-customer base with a 70/25/5 mix of 100 GB / 1 TB / 5 TB customers costs about **£4.65 per customer per month** before payment fees, giving **44% gross margin at £10/month** and **49% at 10,000 customers** [81][88].
- **Pricing has to respect a price ladder.** 5 TB tenants lose money below about £40/month; a sensible test ladder computed from the cost model is **£5 (100 GB), £9 (500 GB), £15 (1 TB), £25 (2 TB), £45 (5 TB)** with two months free on annual billing. At 1,000 customers that yields roughly 19–49% gross margin after a merchant-of-record fee, depending on tier.
- **Break-even is around 130–180 customers** at a £10-ish blended price once founder time is counted; lower if founder time is not treated as a cash cost. Below that the fixed monthly overhead (monitoring, admin, founder time) dominates.
- **Demand is the real unknown.** The audience is real — Tailscale reported two million monthly active users and nearly 40,000 paid business customers in July 2026 [26], and r/selfhosted has about 892k members [199] — but nobody has published willingness-to-pay data for Tailscale-native hosted storage. Validate with a **founding-member pre-sale and a manual concierge setup** before spending on infrastructure: gate at 15–20 pre-orders.
- **Two things to settle before charging money:** get Tailscale's written position on a customer-owned tagged node operated by a paid contractor and on commercial Funnel use [35][38][49]. Then put the UK basics in place: a £100 limited company and £52 ICO registration [140][120], plus a merchant of record [101]. Add a four-document customer pack with a real abuse channel [135].

## 1. What the paid service would be

The open-source app stays exactly as it is: you install Tailscale, install TailCloud, and point it at a folder. The paid plan adds a machine the customer does not own or maintain.

- **Customer side.** The customer keeps their own tailnet (a paid plan if it is for business use — Tailscale's free Personal plan is non-commercial [23]). They add a tag such as `tag:tailcloud-host`, generate a tagged, pre-approved, non-expiring auth key (or an OAuth `auth_keys` client) and hand it to us [40][41][47]. Their tailnet policy grants `drive:share` and `funnel` to that tag, and a Taildrive grant from their member devices to the tag [24][49][56].
- **Operator side.** We run the host machine, keep the files on redundant disks, take offsite backups, apply updates, monitor it and run the link server. The customer's admin can delete the node or revoke the credential at any time [43].
- **What it is not.** We do not give customers Tailscale accounts, do not own the tailnet, and do not join from our own tailnet — Taildrive blocks shared-in devices, and that shape looks like reselling Tailscale [44][24][35]. We do not use ephemeral auth keys because the node would vanish after inactivity [48].

In plain terms: **they already have the private network; we sell them the always-on disk on it, with backups and share links, for a monthly fee.**

## 2. Can we do it? Rules and constraints

### 2.1 Tailscale's terms

- The Terms licence the customer and its **Permitted Users** — which Tailscale's own docs say can include contractors — to use the service for their own internal business purposes [35][45]. That supports the customer-owned-node model.
- The tension is clause 2.3: the customer may not "commercially exploit any part of the Services" or "sell, resell, rent or lease use of the Services" [35]. Selling *our managed hosting on the customer's own tailnet* is a different thing from selling *Tailscale*, but the line is not drawn explicitly in the Terms.
- If we ever want to resell Tailscale, manage customers' Tailscale accounts, or be the party contracting for Tailscale, the published route is the Channel Partner Agreement (reseller/MSP), which needs a signed order form and imposes real obligations [38][39]. We do not need that for the narrow customer-owned-node model, but that is our reading, not Tailscale's statement.
- A tagged node takes no user seat and counts as one of the 50 tagged resources included on the customer's plan; extra tagged resources cost $1/month each, and the customer's Standard plan is $8/user/month and Premium $18/user/month [23]. We need our own paid plan for our business tailnet (if we run one) because Personal is non-commercial [23].
- **Action:** ask Tailscale's partnerships team in writing to confirm (a) a contractor-operated, customer-owned tagged node and (b) paid services using Funnel. Until answered, the concierge test should use the customer's own tailnet and key.

### 2.2 Funnel is beta — do not promise uptime or speed

- Funnel works on every plan, but it is labelled beta, only uses `.ts.net` names (no custom domains), only listens on ports 443, 8443 or 10000, runs over TLS, and is subject to "non-configurable bandwidth limits" with no published number [49][50].
- Tailscale's SLA excludes pre-release features, and Funnel is documented for temporary single-resource sharing [55][49][50].
- TailCloud's own link server sits on loopback and Tailscale proxies a public Funnel port to it; app-level tokens and passwords still do the access control because a Funnel visitor has no tailnet identity [61][49].
- **Implication:** sell the storage and backups; describe public links as a best-effort feature of the underlying Tailscale Funnel beta, with no speed or availability guarantee.

### 2.3 Security and privacy: we become the trust anchor

- TailCloud v1 trusts the Host OS, adds no encryption to files beyond the OS, and treats a compromised host as out of scope [61]. When the host is our machine, we can read every file, name, link token, password hash and log — and the customer cannot verify otherwise.
- One node belongs to one tailnet, so each customer needs its own node; if several tenants share one OS or disk, the isolation boundary is ours [43].
- The v1 link-request service rejects tagged and shared-in client devices, so customers' client devices must be user-owned member devices of their tailnet [62]. Taildrive grants must be extended to the host tag; the default `autogroup:member` → `autogroup:self` snippet is not enough [24].
- Tailscale is only the transport; its privacy policy and DPA do not cover files on our disk [37]. Under UK GDPR we would be a processor for customer files (and a controller for our own billing/security data), needing a written Article 28 data-processing agreement with each customer and a subprocessor list [58][171].
- **Implication:** publish a DPA, a subprocessor list, an encryption-at-rest and backup statement, tenant isolation and deletion evidence, and an incident process before the first paid customer.

### 2.4 Open source and brand

- Apache-2.0 permits running a paid hosted service and keeping the service-side code private; if we distribute modified code, the licence's notice and licence-copy conditions apply. It grants no trademark rights [137].
- The TailCloud name can be used for the paid service, but do a UK trade mark search first and consider registering it; a Companies House registration is not a trade mark [167]. A DCO sign-off in `CONTRIBUTING.md` is enough for early outside contributions; a CLA can wait [152][168].

### 2.5 Is Tailscale about to compete?

No Tailscale-operated storage product was found. Taildrive (folder sharing over WebDAV) is still alpha and desktop-only [24]. Tailscale Services (GA February 2026) is connectivity, not storage [51][52][54]. Taildrive overlaps the "network drive" part of the product but does not provide a hosted, always-on machine, backups, or public upload pages [24].

## 3. What it costs

### 3.1 Cheapest architecture for the first ~1,000 customers

- **Primary:** Hetzner dedicated storage server. SX65 (4×22 TB HDD) is €274/month + €134 setup; SX135 (8×22 TB HDD, 2×1.92 TB NVMe, 128 GB RAM, 1 Gbps, unlimited traffic) is €449/month + €224 setup [81][99].
- **Layout:** RAIDZ2 across 8×22 TB gives 132 TB usable; plan for 80% fill = 105.6 TB per node; one 1 Gbps port can move about 259 TB/month at 80% utilisation (model assumptions) [81].
- **Offsite backup:** Hetzner Storage Box BX41, 20 TB for €40.60/month with unlimited traffic, i.e. about £1.69/TB/month [88].
- **Cheaper alternative to volumes:** Hetzner Cloud block volumes are €0.0572/GB-month (about £47.73/TB) — about nine times the incremental cost of Hetzner Object Storage — so not for bulk file storage [87][86]. Cloud snapshots are similarly costly [83].
- **Low-ops alternative:** if TailCloud later supports an S3 backend, Hetzner Object Storage is €6.49/month including 1 TB storage and 1 TB egress, then €6.26/TB storage and €1.00/TB egress — about 44% more than dedicated at 1× egress, but no RAID or patching [86].

### 3.2 Other provider prices at a glance (ex-VAT, 2026-12-31)

| Provider | Price | Egress | Notes | Source |
|---|---|---|---|---|
| Hetzner SX135 dedicated | €449/mo + €224 setup | Unlimited (1 Gbps port) | 8×22 TB HDD, 128 GB RAM | [81][99] |
| Hetzner Storage Box BX41 | €40.60/mo for 20 TB | Unlimited | Offsite backup | [88] |
| Hetzner Object Storage | €6.49/mo incl. 1 TB + €6.26/TB | €1/TB over 1 TB | S3-compatible | [86] |
| Wasabi | $7.99/TB/mo | No egress fees | 1 TB account minimum; 90-day minimum duration | [65] |
| Backblaze B2 | $6.95/TB/mo | Free up to 3× stored, then $10/TB | No minimum duration | [64] |
| Cloudflare R2 | $0.0185/GB-mo from 1 Jan 2027 | Free egress | ~£14.57/TB — expensive for storage | [63] |
| Storj | $7/TB storage + $7/TB egress | $7/TB | $5/mo minimum, 30-day minimum | [67] |
| IDrive e2 | $6.95/TB/mo ($5.79 annual) | Free up to 3× stored | 1 TB minimum fee | [66] |

### 3.3 Cost per customer per month (GBP, before payment fees)

The model uses FX from the ECB reference rate of 30 December 2026 (1 EUR = 0.83448 GBP) and UK VAT at 20% [92][91]. It counts primary storage, offsite backup, support at £0.50/customer/month, and fixed overhead of £440.45/month at ≤1,000 customers (monitoring, domain, admin and 10 hours of founder time at £40/hour — illustrative, not supplier quotes). The exact arithmetic is in `docs/research/hosted-storage-cost-model.py`.

| Storage tier | 100 customers | 1,000 customers | 10,000 customers |
|---|---:|---:|---:|
| 100 GB | £9.04 | £1.49 | £1.35 |
| 1 TB | £10.40 | £6.43 | £6.10 |
| 5 TB | £32.37 | £27.64 | £27.28 |

At 100 customers the fixed costs dominate; at 1,000+ the per-customer cost settles near **£5.49 per stored TB** including backup.

### 3.4 Reference mix: total cost and margin at £10/month

Mix: 70% at 100 GB, 25% at 1 TB, 5% at 5 TB (average 0.57 TB/customer; an assumption, not a provider figure).

| Customers | Total monthly cost | Net revenue at £10 (VAT-incl.) | Gross margin | Cost/customer |
|---:|---:|---:|---:|---:|
| 100 | £1,016.96 | £833.33 | −£183.63 (−22.0%) | £10.17 |
| 1,000 | £4,652.21 | £8,333.33 | £3,681.12 (44.2%) | £4.65 |
| 10,000 | £42,668.96 | £83,333.33 | £40,664.38 (48.8%) | £4.27 |

- **Break-even** at the reference mix is **130 customers at £10** (116 for 100 GB-only; 279 for 1 TB-only; 5 TB never reaches break-even at £20). Scanning the ladder mix described below gives about **175 customers**.
- **Egress is the main sensitivity.** At 1,000 customers with 1 TB each and 10× monthly downloads, dedicated cost rises to £16.51/customer, while Wasabi stays at £7.99 because it has no egress fees [65]. A 5 TB tenant at 10× downloads costs £81.79 on dedicated. Wasabi is the heavy-download hedge, at the price of a 1 TB minimum and 90-day minimum storage duration [65].
- Payment fees matter at low prices: the model uses Stripe's EU-card rate of 2.5% + £0.20 [90]. A merchant of record such as Paddle charges 5% + 50¢ per checkout, which is more expensive but handles VAT and sales tax for you [101][143].

### 3.5 A worked price ladder (computed from the cost model, 1,000 customers)

Retail prices include UK VAT; margins subtract the fee and the per-customer cost above. The Stripe column uses 2.5% + £0.20; the merchant-of-record column uses Paddle's 5% + 50¢ (about £0.39 at 0.787 USD/GBP).

| Tier | Monthly price | Cost/customer | Margin with Stripe fee | Margin with Paddle fee |
|---|---:|---:|---:|---:|
| 100 GB | £5 | £1.49 | £2.35 (56%) | £2.03 (49%) |
| 500 GB | £9 | £3.69 | £3.39 (45%) | £2.97 (40%) |
| 1 TB | £15 | £6.43 | £5.49 (44%) | £4.92 (39%) |
| 2 TB | £25 | £11.55 | £8.46 (41%) | £7.64 (37%) |
| 5 TB | £45 | £27.64 | £8.53 (23%) | £7.21 (19%) |

Annual billing with two months free gives an effective monthly price of price × 10/12 (for example, £12.50/month equivalent for the 1 TB plan at £150/year). These are proposals to test, not final prices.

### 3.6 One-time and running setup costs

| Item | Cost |
|---|---:|
| UK limited company incorporation (online) | £100, usually within 24 hours [140] |
| ICO data-protection fee (tier 1 micro) | £52, or £47 by direct debit [120] |
| Professional indemnity insurance (low-risk, £1m) | from about £7/month [159] |
| Cyber insurance (micro, £100k limit) | from about £12.42/month [158] |
| Payment fees | Paddle 5% + 50¢ [101], or Stripe 1.5% + £0.20 on UK cards [106] |

## 4. How we would set it up

**Before the first paying customer**

1. **Incorporate a UK private limited company** (£100 online, usually <24h) and open a business bank account. A limited company separates personal assets from business liabilities; a sole trader is personally liable for business debts [140][118][145].
2. **Register with the ICO** and budget the £52 tier-1 fee [120].
3. **Open a merchant-of-record account.** Paddle (5% + 50¢, monthly payout, $100 minimum) is the simplest established option; Stripe Managed Payments (3.5% + standard processing) is an alternative [101][113][146]. Lemon Squeezy is closing to new sign-ups and stops processing payments on 31 March 2027, so do not choose it [102].
4. **Publish four documents:** terms of service with acceptable-use policy, privacy notice, data processing agreement and a subprocessor list [171][135].
5. **Honour consumer cancellation rights:** 14-day cancellation for UK distance contracts, and from 1 January 2027 the new UK subscription-contract rules add a 14-day initial cooling-off period, renewal reminders and easy exit [133][153].
6. **Run a real abuse channel:** `abuse@` mailbox or form, published in the terms. The EU Digital Services Act requires hosting providers to offer a notice-and-action mechanism, and its recitals expressly cover file storage and web hosting; the small-enterprise carve-out in Article 19 applies only to online platforms, not to hosting [135]. The UK eCommerce hosting defence expects you to act expeditiously once you have actual knowledge of unlawful content [131].
7. **Check the TailCloud trade mark** before spending on branding [167].

**Can wait**

- VAT registration until turnover exceeds £90,000 [138]; with a merchant of record, the MoR accounts for consumer VAT, though you should keep records and watch your own threshold [143][139].
- EU VAT MOSS or US state registrations if you sell direct — an MoR handles these where it operates [139][143].
- A formal SLA/service credits, a CLA, lawyer-drafted contracts, and trade mark filing. A DCO sign-off is enough for contributions [152][168].
- Insurance is not legally required for a solo owner with no staff, but get a cyber quote and a PI quote before taking business customers [160][158][159].

**Practical documents to have ready:** terms/AUP, privacy notice, DPA, subprocessor list, a short security page (encryption at rest, backups, tenant isolation, deletion), and an incident procedure with 72-hour ICO notification in mind [171].

## 5. Route to market

### 5.1 Who buys

1. **Tailscale users with no always-on server** — people who use Tailscale across laptop, phone and desktop but do not own a NAS, and want shared files plus links to outsiders.
2. **Technical freelancers and small teams** who want a private cloud without per-user Google Workspace or Microsoft 365 seats.
3. **Self-hosters wanting an offsite or fallback node** — a secondary segment: the Self-Hosted Survey found privacy, independence and hobby as the main motivations and only 7.2% citing cost savings [27].

The audience is large on paper: Tailscale reported two million monthly active users and nearly 40,000 paid business customers in July 2026 [26], r/Tailscale has about 88k members [200], and r/selfhosted about 892k [199]. Those are connectivity and hobby audiences, not proof of storage demand.

### 5.2 Positioning and packaging

- **Sell against convenience, not capacity.** The "why not Hetzner?" objection will come every time: Storage Share is €4.29/month excl. VAT for 1 TB and 3 users with unlimited traffic [14]. The answer is zero-config Tailscale joining, always-on availability, share links, backups and support.
- **Price per tailnet, not per seat, with storage included.** That matches the unit that buys (household or small team) and avoids punishing sharing.
- **Suggested test ladder:** £5 for 100 GB, £9 for 500 GB, £15 for 1 TB, £25 for 2 TB, £45 for 5 TB, bills monthly with two months free annually. Consumer 1–2 TB plans sit around $8–15/month [1][2][5]. Encrypted specialists charge more: Tresorit 1 TB is €11.19/month annual [8] and Proton Duo 2 TB is $14.99/month [5].
- **Trial, not free tier.** A 14-day trial capped at ~25 GB; the self-hosted app is the free forever option. Karakeep's cloud free plan is 10 bookmarks/20 MB and its paid plan is $4/month or $40/year [180]; Linkwarden offers a 14-day trial and $3/user/month yearly [181].
- **Annual billing is the stickiness lever.** Yearly plans commonly give 1–3 months free (Plausible two months; Karakeep 17%; Linkwarden 25%) [175][180][181]. RevenueCat data finds cheap annual plans keep up to 36% of subscribers after a year versus 6.7% for high-priced monthly plans [185].
- **Simple extras:** 7-day refunds; one free month per paying referral (Dropbox's referral programme pays in storage) [197]; a 30–40% education/non-profit discount.

### 5.3 Channels, in likely order of value per hour

| Channel | Size / cost | Role |
|---|---|---|
| Tailscale Discord | ~10,525 members, free [192] | Highest intent; help first, show working setups |
| r/Tailscale | ~88k members, free [200] | "Tailscale + files" questions; demos |
| Tailscale community projects / blog / YouTube | editorial, free [183] | Submit the project and a demo |
| r/selfhosted | ~892k members, free [199] | Big reach but strict moderation; only where self-promo is allowed |
| Show HN | free [187] | One launch spike; must be tryable without signup |
| Product Hunt | median ~470 visitors / 35 signups / ~$350 revenue per 100 upvotes [194] | Brand and backlinks, not pipeline |
| Newsletter sponsorship | ~$250–500 for a 10k list [195] | A single €300–500 test |
| Blog / YouTube / SEO | time | Compounding; Plausible took years of content [173][174] |
| Paid ads | cash | Poor fit: implied CAC €120–240 at €5–10/month [191] |

- **Plausible is the best-documented comparable:** paid plans launched May 2019, $400 MRR after 324 days, $1M ARR with 7,000 paying subscribers in 2022, now 23,000 paying customers, and it says it has never paid for ads [173][186].
- **One Hacker News post** ("Why you should stop using Google Analytics") brought 50,000 readers and 166 trials in the first week [174] — a spike, not an engine.
- **Ghost shows** the managed-hosting revenue model for open source: free software, paid official hosting from $18/month yearly, $8.5M annual revenue [178][177].
- **The self-serve CAC math is unforgiving:** Benchmarkit's 2025 survey puts the median at $2.00 of sales and marketing spend per $1.00 of new ARR [191]. At €5–10/month that implies €120–240 to buy a customer, against roughly €100–333 gross lifetime value at 2–5% monthly churn — only organic and referral acquisition makes sense.

### 5.4 The arithmetic of the first 100

- Using developer-tool medians (10% visitor→signup, 5% signup→paid) [190], 100 paying customers requires **1,250–3,333 signups** and **12,500–66,700 visitors**, depending on conversion; plan on a year of repeated channel work, not a launch day.
- **100 customers is a demand test, not income:** at £6/month average that is £7,200/year (about £4,300 gross profit at 60% margin). The goal is repeatable demand and a reference base.
- Trial-to-paid benchmarks are higher when a card is required: RevenueCat's mobile data gives a 45.7% median for 17–32-day trials [185] (directional for web storage).

### 5.5 Launch sequence

| Phase | Weeks | What happens | Gate to continue |
|---|---|---|---|
| 0 — Demand test | 0–4 | Landing page, three prices, founding-member pre-sale (e.g. first 50 at £49/year, refundable), manual concierge setup on a Hetzner Storage Share (€4.29/month for 1 TB) [14], one demo video, posts in Tailscale Discord and r/Tailscale | **15–20 pre-orders** or 10 paid concierge customers; below 5, stop |
| 1 — Concierge beta | 4–10 | 10–25 customers, set up by hand, 20-minute onboarding call each, charge from day one | ≥60% activated; 20–30% of trials paid; support <20 min/customer/month; hosting <30% of revenue |
| 2 — Private beta | 10–16 | 25–50 accounts; automate signup, payment, node creation; 14-day trial, annual default | Metrics on visitor→signup→trial→paid, churn, refunds, support, margin |
| 3 — Public launch | 16–24 | Blog + YouTube demo; Show HN; r/Tailscale; Tailscale community projects; Product Hunt if a list exists; one newsletter test | **100 paying**, churn <5%/month, COGS <30% of revenue |

The Phase 0 concierge test deliberately uses the customer's own tailnet and auth key, so it needs no provisioning code and no Tailscale permission decision before demand is proven [14][40].

## 6. Risks and open questions

- **Tailscale's written position** on a paid operator running customer-owned nodes, and on paid use of Funnel, is the one thing that could block the model. The Terms' clause 2.3 is the risk; the contractor/Permitted User allowance is the opening [35][45].
- **Funnel is beta**, with non-configurable, unpublished bandwidth limits and exclusion from the SLA [49][55]. Do not sell speed or uptime.
- **Operator trust.** On our hardware we can read everything; v1 has no app-level encryption and trusts the host OS [61]. This is a product-and-contract gap that must be closed before selling to strangers.
- **Price ceiling.** Hetzner's €4.29/TB managed Nextcloud will undercut any per-GB pitch [14]. The Tailscale-native experience is the differentiator; if that is not valued, the plan fails.
- **5 TB tenants are loss-making** below ~£40/month on dedicated storage; cap or price large tiers accordingly.
- **Support load** grows with customers; the model assumes £0.50/customer/month, about a minute each [87]. At a few hundred customers it will exceed that.
- **Abuse exposure.** Storing other people's files brings copyright complaints and illegal content; the DSA notice-and-action duties apply to file hosting even for small providers [135][131].
- **No published willingness-to-pay, churn or conversion data** for this exact product; all demand figures are transferable benchmarks or assumptions and are flagged as such in the companion notes.

## 7. Recommendation

**Proceed to a cheap demand test, not to a build.** The research supports a conditional go:

1. **Ask Tailscale in writing** (partnerships) to confirm the customer-owned tagged node + contractor model and commercial Funnel use; if they say no, either drop Funnel from the offer or discuss the MSP/partner route [39][38].
2. **Run Phase 0 for four weeks on under £100:** landing page, founding pre-sale at ~£49/year, manual concierge setups. Gate on 15–20 pre-orders (or 10 paid concierge customers).
3. **Only if the gate passes:** incorporate the Ltd (£100), register with the ICO (£52), open a merchant-of-record account (Paddle), publish the four customer documents plus an abuse channel, and launch the five-tier ladder with Hetzner dedicated storage and Storage Box backups.
4. **Target 130–180 paying customers** before treating the service as self-sustaining; below that it is a learning exercise. Keep the free self-hosted app unchanged as the top of the funnel — the paid plan sells less work, not better software.
5. **Then take the open decision ticket #59** to settle brand, price points, operator model and the 90-day plan with all findings in hand.

## Sources

[1] https://www.dropbox.com/plans — Dropbox plans and pricing
[2] https://one.google.com/about/plans — Google One plans and pricing
[5] https://proton.me/drive/pricing — Proton Drive pricing and plans
[8] https://tresorit.com/pricing/personal — Tresorit SecureCloud pricing for individuals
[14] https://www.hetzner.com/storage/storage-share — Hetzner Storage Share - managed Nextcloud
[23] https://tailscale.com/pricing — Tailscale pricing
[24] https://tailscale.com/docs/features/taildrive — Taildrive - Tailscale Docs
[26] https://betakit.com/tailscale-catches-ai-tailwinds-as-it-nears-40000-paid-business-customers — Tailscale catches AI tailwinds as it nears 40,000 paid business customers
[27] https://selfhosted-survey-2025.deployn.de — Self-Hosted Community Survey 2025
[35] https://tailscale.com/terms — Tailscale Terms of Service
[37] https://tailscale.com/privacy-policy — Tailscale Privacy Policy
[38] https://tailscale.com/channel-partner-agreement — Tailscale Channel Partner Agreement
[39] https://tailscale.com/partnerships — Tailscale Partnerships
[40] https://tailscale.com/docs/features/access-control/auth-keys — Tailscale auth keys
[41] https://tailscale.com/docs/features/tags — Tailscale tags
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
[63] https://developers.cloudflare.com/r2/pricing — Cloudflare R2 pricing
[64] https://www.backblaze.com/cloud-storage/pricing — Backblaze B2 Cloud Storage pricing
[65] https://wasabi.com/pricing — Wasabi pricing
[66] https://www.idrive.com/e2/pricing — IDrive e2 pricing
[67] https://www.storj.io/pricing — Storj pricing
[81] https://www.hetzner.com/dedicated-rootserver — Hetzner dedicated servers pricing
[83] https://www.hetzner.com/cloud/cost-optimized — Hetzner Cloud Cost-Optimized pricing
[86] https://www.hetzner.com/storage/object-storage — Hetzner Object Storage pricing
[87] https://www.hetzner.com/cloud/block-storage — Hetzner Cloud block storage pricing
[88] https://www.hetzner.com/storage/storage-box/?country=gb — Hetzner Storage Box pricing
[90] https://stripe.com/gb/pricing — Stripe UK pricing
[91] https://www.gov.uk/vat-rates — UK VAT rates
[92] https://www.ecb.europa.eu/stats/policy_and_exchange_rates/euro_reference_exchange_rates/html/index.en.html — ECB euro reference exchange rates
[99] https://www.hetzner.com/dedicated-rootserver/sx135 — Hetzner SX135 dedicated server
[101] https://www.paddle.com/pricing — Paddle pricing
[102] https://www.lemonsqueezy.com/pricing — Lemon Squeezy pricing
[106] https://stripe.com/gb/payments/pricing — Stripe Payments pricing (UK)
[113] https://www.paddle.com/help/manage/get-paid/when-and-how-do-i-get-paid — Paddle: When and how do I get paid?
[118] https://www.gov.uk/set-up-business — Set up a business - GOV.UK
[120] https://ico.org.uk/for-organisations/data-protection-fee/data-protection-fee — Guide to the data protection fee - ICO
[131] https://www.legislation.gov.uk/uksi/2002/2013/regulation/19 — eCommerce Regulations 2002 reg 19
[133] https://www.legislation.gov.uk/uksi/2013/3134/part/3 — Consumer Contracts Regulations 2013 Part 3
[135] https://eur-lex.europa.eu/eli/reg/2022/2065/oj/eng — EU Digital Services Act (Regulation 2022/2065)
[137] https://www.apache.org/licenses/LICENSE-2.0 — Apache License 2.0
[138] https://www.gov.uk/how-vat-works/vat-thresholds — How VAT works: VAT thresholds - GOV.UK
[139] https://www.gov.uk/guidance/the-vat-rules-if-you-supply-digital-services-to-private-consumers — VAT rules for supplies of digital services to consumers - GOV.UK
[140] https://www.gov.uk/limited-company-formation/register-your-company — Set up a private limited company: Register your company - GOV.UK
[143] https://www.paddle.com/help/start/intro-to-paddle/how-paddle-is-able-to-take-on-your-vat-and-tax-responsibilities — How Paddle takes on VAT and tax responsibilities - Paddle
[145] https://www.business.gov.uk/support/accounting-tax-cashflow/getting-a-business-bank-account — Getting a business bank account - Business.gov.uk
[146] https://stripe.com/gb/managed-payments — Stripe Managed Payments (UK)
[152] https://www.apache.org/licenses/contributor-agreements.html — Apache Software Foundation contributor agreements
[153] https://assets.publishing.service.gov.uk/media/6b198c6032c9f5eec411ecb6/subscription-contracts-rules-guidance.pdf — Guidance on the subscription contracts rules (DMCCA and SCRs)
[158] https://www.premier-insurance.co.uk/guides/cyber/how-much-does-cyber-insurance-cost-uk — How much does cyber insurance cost in the UK? - Premier Insurance
[159] https://cresswellinsure.com/professional-indemnity-insurance/cost — Professional Indemnity Insurance Cost UK: Average Prices (2026) - Cresswell
[160] https://www.business.gov.uk/support/regulations-and-licensing/insuring-your-business — Insuring your business - Business.gov.uk
[167] https://companieshouse.blog.gov.uk/2019/02/12/choosing-a-company-name-trading-name-or-trade-mark — Choosing a company name, trading name or trade mark - Companies House blog
[168] https://developercertificate.org — Developer Certificate of Origin 1.1
[171] https://www.legislation.gov.uk/eur/2016/679/contents — UK GDPR (Regulation (EU) 2016/679 as retained in UK law) - Arts 4, 13, 28, 33
[173] https://plausible.io/blog/open-source-saas — How we built a $1M ARR open source SaaS | Plausible Analytics
[174] https://plausible.io/blog/bootstrapping-saas — How we bootstrapped our Google Analytics alternative to $500k ARR | Plausible Analytics
[175] https://plausible.io/docs/subscription-plans — Plausible pricing and subscription plans | Plausible docs
[177] https://ghost.org/pricing — Ghost(Pro) - Official managed hosting for Ghost
[178] https://ghost.org/changelog/6 — Ghost 6.0
[180] https://karakeep.com/pricing — Pricing | Karakeep
[181] https://linkwarden.app/pricing — Pricing — Linkwarden
[183] https://tailscale.com/about-community — About the Tailscale Community
[185] https://www.revenuecat.com/state-of-subscription-apps-2025 — State of Subscription Apps 2025 | RevenueCat
[186] https://plausible.io — Plausible Analytics | Simple, privacy-friendly Google Analytics alternative
[187] https://news.ycombinator.com/showhn.html — Show HN Guidelines
[190] https://boldstart.vc/devtoolkit/an-alternative-to-nps-for-dev-tools — 📊 So… what does good look like? Product benchmarks for dev tools in 2023 - boldstart ventu
[191] https://www.benchmarkit.ai/2025benchmarks — 2025 SaaS Performance Metrics | Benchmarkit
[192] https://discord.com/invite/tailscale — Discord
[194] https://tulvo.io/blog/product-hunt-launch-statistics — Product Hunt Launch Statistics: What 76 Launches Got (2026 Study)
[195] https://www.lowob.com/research/newsletter-sponsorship-rates — Newsletter Sponsorship Rates 2027: CPMs, Flat Fees, Tiers
[197] https://help.dropbox.com/storage-space/earn-space-referring-friends — How to refer friends to Dropbox - Dropbox Help
[199] https://kissmypost.com/subreddit/selfhosted — r/selfhosted subreddit stats: 892k members, +35% in a year | KissMyPost
[200] https://kissmypost.com/subreddit/Tailscale — r/Tailscale subreddit stats: 88k members, +58% in a year
