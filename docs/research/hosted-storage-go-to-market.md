# Route to market and launch channels for hosted TailCloud storage

*Research for ticket #58 (parent #53). Prices and audience figures checked 31 December 2026. Figures are list prices in the vendor's currency, excluding VAT unless stated. Third-party estimates are labelled as such; planning assumptions that are not sourced are marked `[unverified]`.*

## 1. Headline recommendations

1. **Earn attention; do not buy it.** Every close comparable grew on a free product, founder-led content and community. Plausible says it has never paid to advertise and reached $1M ARR with 7,000 paying subscribers.[173] It still took 324 days to reach the first $400 of monthly recurring revenue (MRR).[173] Budget for months of small channel tests, not one launch.
2. **Sell convenience around Tailscale, not raw storage.** Managed 1 TB of Nextcloud costs €4.29/month excluding VAT.[14] A hosted TailCloud node has to sell zero-config joining, the apps, Funnel links and backups — not €/GB.
3. **Price per tailnet (account), not per seat, with storage included and seats free.** Comparable note and bookmark apps charge per user [181][182] or per account with a storage cap [180]; TailCloud's unit is a household or small team, so per-seat pricing would punish the sharing the product exists for. Charge monthly with ~17–25% off annual.[175][180][181]
4. **Let the free self-hosted app be the top of the funnel.** Keep self-host free forever [180][181] and make the hosted plan a convenience purchase for people who will not run a server. Do not offer a large free-forever hosted tier: storage has real cost, and the closest self-hosted apps keep hosted free plans tiny (Karakeep: 10 bookmarks, 20 MB) or trial-only (Linkwarden: 14 days).[180][181]
5. **Validate with a pre-sale and a manual "concierge" service before building provisioning or billing.** Sell 15–20 founding memberships at a discounted annual price, set up each node by hand, and only automate if money changes hands. At 100 customers this is a demand test, not a business: €6/month × 100 = €7,200 ARR (own arithmetic), so keep infrastructure and tooling near zero.

## 2. What the comparables did, and what drove their early customers

| Product | Model | Free tier | Paid price (checked Dec 2026) | Public evidence | What appears to have driven early customers |
|---|---|---|---|---|---|
| Plausible Analytics | Open-source analytics SaaS | 30-day trial, no card | Pageview-tiered; 2 months free yearly | $1M ARR, 7,000 paying subscribers (2022); 23,000 paying customers (2026) | Founder content, Hacker News, Product Hunt, open source, transparency |
| Ghost | Open-source publishing + Ghost(Pro) | Software free | Starter $18/mo billed yearly | $8.5M annual revenue; $100M publisher earnings | Official managed hosting for non-technical users |
| Nextcloud + providers | Open-source suite; managed hosting by third parties | Self-host free | Hetzner: €4.29/mo for 1 TB | 400–500K servers online | Enterprise subscriptions plus a cheap provider ecosystem |
| Tailscale | Open-source client, hosted control plane | Personal: free forever, up to 6 users | Standard $8/user/mo | "Millions" of users; $160M Series C | Generous free plan and bottom-up adoption |
| Karakeep | Open-source bookmark app + cloud | Self-host free; cloud 10 bookmarks/20 MB | $4/mo or $40/yr (17% saving) | Self-hosted free forever | Small free cloud tier and low flat price |
| Linkwarden | Open-source bookmark app + cloud | 14-day trial | $3/user/mo billed yearly (25% off) | 20k+ GitHub stars | Open-source distribution and low-price hosted plan |
| Bitwarden | Open-source passwords | Free plan | Premium $1.65/mo, $19.80/yr | Paid conversion not disclosed | Free-forever tier |
| Obsidian (not open source) [198] | Free local notes + paid Sync/Publish | App free without limits | Sync $4/user/mo billed annually (1 GB); Publish $8/site/mo billed annually | Not disclosed | Users pay for sync/publish convenience |

