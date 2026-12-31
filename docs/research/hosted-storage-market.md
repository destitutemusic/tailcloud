# Market, competitors and willingness to pay for hosted TailCloud storage

Ticket: #54. Prices checked on **2026-12-31** from official pricing pages unless noted. Figures are the list prices shown on the day; promotional prices are marked. Consumer pages were read on a US storefront and show **USD before tax**; EU managed-hosting and privacy vendors show **EUR or GBP excluding VAT** unless stated. No FX conversion is applied, so UK checkout prices will differ.

## 1. Executive summary

- Consumer/prosumer storage is a crowded $8–15/month market for 1–2TB, with per-TB prices of roughly $4–10 and free tiers of 2–15GB [1][2][5]. Encrypted specialists charge a premium: Tresorit 1TB is €11.19/month annual (€13.99 monthly), while Filen and pCloud undercut at roughly €9–10 for 2TB [8][9][12].
- Managed Nextcloud has a very low price anchor: Hetzner Storage Share is €4.29/month excl. VAT for 1TB and 3 users, with unlimited traffic [14]. IONOS sells 500GB/5 users for £6/month and 3TB/25 users for £20/month, both excl. VAT [15].
- Tailscale does not sell storage. Taildrive is a folder-sharing feature on the Tailscale client, and Tailscale's paid plans monetise connectivity at $8/user/month (Standard) and $18/user/month (Premium) [23][24].
- The demand pool is real but skews technical: Tailscale had two million monthly active users and was nearing 40,000 paid business customers in July 2026 [26]. r/selfhosted reported 855,198 subscribers and r/Tailscale 86k in third-party snapshots [33][30].
- Self-hosters say they self-host for privacy, independence and hobby value, not mainly to save money: only 7.2% cited cost savings as their primary motivation [27]. A German survey found 65% of cloud users rate EU servers and GDPR compliance above a lower price, up from 52% in 2019 [25].
- Recommended positioning (analysis): do not compete with Hetzner on €/TB. Sell a Tailscale-native, always-on private cloud with managed Funnel links at consumer-storage prices: roughly £5/month for 500GB, £8–10/month for 1TB and £12–16/month for 2TB, inclusive of UK VAT, with annual billing offering about two months free.

## 2. Consumer and prosumer storage comparables

| Provider | Free tier | Entry paid plan | Main 1–2TB plan | Higher / other plans | Notes | Refs |
|---|---|---|---|---|---|---|
| Dropbox | 2GB | — | Plus: 2TB, $7.99/month | Standard: $12/user/month, 3TB team minimum; Advanced: $19.20/user/month, 15TB team minimum | Plus price is a 3-free-month promotion; page says displayed monthly price divides the annual price over 15 months and renews annually at checkout | [1] |
| Google One | 15GB | Basic: 100GB, $1.99/month | Google AI Plus: 2TB, $9.99/month | Google AI Pro: 5TB, $19.99/month | Storage can be shared with up to 5 others | [2] |
| Microsoft 365 | 5GB with a Microsoft account | — | Personal: 1TB, $9.99/month or $99.99/year | Family: 2TB shared, $12.99/month or $129.99/year | Includes Word, Excel, PowerPoint, Outlook, OneNote and Copilot features; promotional first-month/first-year prices shown | [3] |
| WeTransfer | 3GB/month, 10 transfers/month, non-commercial use | Starter: 300GB/month transfer, $10/month | Ultimate: unlimited transfer size and transfers, $40/month | Teams: $25/user/month, minimum 2 users | File-transfer service rather than storage; free plan expires transfers after up to 3 days | [4] |
| Proton Drive | 5GB | Drive Plus: 200GB, $3.99/month (annual; $4.99 regular) | Duo: 2TB, $14.99/month (annual, 2 users) | Unlimited: 500GB, $9.99/month; Drive Professional: 1TB, $7.99/user/month | End-to-end encryption | [5] |
| Sync.com | 5GB | Personal 2TB: $8/month billed annually or $10 monthly | Personal 6TB: $20/month annually or $24 monthly | Personal Unlimited: $45/month annually or $54 monthly; Teams 1TB: $6/user/month annually or $8 monthly, 3-user minimum | End-to-end encryption, unlimited data transfer; first-year discounts of 25% (2TB/6TB) and 50% (Unlimited) | [6][7] |
| Tresorit | 14-day trial | Personal Lite: 50GB, €4.79/month annual or €5.99 monthly | Personal Essential: 1TB, €11.19/month annual or €13.99 monthly | Personal Pro: 4TB, €28.79/month annual or €35.99 monthly | End-to-end encryption, zero-knowledge; EUR shown | [8] |
| Filen | 10GB | Pro I: 200GiB, €1.99/month | Pro III: 2TiB, €8.99/month | Pro II: 500GiB, €3.99/month; Pro X: 10TiB, €39.99/month | Monthly prices shown; unlimited bandwidth, client-side encryption | [9][32] |
| Internxt | 1GB for life | Lifetime Essential: 1TB, $400 one-time | Lifetime Premium: 2TB, $600 one-time | Lifetime Ultimate: 3TB, $800 one-time | Page shows lifetime one-time plans, not a monthly subscription | [10] |
| Jottacloud | 5GB | Home 1TB: $7.99/month or $79.90/year, 5 users | Unlimited: $12.99/month or $129.90/year, 1 user | Home 5TB: $15.99/month; Pro 10TB: $29.90/month | Unlimited upload speed is gradually reduced after 5TB | [11] |
| pCloud | 2GB on signup, unlockable to 10GB | Premium: 500GB, $4.99/month or $59.88/year | Premium Plus: 2TB, $9.99/month or $119.88/year | Ultra: 10TB, $29.99/month or $359.88/year; lifetime $219/$499/$1,499 (promotional) | Shared-link traffic caps: 1TB, 4TB and 20TB per month respectively; free plan 50GB/month link traffic | [12][13] |

### What the comparables say

- Consumer free tiers are generous enough to anchor expectations: Google gives 15GB and Filen 10GB [2][32]. Dropbox gives 2GB and pCloud 2GB expandable to 10GB [1][13]. Proton and Sync each give 5GB free, and OneDrive gives 5GB with a Microsoft account [5][6][3].
- The 1–2TB list-price band is roughly $8–15/month: Dropbox Plus $7.99, Google AI Plus $9.99 and Proton Duo $14.99 [1][2][5]. Sync 2TB $8–10, pCloud 2TB $9.99 and Jottacloud Unlimited $12.99 sit in the same band [6][12][11]. Per-TB arithmetic puts most of these at about $4–10/TB/month, with OneDrive Personal at $9.99/TB because it bundles Office [3].
- Privacy-focused providers charge more per TB: Tresorit Essential is €11.19/month annual for 1TB and Proton Duo is $14.99/month for 2TB [8][5]. Budget encrypted alternatives compress the range: Filen Pro III is €8.99/month for 2TiB and pCloud Premium Plus is $9.99/month for 2TB [9][12].
- WeTransfer is a different job: transfer capacity, not a synced storage folder, at $10/month for 300GB/month of transfers or $40/month for unlimited transfers [4]. It is a useful comparison for TailCloud's Funnel-backed links, not for storage.

## 3. Managed hosting of self-hostable file clouds