**Plausible** is the best-documented story.
Paid subscriptions launched in May 2019, the company reached $400 MRR 324 days later, and $1M ARR by June 2022 with more than 7,000 paying subscribers and a team of four.[173]
Its April 2020 post "Why you should stop using Google Analytics on your website" was read by more than 50,000 people after Hacker News picked it up; in the first week it brought 166 new trials, against 27,300 unique visitors in the previous 15 months.[174]
Its August 2020 Product Hunt launch corresponded with $4,062 MRR.[173]
The company now reports over 23,000 paying customers.[186]
The pattern is content that takes a position against an incumbent, amplified by HN/Product Hunt spikes, converting into trials over years — not a single launch.

**Ghost** shows that official managed hosting can be the revenue engine of an open-source project. Ghost is structured as a non-profit foundation serving publishers with open source software; its annual revenue is over $8.5M while publisher earnings on the platform have passed $100M.[178] Ghost(Pro) starts at $18/month billed yearly for a solo blog.[177] The buyer is someone who wants the software without running a server — exactly the hosted-TailCloud buyer, though Ghost's hosting is the *official* channel and the only practical route to managed Ghost.

**Nextcloud** is the cautionary comparable. Its software is free and widely deployed — some 400–500K servers online — and in 2024 "millions of new users" arrived through hundreds of new enterprise customers.[196] But managed Nextcloud is a price-competitive commodity: Hetzner's Storage Share offers 1 TB, 3 users and unlimited traffic for €4.29/month excluding VAT.[14] TailCloud cannot differentiate on storage price; it must differentiate on the Tailscale-native experience.

**Tailscale** itself is the distribution channel. Its Personal plan is free forever for up to 6 users with unlimited user devices, while Standard is $8/user/month.[23] Tailscale reports millions of users and thousands of businesses, and its Series C post repeats a promise of free support for free customers.[179] TailCloud rides an existing, growing base of people who already run a tailnet — but it must not assume Tailscale's brand, endorsement or free tier will carry it (see ticket #56 on Terms/AUP).

**Karakeep and Linkwarden** are the closest packaging models: open-source self-hosted apps that also sell cloud. Karakeep keeps self-hosting "free forever" with unlimited storage while its cloud free plan is capped at 10 bookmarks and 20 MB, and Pro is $4/month or $40/year (a 17% saving).[180] Linkwarden offers a 14-day free trial and cloud at $3/user/month billed yearly (25% off), and leans on its 20k+ GitHub stars as proof.[181] Both convert the free/self-host audience into a small hosted tier by pricing convenience, not capacity.

**Bitwarden and Obsidian** bracket the price range.
Bitwarden's free plan sits under a $19.80/year Premium tier, and its paid conversion is not disclosed.[176]
Obsidian's app is free without limits; Sync is $4/user/month billed annually for 1 GB of storage on the Standard tier and Publish is $8/site/month billed annually.[22][182]
Obsidian is proprietary, not open source [198], so read it for willingness-to-pay, not for open-source distribution.

## 3. Channel assessment for TailCloud

Audience sizes below are public figures where they exist; several are third-party estimates, not platform-reported.

| Channel | Public size | Cost | Fit for TailCloud | Risk / rule |
|---|---|---|---|---|
| Tailscale Discord | 10,525 members [192] | Free | Highest-intent users; help first, share demos | Small; self-promo tolerated poorly |
| r/Tailscale | 88k members, +58% YoY, ~204 posts/mo [200] | Free | "Tailscale + files" questions; show working setups | Moderation; official subreddit, not monitored by Tailscale staff |
| Tailscale community forum | Sunset 15 July 2023; staff-only read mode [188] | n/a | Do not plan around it | Dead channel |
| Tailscale community projects / blog / YouTube | Official community page links Discord, Reddit, YouTube and a project gallery [183] | Free, editorial | Submit project; pitch a demo or guest post | No guaranteed placement; trademark rules |
| r/selfhosted | 892k members, +35% YoY, ~2,235 posts/mo [199] | Free | Big self-hoster audience; launch "Show" posts | Very strict moderation ("stricter than 98% of subreddits") [199] |
| Hacker News (Show HN) | No public audience figure | Free | One strong launch day; feedback | Must be try-able without signup; no landing pages [187] |
| Product Hunt | ~470 visitors and 35 signups per 100 upvotes; median attributed revenue ~$350 (n=15) [194] | Free (+time) | Brand, backlinks, a bump | Depends on an existing audience; not pipeline [194] |
| GitHub | Stars are the visible currency (Linkwarden cites 20k+) [181] | Free | README, releases, good issues | Repo private until launch; stars do not pay bills |
| Blog / YouTube / SEO | No reliable public volume for target keywords [unverified] | Time | Compounding organic acquisition; comparison pages | Slow; Plausible-style content took years [173] |
| Newsletter sponsorship | Console: 68% of readers signed up to a featured tool [189] | Paid | Targeted developer lists | Paved guidance 2.5–5% of subscriber count per placement (~$250–500 at 10k subs); tech CPM ~$4.76; ad-network minimums reach $20k [195] |
| Paid ads / search | — | Paid | Poor fit at €5–10/month | Plausible never advertised [173]; CAC math below |

**Where to spend effort first.** Tailscale-adjacent channels have the smallest raw audience but the highest intent: Tailscale's Discord has ~10.5k members [192] and r/Tailscale ~88k [200], whereas r/selfhosted is ~892k but broader and aggressively moderated.[199] A 10k-member Discord where people already ask "how do I share files across my devices" is worth more per impression than a 900k general subreddit. Tailscale's own community page points people to Discord, Reddit, YouTube and a community-projects gallery, which is a free, legitimate showcase route.[183]

**Hacker News and Product Hunt are spikes, not engines.** HN worked spectacularly once for Plausible — 50,000 readers and 166 trials in a week — but that was one post at a moment of controversy about Google Analytics.[174] A Show HN must be something people can try immediately, with no signup wall, and cannot be a landing page.[187] Product Hunt, on a study of 76 launches, delivered a median of about 470 visitors and 35 signups per 100 upvotes, and a median of about $350 in attributed revenue across the 15 founders who disclosed it.[194] Treat both as brand and feedback events with high variance, not as a route to 100 customers.

**Newsletter sponsorship is a cheap, testable paid channel.** Console says 68% of its readers have signed up to a tool it featured, which is a strong signal for a tool-shaped product.[189] Pricing guidance for small newsletters is 2.5–5% of subscriber count per placement, i.e. roughly $250–500 for a 10,000-subscriber list, with tech CPMs around $4.76 and enterprise networks demanding far larger minimums.[195] A €300–500 test on one or two developer lists is affordable; broad ad networks are not. Ask for a classified or contents-only slot rather than a primary placement.

**SEO is a 6–12 month play.** No public, verifiable search-volume data was found for "self-hosted Dropbox", "Tailscale storage", "WeTransfer alternative" or "private cloud" in this pass [unverified]. The honest reading of Plausible's history is that durable organic traffic came from opinionated, link-worthy posts about a pain point, not from keyword volume plays.[173][174] Build comparison and tutorial pages ("TailCloud vs Nextcloud on Tailscale", "share files over Tailscale without port forwarding"), but do not budget for SEO tools or content agencies in the first 100.

**Why paid acquisition is unlikely to work at this price.** Benchmarkit's 2025 survey puts the median new-customer CAC ratio at $2.00 of sales and marketing expense per $1.00 of new customer ARR.[191] Applied to a €5–10/month plan, that implies €120–240 to acquire a customer, against a gross lifetime value of roughly €167–500 at 2–3% monthly churn (own arithmetic; churn assumed [unverified]). That only works if CAC is near zero — which means community, content and referrals.

## 4. Packaging and pricing psychology

**Free tier.** Two workable patterns exist in the comparables: a tiny free cloud tier (Karakeep: 10 bookmarks, 20 MB) [180] and a time-limited trial with no free tier (Linkwarden: 14 days; Plausible: 30 days, no credit card).[181][175] For TailCloud, the open-source self-hosted app is already the free tier; adding a free-forever hosted tier burns storage and support for people who will never pay. Recommend a 14-day trial capped at a small quota (e.g. 25 GB), with the self-hosted app free forever. A 30-day no-card trial, as Plausible runs, works when marginal cost is near zero; hosting files is not.[175]