| Provider | Model | Entry | Mid | Higher | Notes | Refs |
|---|---|---|---|---|---|---|
| Hetzner Storage Share | Managed Nextcloud | 1TB, 3 users: €4.29/month excl. VAT | 5TB, 7 users: €14.19/month | 10TB, 10 users: €27.39/month | Unlimited internal and external traffic; German data centres; no minimum term; automatic backups | [14] |
| IONOS Managed Nextcloud | Managed Nextcloud | 500GB, 5 users: £6/month excl. VAT | 3TB, 25 users: £20/month | 10TB, 50 users: £45/month | UK page; all prices exclude 20% VAT; 1TB plan shown but price not extracted | [15] |
| MassiveGRID Nextcloud Hub | Per-user managed Nextcloud | $5.90/user/month, 100GB/user on Starter | 1TB/user on Business and Enterprise | Dedicated Nextcloud Enterprise from $15.22/user/month, 100+ users | Bundles Nextcloud Office, Talk and mailbox; US/EU/UK/Asia regions | [18] |
| CloudHosting.lv | Managed Nextcloud on a dedicated virtual server | €25/month, 5 users, 10GB/user (50GB total) | €46/month, 10 users, 15GB/user | €122/month, 25 users, 20GB/user | Excl. VAT; Riga data centre; daily backups and 7-day retention | [19] |
| Seafile Cloud (Plus) | Vendor-hosted Seafile | $8/user/month, 3-user minimum, 500GB storage | — | — | 500GB traffic included; free trial 1GB, 3 users | [21] |
| Stellar Hosted Seafile | Managed Seafile | €49/month, 25GB storage | €99/month, 100GB storage | €149/month, 200GB storage | Private instance in Amsterdam; 14-day free trial; unlimited users advertised as flat pricing | [20] |
| Cloudron | Self-hosted server control panel (licence) | Free: 2 apps | Pro: €15/month excl. VAT | Max: €25/month excl. VAT | You supply and run the server; apps, backups, SSO included | [16] |
| Elestio | Fully managed open-source apps on a dedicated VM | Nextcloud from $16/month | Generic managed apps from $11/month | — | Billed hourly; 3-day free trial; includes backups, SSL, updates and monitoring | [34][17] |

### What the managed-hosting comparables say

- Hetzner is the price benchmark: €4.29/month for 1TB with 3 users (about €4.29/TB), falling to €2.84/TB at 5TB and €2.74/TB at 10TB, with unlimited traffic [14]. IONOS is in the same range at the top end: 500GB for £6 (about £12/TB), 3TB for £20 (about £6.67/TB) and 10TB for £45 (about £4.50/TB), all excl. VAT [15].
- Per-user Nextcloud suites price for collaboration, not raw storage: MassiveGRID starts at $5.90/user/month with 100GB/user and bundles Office, Talk and mail [18]. That is roughly $59/TB if you count only storage, but it replaces Google Workspace or Microsoft 365 seats, not just a drive.
- Small managed instances are expensive per GB because the customer is buying operations: CloudHosting.lv charges €25/month for 50GB total across 5 users, and Stellar Hosted charges €49/month for 25GB of managed Seafile [19][20]. Seafile's own cloud is cheaper at $8/user/month with 500GB for a 3-user minimum [21].
- Self-hosted tooling is not a managed service: Cloudron is €15/month on the customer's own server, while Elestio's managed Nextcloud starts at $16/month on a dedicated VM [16][34]. These are the closest operational substitutes for a hosted TailCloud node, but neither offers a tailnet-native network drive or Funnel-style public links.

## 4. Tailscale-adjacent tools and Tailscale's commercial position

- Tailscale's pricing sells connectivity: Personal is free forever for up to 6 users, Standard is $8/user/month and Premium is $18/user/month; add-ons include Mullvad at $5/month per 5 devices and extra tagged resources at $1/month each [23]. No storage allowance or per-GB storage SKU appears in Tailscale's plans or add-ons [23].
- Taildrive lets you persistently share folders with other users and devices on your tailnet [24]. It is a feature of the Tailscale client: the share lives on a device running Tailscale, and other devices mount or connect to it over WebDAV at 100.100.100.100:8080 [24].
- Taildrive therefore overlaps with the "network drive" part of TailCloud, but not with hosted storage: it requires a device to be online and shared, and it does not provide a paid storage service, SLA or public Funnel-backed upload page [24]. TailCloud's hosted plan would sell the always-on machine and the managed link layer, not the protocol.
- The Tailscale audience is large: two million monthly active users and nearly 40,000 paid business customers as of July 2026, twice the November 2025 count [26]. r/Tailscale had 86k members in a third-party November 2026 snapshot [30]. These are connectivity buyers, not proof of demand for storage, but they are a ready audience already familiar with per-user pricing.
- Obsidian Sync, an adjacent paid convenience for self-hosted-style users, charges $4/user/month billed annually for syncing notes [22]. That supports the idea that a slice of technical users will pay a small monthly fee to avoid running and maintaining their own sync service.

## 5. Demand signals and willingness to pay

- The self-hosting community is sizeable: r/selfhosted reported 855,198 subscribers in an October 2026 snapshot [33] and 881,303 in a December 2026 snapshot [31]. Its 2025 community survey drew 850+ responses [27].
- Self-hosters' stated motivations are mostly non-price: fun/hobby 31.3%, privacy 16.7%, independence from third parties 16.6%, data control 12.5% and learning 12.5%; cost savings was only 7.2% [27]. 93.4% host for themselves, 66.2% for family and 36.3% for friends, and 89.6% of NAS users use it for file storage and sharing [27]. This suggests a hosted plan should sell privacy, independence and convenience, not "cheaper than Hetzner".
- Self-hosters are comfortable with networking: 68% expose services and 26% expose them only via a VPN [27]. A product that removes port forwarding and Tailscale configuration is still valuable to the 26% VPN-only and to less technical Tailscale users, but the hardcore self-hoster is not the easiest buyer.
- Privacy can command a premium. In a Forsa survey commissioned by Strato, 73% of German cloud users valued European server locations and GDPR compliance, 67% had data-protection concerns with non-European providers, and 65% said EU locations and GDPR were more important than a low price — up from 52% in 2019 [25]. 66% of Germans already used cloud storage and 52% cared about encryption [25]. The survey is German-only and vendor-commissioned, so treat it as directional rather than a UK forecast.
- Incumbent trust is a live wedge. WeTransfer's July 2025 terms-of-service change suggested uploaded files could be used to improve machine-learning models, triggering a public backlash and a clarification that user content would not be used to train AI [29]. WeTransfer's free plan is partly advertising-funded; its privacy policy allows personalised ads, hashed-email sharing with ad partners and advertising cookies with consent, and its files are encrypted in transit and at rest but not end-to-end except on Enterprise on request [28]. The source is a competing vendor's comparison, so the factual claims should be treated as vendor-published.
- No source was found for a published willingness-to-pay survey specifically covering Tailscale-native hosted storage, nor for paid-conversion or churn rates of managed Nextcloud providers. The closest evidence is the German sovereignty survey, Tailscale's own per-user pricing and the observed list prices in this report [25][23].

## 6. Synthesis: where a hosted TailCloud plan fits

### Best-fit customer

1. **Tailscale users without an always-on NAS or home server.** They already pay for or use Tailscale, want files on every device and want to share links to people outside the tailnet. A hosted node gives them an always-on Taildrive share and Funnel-backed upload/download links without buying hardware or exposing a home IP.
2. **Technical freelancers and small teams** who want a private cloud without a per-user Google Workspace or Microsoft 365 seat, and who value Tailscale-native access over a generic Nextcloud login.
3. **Self-hosters who want a managed offsite or fallback node.** This is a secondary segment: the survey shows they self-host mainly for hobby, privacy and independence, and only 7.2% cite cost savings, so they are more likely to buy an always-on offsite node than to replace their home server [27].

### Price positioning

- The relevant anchors are consumer 1–2TB plans at roughly $8–15/month [1][2][5]. Encrypted premium plans sit at €11–14/month for 1TB [8]. Hetzner Storage Share undercuts both at €4.29/month for 1TB with 3 users [14]. A hosted TailCloud plan should sit between Hetzner's raw-storage price and Tresorit's premium, at parity with mainstream consumer storage.
- Suggested test band (analysis, not sourced): **£5/month for 500GB, £8–10/month for 1TB, £12–16/month for 2TB**, inclusive of UK VAT; annual billing with about two months free. At these prices the 1TB plan is above Hetzner's €4.29 but below Tresorit's €11.19–13.99 annual, and in line with consumer 1–2TB list prices. Prices should be validated in GBP at checkout before launch.
- Do not sell on £/GB. Hetzner and IONOS will beat a small operator on raw storage, and per-user suites such as MassiveGRID bundle Office, mail and chat for $5.90/user/month [14][15][18]. Sell the Tailscale-native setup, always-on availability, managed Funnel links, backups and support.
- The willingness-to-pay evidence is indirect but consistent: Tailscale already charges $8/user/month for Standard [23], Obsidian charges $4/user/month for Sync [22], and 65% of German cloud users say privacy/EU hosting matters more than price [25]. That supports a £5–10/month consumer/prosumer price point, but it is not proof that Tailscale users will buy hosted storage.