**Pricing unit.** Comparable app pricing is per user (Linkwarden $3/user/mo [181]; Obsidian Sync $4/user/mo [182]) or per account with a storage cap (Karakeep $4/mo) [180]. Hetzner prices capacity per TB and bundles 3 users.[14] TailCloud's natural unit is the tailnet: one price covering the household/team, all seats free, storage included and a per-GB overage. That keeps families and small teams from being penalised for the sharing that is the point of Tailscale.

**Price anchors.** At the low end, managed 1 TB Nextcloud is €4.29/month.[14] At the willingness-to-pay end, Obsidian charges $4/month for 1 GB of sync storage and $8/site/month for publishing.[22][182] TailCloud sits between: more storage than Obsidian, less commodity than Hetzner. A defensible starting structure [unverified — validate against ticket #57 cost model] is €6–7/month for 250–500 GB and €11–14/month for 1 TB, with a founding annual price around €49–59. Do not launch a free tier larger than the trial quota; do not price below the cost of Hetzner plus backups.

**Annual billing.** The observed norm is one to three months free: Plausible gives two months free on yearly billing (about 17%) [175]; Karakeep saves 17% yearly [180]; Linkwarden gives 25% off yearly.[181] Recommend "2 months free" annual pricing. Annual plans are also stickier: RevenueCat's app data shows cheap annual plans retaining up to 36% of subscribers after a year versus 6.7% for high-priced monthly plans.[185]

**Trials.** Linkwarden runs a 14-day trial [181]; Plausible runs 30 days with no card.[175] RevenueCat's mobile data finds 17–32 day trials have the highest median trial-to-paid conversion (45.7%), while 5–9 day trials are the most common (52% of trials).[185] Mobile-app data is directional for a web storage service, but it supports a two-week-plus trial. For a storage product, require a card at trial start or cap the quota to prevent abuse.

**Refunds and discounts.** Karakeep offers refunds within 7 days of first payment; Obsidian offers full refunds within 7 days.[180][22]
Plausible offers 15% off to non-profits, education and open-source projects on annual Business plans; Obsidian offers 40% to students, faculty and non-profit employees.[175][22]
A simple 7-day refund and a 30–40% education/non-profit discount is enough at launch.

**Referrals.** Dropbox's program pays both sides in storage: Basic accounts get 500 MB per referral up to 16 GB, and paid accounts 1 GB per referral up to 32 GB.[197] For TailCloud, one free month of hosted service for each paying referral, credited after the referee's first payment and capped per account, is cheaper than cash and aligns with the product. Watch for self-referral and trial abuse.

**Trials and plans to avoid at v1.** No per-seat team tier, no lifetime plans, no free-forever hosted tier. Add a team tier only when several paying tailnets ask for central billing; Tailscale itself reserves multi-user admin features for paid plans.[23]

## 5. Benchmarks (directional, not gospel)

| Metric | Published figure | Source and caveat |
|---|---|---|
| Free-to-paid definition | % of new accounts paying within 6 months | Survey of 1,000+ products, mostly B2B SaaS [184] |
| Visitor → signup (dev tools) | 10% median | OpenView 2023 data, via boldstart summary [190] |
| Signup → paid (dev tools) | 5% median within 6 months | Same survey; 54% of conversions happen in the first 3 months [190] |
| Download → paid (mobile apps) | ~1.5% median low-priced, 2.7% high-priced | RevenueCat 2025 app data, not web storage [185] |
| Trial → paid (mobile, 17–32 day trials) | 45.7% median | RevenueCat 2025; trials under 17 days lower [185] |
| Annual retention (cheap annual plans) | up to 36% still subscribed after 12 months | RevenueCat 2025; implies ~8%/month churn by arithmetic [185] |
| Annual retention (high-priced monthly) | 6.7% after 12 months | RevenueCat 2025; implies ~20%/month churn by arithmetic [185] |
| CAC (B2B SaaS) | median $2.00 S&M per $1.00 new ARR | Benchmarkit 2025 self-reported survey [191] |
| Net revenue retention | 101% median | Benchmarkit 2025 [191] |

**Free-to-paid conversion.** The most-cited benchmark family is the OpenView/Lenny survey of 1,000+ products, which defines conversion over the first six months.[184] For developer tools it found a median 10% of website visitors signing up and a median 5% of free accounts converting to paid within six months, with 54% of conversions occurring in the first three months.[190] Those are B2B-leaning figures; a consumer storage product should expect lower signup-to-paid unless its trial is card-backed. Planning assumption for TailCloud: 3–8% of signups and 20–35% of card-backed trials convert [unverified]; measure the real figures from the first 50 trials rather than arguing from benchmarks.

**Churn.** No storage vendor in this set publishes monthly churn, so any 2–5%/month figure for consumer storage is an assumption, not a sourced benchmark [unverified]. The only public subscription data here is RevenueCat's app dataset: cheap annual plans keep up to 36% of subscribers after a year, high-priced monthly plans only 6.7%.[185] Converted to monthly rates that is roughly 8% and 20% churn respectively (own arithmetic). The practical takeaway is robust: annual plans and a real job-to-be-done retain; monthly plans leak badly. Budget for 2–4% monthly churn on annual plans and test it.

**LTV and CAC.** Using the Benchmarkit median CAC ratio of $2 of S&M per $1 of new ARR [191], gross LTV at various prices and churn assumptions, and implied CAC:

| Price | Churn | Gross LTV (price ÷ churn) | Annual ARR | Implied CAC at $2 per $1 ARR |
|---|---|---|---|---|
| €5/mo | 2%/mo | €250 | €60 | €120 |
| €5/mo | 5%/mo | €100 | €60 | €120 |
| €8/mo | 3%/mo | €267 | €96 | €192 |
| €10/mo | 3%/mo | €333 | €120 | €240 |

These are gross figures before payment fees, hosting and support; the comparison improves only if acquisition is organic. At 2–3% churn and €5–10/month, a €100+ CAC leaves little margin — another reason the plan should not depend on paid ads.

**The arithmetic of 100 paying customers.** Using the OpenView dev-tool medians [190] and assuming 5–10% visitor-to-signup and 3–8% signup-to-paid:

| Signup → paid | Visitor → signup | Signups needed | Visitors needed |
|---|---|---|---|
| 3% | 5% | 3,333 | 66,700 |
| 3% | 10% | 3,333 | 33,300 |
| 5% | 5% | 2,000 | 40,000 |
| 5% | 10% | 2,000 | 20,000 |
| 8% | 5% | 1,250 | 25,000 |
| 8% | 10% | 1,250 | 12,500 |

So the first 100 requires thousands of signups and tens of thousands of targeted visitors — a year of repeated channel work, not a launch day. At €6/month average, 100 customers is €7,200 ARR; at a 60% gross margin that is €4,320/year (own arithmetic). The goal of the first 100 is proof of repeatable demand and a reference base, not income.

## 6. A sequenced launch plan

### Phase 0 — Validate demand before infrastructure (weeks 0–4, under €100)

- Publish a landing page with a clear offer, three price points, a waitlist and a **founding-member pre-sale**: e.g. the first 50 members at €49/year, refundable for 30 days. No hosted infrastructure is needed to take pre-orders.
- Run a **concierge offer**: for the first 10 pre-orders, set up the hosted node by hand on a Hetzner Storage Share instance (€4.29/month for 1 TB [14]) joined to the customer's tailnet with a Tailscale auth key, and invoice with a Stripe/Paddle payment link (see ticket #57 for merchant-of-record setup).
- Distribute the landing page in Tailscale's Discord and r/Tailscale, by direct outreach to people complaining about sharing over Tailscale, and with one 3-minute demo video on YouTube. Post progress publicly.
- **Gate to continue:** at least 15 pre-orders (or 10 paid concierge customers) after at least 300 qualified visitors. Below 5, stop: the demand is not there yet, and the repository can launch without a hosted plan.

### Phase 1 — Concierge beta (weeks 4–10, 10–25 customers)

- Provision everything manually; do a 20-minute onboarding call with each customer to watch where they get stuck. That call is the product research.
- Charge from day one at the planned price; give founding members a fixed discount rather than a free account.
- **Metrics:** activation (tailnet joined, first file uploaded, first link shared), time to first file, support minutes per customer per month, annual-plan take-up, referral willingness.
- **Gate:** at least 60% activation and 20–30% of trials converting to paid, support under ~20 minutes per customer per month, hosting cost under 30% of revenue (validate with ticket #57).

### Phase 2 — Private beta (weeks 10–16, 25–50 accounts)

- Automate only the steps that hurt: signup form, payment, node creation. Keep onboarding semi-manual.
- Launch a 14-day trial with a quota cap; make the annual plan the default.
- **Metrics:** visitor → signup, signup → trial, trial → paid, monthly churn, refunds, support volume, NPS-style "would be disappointed without it", and gross margin per customer.
- Collect 2–3 written case studies and short video testimonials from concierge customers.

### Phase 3 — Public launch (weeks 16–24, target 100 paying)

Sequence, not simultaneous:

1. **Blog post + YouTube demo** on launch day: the problem (sharing files across your tailnet without port forwarding), a working demo, the free self-hosted app, and the hosted plan with a founding price.
2. **Show HN** the same week, linking to something people can try without signup, per HN's rules.[187] Prepare for a traffic spike and for critical feedback; Plausible's HN moment produced 50,000 readers and 166 trials in a week.[174]
3. **r/Tailscale** (88k [200]) and **Tailscale's community projects gallery** [183]; only post in r/selfhosted (892k) in threads where self-promotion is allowed, or it will be removed.[199]
4. **Product Hunt** as a brand/backlink exercise: a median launch yields ~470 visitors, 35 signups and about $350 attributed revenue.[194] Do it only if there is an existing list to mobilise.
5. **One newsletter sponsorship test** (€300–500) on a developer list where 68%-style signup propensity is plausible.[189][195]

### Milestones and metrics to watch

| Milestone | Suggested target | What it proves |
|---|---|---|
| Waitlist | 300 emails in 4 weeks | Message and channel fit |
| Pre-sales | 15–20 founding members at €49/year | Willingness to pay before build |
| Concierge | 10 hosted customers, ≥60% activated | The hosted job is real |
| Private beta | 50 accounts, 20 paying, ≥30% trial-to-paid | Onboarding and pricing work |
| Public launch | 100 paying, churn <5%/month, COGS <30% | Repeatable acquisition |
| Month 12 | 200–300 paying, ≥90% annual retention | A small business worth running |

**Dashboards:** visitor → waitlist; waitlist → trial; trial → paid by cohort; activation (joined tailnet, uploaded file, created link); monthly and annual churn; refund rate; support minutes per customer; hosting cost per customer; share of signups from organic/community vs paid; referrals per 100 customers.

### Cheap validation alternatives (if pre-orders stall)

- Run the landing page with three price points and no product, measuring which price gets clicks (fake-door test).
- Offer a paid **one-off setup service** (e.g. £29 to configure TailCloud on the customer's own machine) as a fallback product; it tests willingness to pay without hosting anything.
- Interview 10 self-hosters who use Tailscale and ask what they currently use for file sharing, what they pay and what breaks. Record exact quotes for the launch page.
- Test a "bring your own server, we manage it" offer before promising to host data.

## 7. Risks and open questions

- **Platform dependency.** Tailscale's Terms, AUP and trademark policy may constrain operating nodes in customers' tailnets or using the name commercially; see ticket #56. Until that is answered, the concierge test uses the customer's own tailnet and auth key.
- **Free self-host cannibalisation.** Both Karakeep and Linkwarden keep self-hosting free and sell hosting on top.[180][181] Expect most users to self-host; the hosted buyer is the person who will not run a server. Do not price or position the hosted plan as better software — only as less work.
- **Support load is the hidden cost.** Plausible needed a part-time support hire by roughly 5,000 paying subscribers.[174] At 100 customers, one or two hours a week is plausible [unverified]; at 500 it will not be.
- **Price ceiling.** Hetzner's €4.29/TB managed Nextcloud [14] will be quoted in every "why not just..." conversation. The answer must be the Tailscale-native integration, not storage size.
- **Launch spikes fade.** Product Hunt median attributed revenue is ~$350 [194], and HN spikes are one-off.[174] The plan only reaches 100 customers if content, community presence and referrals compound between spikes.
- **Open questions for the decision ticket.** What is the real hosting COGS per customer (ticket #57)? Does Tailscale permit an operator-run node (ticket #56)? Which payment/merchant-of-record path is chosen (ticket #58's sibling legal ticket)? Will the host service be branded TailCloud or a separate name? Each answer changes the price floor and the launch copy.

## Sources

[14] https://www.hetzner.com/storage/storage-share — Hetzner Storage Share - managed Nextcloud
[22] https://obsidian.md/pricing — Obsidian pricing
[23] https://tailscale.com/pricing — Tailscale pricing
[173] https://plausible.io/blog/open-source-saas — How we built a $1M ARR open source SaaS | Plausible Analytics
[174] https://plausible.io/blog/bootstrapping-saas — How we bootstrapped our Google Analytics alternative to $500k ARR | Plausible Analytics
[175] https://plausible.io/docs/subscription-plans — Plausible pricing and subscription plans | Plausible docs
[176] https://bitwarden.com/pricing — Bitwarden Password Manager Pricing & Plans | Bitwarden
[177] https://ghost.org/pricing — Ghost(Pro) - Official managed hosting for Ghost
[178] https://ghost.org/changelog/6 — Ghost 6.0
[179] https://tailscale.com/blog/series-c — Tailscale raises $160 Million (USD) Series C to build the New Internet
[180] https://karakeep.com/pricing — Pricing | Karakeep
[181] https://linkwarden.app/pricing — Pricing — Linkwarden
[182] https://obsidian.md/sync — Obsidian Sync
[183] https://tailscale.com/about-community — About the Tailscale Community
[184] https://www.lennysnewsletter.com/p/what-is-a-good-free-to-paid-conversion — What is good free-to-paid conversion
[185] https://www.revenuecat.com/state-of-subscription-apps-2025 — State of Subscription Apps 2025 | RevenueCat
[186] https://plausible.io — Plausible Analytics | Simple, privacy-friendly Google Analytics alternative
[187] https://news.ycombinator.com/showhn.html — Show HN Guidelines
[188] https://forum.tailscale.com — Tailscale - Developer coffeehouse and help desk
[189] https://console.dev/advertise — Advertise with console.dev
[190] https://boldstart.vc/devtoolkit/an-alternative-to-nps-for-dev-tools — 📊 So… what does good look like? Product benchmarks for dev tools in 2023 - boldstart ventu
[191] https://www.benchmarkit.ai/2025benchmarks — 2025 SaaS Performance Metrics | Benchmarkit
[192] https://discord.com/invite/tailscale — Discord
[194] https://tulvo.io/blog/product-hunt-launch-statistics — Product Hunt Launch Statistics: What 76 Launches Got (2026 Study)
[195] https://www.lowob.com/research/newsletter-sponsorship-rates — Newsletter Sponsorship Rates 2027: CPMs, Flat Fees, Tiers
[196] https://nextcloud.com/blog/nextcloud-2024-wrap-up — Nextcloud powering the digital workspace of tomorrow: 2024 in review - Nextcloud
[197] https://help.dropbox.com/storage-space/earn-space-referring-friends — How to refer friends to Dropbox - Dropbox Help
[198] https://obsidian.md/license — License Overview - Obsidian
[199] https://kissmypost.com/subreddit/selfhosted — r/selfhosted subreddit stats: 892k members, +35% in a year | KissMyPost
[200] https://kissmypost.com/subreddit/Tailscale — r/Tailscale subreddit stats: 88k members, +58% in a year