### Risks and open questions

- Taildrive is a built-in Tailscale feature that Tailscale could extend, so the paid plan must add always-on hosting, public-link workflow, backups and support rather than reselling a Taildrive share [24].
- Tailscale's two million monthly active users and 40,000 paid business customers are connectivity users, not necessarily storage buyers [26]. The addressable prosumer segment may be much smaller than the headline numbers.
- Hetzner's €4.29/TB and IONOS's £6/500GB set a low price ceiling for generic managed Nextcloud; TailCloud's differentiation has to be the Tailscale experience and link sharing, not price per GB [14][15].
- Prices are volatile and promotional: Dropbox's Plus price includes three free months, Sync discounts the first year and Tresorit shows a 20% annual discount [1][6][8]. Filen and pCloud display promotional pricing [9][12].

## Sources

[1] https://www.dropbox.com/plans — Dropbox plans and pricing
[2] https://one.google.com/about/plans — Google One plans and pricing
[3] https://www.microsoft.com/en-us/microsoft-365/buy/compare-all-microsoft-365-products — Compare Microsoft 365 plans and pricing
[4] https://wetransfer.com/pricing — WeTransfer pricing
[5] https://proton.me/drive/pricing — Proton Drive pricing and plans
[6] https://www.sync.com/pricing-individual — Sync pricing for individuals
[7] https://www.sync.com/pricing — Sync pricing for teams
[8] https://tresorit.com/pricing/personal — Tresorit SecureCloud pricing for individuals
[9] https://filen.io/pricing — Filen pricing
[10] https://internxt.com/pricing — Internxt cloud storage pricing
[11] https://www.jottacloud.com/en/pricing — Jottacloud pricing
[12] https://www.pcloud.com/cloud-storage-pricing-plans — pCloud pricing plans
[13] https://help.pcloud.com/article/plan-details — pCloud Help Center - Plan Details
[14] https://www.hetzner.com/storage/storage-share — Hetzner Storage Share - managed Nextcloud
[15] https://www.ionos.co.uk/office-solutions/managed-nextcloud-hosting — IONOS Managed Nextcloud hosting
[16] https://cloudron.io/pricing.html — Cloudron pricing
[17] https://elest.io/pricing — Elestio managed hosting pricing
[18] https://massivegrid.com/nextcloud — MassiveGRID managed Nextcloud hosting
[19] https://www.cloudhosting.lv/nextcloud-hosting — CloudHosting.lv Nextcloud hosting
[20] https://www.stellarhosted.com/software/seafile — Stellar Hosted managed Seafile pricing
[21] https://www.seafile.com/en/pricing — Seafile pricing
[22] https://obsidian.md/pricing — Obsidian pricing
[23] https://tailscale.com/pricing — Tailscale pricing
[24] https://tailscale.com/docs/features/taildrive — Taildrive - Tailscale Docs
[25] https://www.heise.de/en/news/Data-protection-trumps-price-Cloud-users-prefer-to-pay-more-for-EU-servers-10962646.html — Data protection trumps price: Cloud users prefer to pay more for EU servers
[26] https://betakit.com/tailscale-catches-ai-tailwinds-as-it-nears-40000-paid-business-customers — Tailscale catches AI tailwinds as it nears 40,000 paid business customers
[27] https://selfhosted-survey-2025.deployn.de — Self-Hosted Community Survey 2025
[28] https://retyc.com/blog/retyc-vs-wetransfer-vs-smash — WeTransfer, Smash or Retyc: who pays, who hosts, who can read your files?
[29] https://www.theguardian.com/technology/2025/jul/16/wetransfer-user-content-ai-artificial-intelligence — WeTransfer says user content will not be used to train AI after backlash
[30] https://gummysearch.com/r/Tailscale — r/Tailscale subreddit stats
[31] https://reddapi.dev/subreddits/selfhosted/insights — r/selfhosted subreddit insights
[32] https://docs.filen.io/docs/web — Filen Docs - Introduction
[33] https://subriff.com/subreddit/selfhosted — r/selfhosted subscriber stats
[34] https://elest.io/open-source/nextcloud — Elestio - Fully Managed Nextcloud
