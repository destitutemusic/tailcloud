# Hosted TailCloud storage node: infrastructure and unit costs

**Research ticket:** #56 (parent #53). **Prices captured:** 2026-12-31. **Currency:** GBP unless a native price is shown. **VAT:** supplier prices are list prices ex-VAT; retail prices in the margin tables are UK VAT-inclusive (20%). All figures are list prices, not negotiated rates.

## Bottom line

- The cheapest and simplest architecture for 0–1,000 customers is one or more **Hetzner dedicated storage servers** (SX135) with local HDDs in RAIDZ2 and a **Hetzner Storage Box** offsite copy, not Hetzner Cloud block volumes or object storage.[81][99][88]
- A single SX135 costs **€449/month ex-VAT** plus €224 setup, has 8×22 TB SATA HDDs, 2×1.92 TB NVMe, 128 GB RAM, a 1 Gbps port and unlimited traffic.[81][99] A 20 TB BX41 Storage Box costs **€40.60/month ex-VAT** with unlimited traffic.[88]
- At 1,000 customers and 1 TB each (1× download per month), the modelled infrastructure cost is **£5.49/customer/month** versus £7.89 for Hetzner Object Storage, £7.99 for Wasabi and £16.26 for Cloudflare R2, including offsite backup.[^model]
- For the reference mix (70% at 100 GB, 25% at 1 TB, 5% at 5 TB; average 0.57 TB), total cost is **£4.65/customer/month at 1,000 customers** and **£4.27 at 10,000**, before payment fees. At £10/month VAT-inclusive, gross margin is 44.2% and 48.8% respectively.[^model]
- Break-even is **130 customers** for the reference mix at £10, **116** for 100 GB-only at £10 and **279** for 1 TB-only at £10. A 5 TB customer is loss-making at £20 and needs a price around £40–45/month.[^model]
- **Egress is the main sensitivity.** At 1 TB stored and 10× monthly downloads, dedicated cost rises to £16.51/customer while Wasabi stays at £7.99 with no egress fees; Wasabi is the cheapest option for heavy downloaders, but it has a 90-day minimum storage duration.[65][^model]

[^model]: Computed by `hosted-storage-cost-model.py` in this directory; the output tables are reproduced below. The script is the authoritative arithmetic.

## Scope, currency and VAT

- Supplier prices were captured from official pricing pages on 2026-12-31. The ECB reference rate on 30 December 2026 was 1 EUR = 0.83448 GBP and 1 EUR = 1.0597 USD, so 1 USD = £0.78747; conversions use those rates.[92]
- UK standard VAT is 20%.[91] Supplier prices are modelled ex-VAT. Retail prices are modelled VAT-inclusive, so net revenue for a £5 / £10 / £20 price is £4.17 / £8.33 / £16.67.[91]
- The model excludes customer acquisition, refunds/chargebacks, hardware purchase outside the Hetzner list price, and engineering beyond the illustrative founder-time line. Selling B2B with VAT added on top would improve margins by roughly 20 percentage points because net revenue would be the full ex-VAT price.
- The reference customer mix is 70% at 100 GB, 25% at 1 TB and 5% at 5 TB, which averages 0.57 TB/customer. The mix is an assumption, not a provider figure.

## Object storage list prices

| Provider / plan | List price (native, ex-VAT) | ≈ GBP per TB/month | Egress | Requests, minimums, notes | Source |
|---|---|---:|---|---|---|
| Cloudflare R2 Standard | $0.0185/GB-month ($18.50/TB) from 1 Jan 2027; $0.015/GB-month for existing PAYG subs until 15 Mar 2027 | £14.57 | Free; no egress charges for any storage class | Class A $4.50/million, Class B $0.36/million; 10 GB-month free; no minimum | [63][95] |
| Backblaze B2 | $6.95/TB/month | £5.47 | Free up to 3× stored; overage $0.01/GB ($10/TB) | No minimum file size or duration; Class A/B/C API calls free; Class D $0.004/10,000 calls after 2,500/day | [64] |
| Wasabi Pay as You Go | $7.99/TB/month | £6.29 | No egress fees | No API fees; minimum monthly charge tied to 1 TB active storage per account; 90-day minimum storage duration | [65] |
| IDrive e2 | $0.00695/GB-month ($6.95/TB); annual $69.50/TB/year (~$5.79/TB/month) | £5.47 monthly; £4.56 annual | Free up to 3× stored; overage $0.01/GB | Minimum fee $6.95 (1 TB); free API calls; no minimum retention; first-year promo $34.75/TB | [66] |
| Storj Standard | $7/TB/month storage + $7/TB egress | £5.51 storage; £5.51/TB egress | $7/TB | $5/month account minimum; 30-day minimum retention; 50 KB minimum object | [67] |
| Scaleway Object Storage (Paris) | €0.01606/GB-month Multi-AZ (€16.06/TB); €0.00803/GB-month One Zone (€8.03/TB) | £13.40 Multi-AZ; £6.70 One Zone | 75 GB/month free, then €0.01/GB (€10/TB) | Requests and ingress included; prices before tax | [77] |
| OVHcloud Object Storage (UK) | Multi-Zone Standard first 50 TiB £0.012118/GiB-month (~£12.41/TiB); Single Zone Standard ~£6.23/TiB | £12.41/TiB Multi-Zone; £6.23/TiB Single Zone | External traffic free; no exit fees | API calls free; minimum storage duration applies only to cold classes | [96][69] |
| Hetzner Object Storage | €6.49/month base includes 1 TB storage + 1 TB egress; extra storage €6.26/TB; extra egress €1.00/TB | £5.42 base; £5.22/TB extra | €1.00/TB over 1 TB included | S3-compatible; charge applies per hour with at least one active bucket | [86] |
| Contabo Object Storage | From €2.49/month (tier prices not published on the page) | From £2.08 | Unlimited transfer included | S3-compatible; available only to existing Contabo customers | [79] |

Notes: R2's list price is rising from $0.015 to $0.0185/GB-month on 1 January 2027 for new subscriptions, so the higher rate is used in the model as the conservative 2027 rate.[95] Cloudflare's 10 GB-month free tier is not material at 100 GB+ per customer. Storj's $5 minimum and 30-day retention and Wasabi's 1 TB account minimum and 90-day duration matter for small or churning tenants.[65][67]

## VPS, dedicated server and block storage list prices

| Provider / plan | Specification | List price (native, ex-VAT) | ≈ GBP/month | Included traffic / egress | Source |
|---|---|---:|---:|---|---|
| Hetzner SX135 (dedicated) | 8×22 TB SATA HDD, 2×1.92 TB NVMe, 128 GB RAM, 1 Gbps | €449.00/month + €224 setup | £374.68 | Unlimited traffic | [81][99] |
| Hetzner SX65 (dedicated) | 4×22 TB SATA HDD, 2×1 TB NVMe, 64 GB RAM | €274.00/month + €134 setup | £228.65 | Same dedicated product family | [81] |
| Hetzner Cloud CPX22 (shared vCPU) | 2 vCPU, 4 GB RAM, 80 GB NVMe | €16.99/month | £14.18 | 20 TB included in EU; €1.00/TB extra | [82] |
| Hetzner Cloud CPX02 (shared vCPU) | 1 vCPU, 1 GB RAM, 20 GB NVMe | €5.49/month | £4.58 | 20 TB included in EU; €1.00/TB extra | [82] |
| Hetzner Cloud Volume (block) | SSD, 10 GB–10 TB, triple-replicated | €0.0572/GB-month = €57.20/TB | £47.73/TB | n/a | [87] |
| Hetzner Cloud snapshot | Per GB stored | €0.0143/GB-month = €14.30/TB | £11.93/TB | n/a | [83] |
| Hetzner Storage Box BX41 | 20 TB HDD, snapshots, WebDAV/SFTP/rsync | €40.60/month | £33.88 (£1.69/TB) | Unlimited traffic | [88] |
| Hetzner Storage Box BX11 | 1 TB HDD | €3.20/month | £2.67 | Unlimited traffic | [88] |
| Hetzner Storage Share NX31 | 10 TB managed Nextcloud, 10 users | €27.39/month | £22.86 (£2.29/TB) | Unlimited internal and external traffic | [14] |
| Netcup VPS 1000 G12.5 | 4 vCore, 8 GB RAM, 128 GB SSD | €14.50/month (12-month term) | £12.10 | Traffic flat rate | [75] |
| Netcup local block storage | Per GB, up to 8 TB | €0.012/GB-month = €12/TB | £10.01/TB | n/a | [75] |
| OVHcloud VPS-2 | 4 vCore, 8 GB RAM, 75 GB NVMe | £6.29/month | £6.29 | Unlimited traffic; weekly backup included | [100] |
| OVHcloud VPS-4 | 8 vCore, 24 GB RAM, 200 GB NVMe | £17.34/month | £17.34 | Unlimited traffic; weekly backup included | [100] |
| Contabo Cloud VPS 4 | 4 vCPU, 8 GB RAM, 100 GB SSD | $7.70/month list ($6.93 first 24 months) | £6.06 | Unlimited inbound/outbound traffic | [78] |
| IONOS VPS | From 1 vCore, 2 GB RAM, 60 GB NVMe | From £5/month | £5.00 | Unlimited traffic | [80] |

The block-volume line is the most important negative result: Hetzner Cloud volumes cost €0.0572/GB-month, or **£47.73/TB/month**, roughly nine times the £5.22/TB incremental cost of Hetzner Object Storage.[86][87] Volumes are suitable for small hot working sets, not for storing customer file libraries. Netcup's local block storage at £10.01/TB/month is cheaper than Hetzner volumes but still about twice Hetzner Object Storage and about three times the amortised SX135 raw storage cost.[75][^model]

Storage Box and Storage Share are attractive for backups and simple sharing, but they are not a drop-in primary store for a multi-tenant TailCloud Host node: Storage Box is a backup product with WebDAV/SFTP/rsync access (10 concurrent connections across the BX range) and Storage Share is a managed Nextcloud instance.[88][14] Neither is modelled as primary storage.

## Redundancy, backups, payment fees and fixed overhead

- **Offsite copy:** the model uses a 1× copy on Hetzner Storage Box BX41 at £33.88 per 20 TB, i.e. £1.69/TB/month, with unlimited traffic.[88] A cross-provider alternative is Backblaze B2 at $6.95/TB/month (£5.47/TB) with free egress up to 3× stored for restores.[64] Wasabi is £6.29/TB but imposes a 1 TB minimum and 90-day minimum duration.[65]
- **Snapshots:** Hetzner Cloud snapshots are €0.0143/GB-month (£11.93/TB/month), which is expensive for bulk data; Storage Box includes automated snapshots, and Hetzner Cloud volumes are triple-replicated.[83][88][87] The SX135 has no provider-managed RAID: RAIDZ2, 80% fill and a 36-month server life are our assumptions, not Hetzner specifications.
- **Payment processing:** Stripe UK charges 1.5% + £0.20 for standard UK cards and 2.5% + £0.20 for EU cards.[90] The model uses the 2.5% + £0.20 EU-card rate as the conservative case. On a £5 / £10 / £20 VAT-inclusive charge that fee is 6.5% / 4.5% / 3.5% of gross respectively; on UK cards it is 5.5% / 3.5% / 2.5%.
- **Fixed ops:** £440.45/month at up to 1,000 customers, comprising UptimeRobot Solo monitoring at $144/year (~£9.45/month), a domain at ~£1/month (assumption: ~£12/year at an at-cost registrar), £30/month admin/email/accounting, and 10 hours/month of founder/ops time at £40/hour (£400).[93][97] At 10,000 customers the fixed line is assumed to rise to £3,000/month for a part-time ops engineer. Support is a variable £0.50/customer/month (about one minute per customer per month at £30/hour). These founder, domain and admin figures are illustrative assumptions, not supplier quotes.

## Cost model (Python-computed)

The exact script is `hosted-storage-cost-model.py`; run `python3 hosted-storage-cost-model.py` to reproduce. It uses the Hetzner SX135 dedicated architecture: €449/month + €224 setup amortised over 36 months, 8×22 TB in RAIDZ2 (132 TB usable), 80% fill target (105.6 TB/node), 1 Gbps port (259.2 TB/month at 80% utilisation), Storage Box BX41 offsite backup, and the fixed/support/payment assumptions above. Supplier prices are ex-VAT; customer prices are VAT-inclusive.

### Per-customer monthly cost by storage tier (GBP, before payment fees)

| Tier | Customers | Primary | Offsite backup | Support | Fixed ops | Total |
|---|---:|---:|---:|---:|---:|---:|
| 100 GB | 100 | 3.80 | 0.34 | 0.50 | 4.40 | 9.04 |
| 100 GB | 1,000 | 0.38 | 0.17 | 0.50 | 0.44 | 1.49 |
| 100 GB | 10,000 | 0.38 | 0.17 | 0.50 | 0.30 | 1.35 |
| 1 TB | 100 | 3.80 | 1.69 | 0.50 | 4.40 | 10.40 |
| 1 TB | 1,000 | 3.80 | 1.69 | 0.50 | 0.44 | 6.43 |
| 1 TB | 10,000 | 3.61 | 1.69 | 0.50 | 0.30 | 6.10 |
| 5 TB | 100 | 18.99 | 8.47 | 0.50 | 4.40 | 32.37 |
| 5 TB | 1,000 | 18.23 | 8.47 | 0.50 | 0.44 | 27.64 |
| 5 TB | 10,000 | 18.01 | 8.47 | 0.50 | 0.30 | 27.28 |

At 100 customers, one SX135 is shared even by 100 GB tenants, so fixed and node costs dominate; at 1,000+ the per-customer storage cost converges to roughly £5.49/TB including backup (€4.25/TB primary + €2.03/TB backup at the model's FX and fill assumptions).

### Reference mix: total monthly cost and margin at £10/customer (VAT-inclusive)

| Customers | Stored TB | Nodes | Backup boxes | Primary | Backup | Support | Fixed | Payment | Total | Net revenue | Margin | Margin % | Cost/customer |
|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| 100 | 57.0 | 1 | 3 | 379.87 | 101.64 | 50.00 | 440.45 | 45.00 | 1,016.96 | 833.33 | -183.63 | -22.0% | 10.17 |
| 1,000 | 570.0 | 6 | 29 | 2,279.24 | 982.52 | 500.00 | 440.45 | 450.00 | 4,652.21 | 8,333.33 | 3,681.12 | 44.2% | 4.65 |
| 10,000 | 5,700.0 | 54 | 285 | 20,513.19 | 9,655.77 | 5,000.00 | 3,000.00 | 4,500.00 | 42,668.96 | 83,333.33 | 40,664.38 | 48.8% | 4.27 |

The 100-customer reference mix is loss-making at a flat £10 because one server and the fixed founder time are spread over only 100 tenants; this is the main argument for a higher launch price or for not counting founder time as a cash cost in the first months.

### Gross margin at £5 / £10 / £20 per month (VAT-inclusive retail)

Cost includes primary storage, offsite backup, support and fixed ops; margin also deducts Stripe fees.

| Tier | Customers | Cost/customer | £5/month | £10/month | £20/month |
|---|---:|---:|---:|---:|---:|
| 100 GB | 100 | 9.04 | -5.20 (-124.8%) | -1.16 (-13.9%) | 6.92 (41.5%) |
| 100 GB | 1,000 | 1.49 | 2.35 (56.4%) | 6.39 (76.7%) | 14.48 (86.9%) |
| 100 GB | 10,000 | 1.35 | 2.49 (59.8%) | 6.53 (78.4%) | 14.62 (87.7%) |
| 1 TB | 100 | 10.40 | -6.56 (-157.3%) | -2.51 (-30.2%) | 5.57 (33.4%) |
| 1 TB | 1,000 | 6.43 | -2.59 (-62.2%) | 1.45 (17.4%) | 9.53 (57.2%) |
| 1 TB | 10,000 | 6.10 | -2.26 (-54.3%) | 1.78 (21.4%) | 9.86 (59.2%) |
| 5 TB | 100 | 32.37 | -28.53 (-684.6%) | -24.48 (-293.8%) | -16.40 (-98.4%) |
| 5 TB | 1,000 | 27.64 | -23.80 (-571.3%) | -19.76 (-237.1%) | -11.68 (-70.1%) |
| 5 TB | 10,000 | 27.28 | -23.43 (-562.4%) | -19.39 (-232.7%) | -11.31 (-67.9%) |

The viable price ladder implied by this table is: 100 GB at £5–10, 1 TB at £15–20, and 5 TB at £40+; a £20 plan cannot cover a 5 TB tenant on dedicated storage once backup, support and payment fees are included.

### Break-even customers to cover fixed ops

| Average storage | £5/month | £10/month | £20/month |
|---|---:|---:|---:|
| 100 GB | 266 | 116 | 56 |
| 1 TB | never ≤50k | 279 | 60 |
| 5 TB | never ≤50k | never ≤50k | never ≤50k |
| Reference mix (0.57 TB) | 1,468 | 130 | 58 |

Break-even is computed by scanning customer counts from 1 upward with the same stepwise node/backup costs and fixed £440.45/month; "never" means the contribution margin is negative at that price. The headline break-even at the reference mix and £10 is **130 customers**.

### Egress sensitivity: infrastructure cost per customer (GBP/month, including backup)

Download ratio is TB downloaded per TB stored per month, at 1,000 customers.

| Tier | Download ratio | Dedicated SX135 | Hetzner Object Storage | Wasabi | Cloudflare R2 |
|---|---:|---:|---:|---:|---:|
| 1 TB | 1× | 5.49 | 7.89 | 7.99 | 16.26 |
| 1 TB | 3× | 6.25 | 9.56 | 7.99 | 16.26 |
| 1 TB | 10× | 16.51 | 15.40 | 7.99 | 16.26 |
| 5 TB | 1× | 26.70 | 38.90 | 39.93 | 81.31 |
| 5 TB | 3× | 30.50 | 47.25 | 39.93 | 81.31 |
| 5 TB | 10× | 81.79 | 76.45 | 39.93 | 81.31 |

The dedicated server has unlimited traffic on a 1 Gbps port, so extra downloads cost nothing until the port or node count is exhausted; at 1,000 customers and 1 TB each, the storage-driven 10 nodes can absorb about 2.6× average download before egress forces extra nodes. A 5 TB customer base at 10× downloads needs roughly 193 SX135 nodes (versus 48 for storage alone), which is why the dedicated cost rises to £81.79/customer.[^model]

Hetzner Object Storage charges €1/TB over 1 TB included, Wasabi charges no egress fees, and Backblaze B2 is free up to 3× stored and then $10/TB.[86][65][64]

Cloudflare R2 is free-egress at a much higher storage rate.[63] That B2 10× overage on 1 TB would add about £55/customer/month, so B2 is not an egress hedge.[^model]

## Recommendation and where it breaks

1. **0–1,000 customers: Hetzner dedicated storage server + Storage Box.** Start with an SX65 (€274/month, 4×22 TB HDD) below roughly 35 TB of used storage, and move to an SX135 (€449/month, 8×22 TB HDD) as soon as the reference mix exceeds that.[81] Put one SX135 host per 100–200 customers, run RAIDZ2, back up to a Storage Box BX41 (20 TB, €40.60/month) and keep a second node for N+1 availability once an SLA matters.[88] At 1,000 customers the modelled cost is £5.49/customer/month at 1 TB; at the reference mix it is £4.65 before payment fees.
2. **If TailCloud supports an S3 backend, use object storage for the 0–1,000 phase as the low-ops option.** Hetzner Object Storage is the cheapest S3-compatible option at £5.22/TB incremental storage with £1/TB egress and a €6.49/month base that includes 1 TB storage and 1 TB egress.[86] It costs 44% more than dedicated at 1× egress (£7.89 vs £5.49 at 1 TB/1,000 customers) but removes RAID, patching and capacity planning from the operator.
3. **Wasabi is the heavy-egress hedge.** At £6.29/TB and no egress fees it is cheaper than dedicated above roughly 5× downloads for 1 TB tenants and above roughly 5–6× for 5 TB tenants, but the 90-day minimum storage duration and 1 TB account minimum reduce flexibility.[65] Cloudflare R2 has the best egress terms but its $0.0185/GB-month storage is £14.57/TB, about 2.6× Backblaze B2 and 2.8× Hetzner Object Storage.[63][64]
4. **Past 1,000 customers the dedicated model still wins on price but becomes operationally heavy:** 6 SX135 nodes at 1,000 customers and 54 at 10,000 for the reference mix, plus backup boxes and 1 Gbps port management.[^model] At that point move primary storage to an object store (Wasabi if egress-heavy, Hetzner Object Storage if EU-local and lowest cost) or automate node provisioning and monitoring; at 10,000 customers the modelled dedicated cost is still only £4.27/customer at the reference mix, so the argument for switching is operational simplicity, not unit cost.
5. **Where the model breaks:** a single SX135 is a single point of failure until a second node is added; 1 Gbps gives ~259 TB/month of planned egress per node; 5 TB tenants need a £40+ price; fixed founder and admin time makes fewer than ~130 reference-mix customers unprofitable at £10; Hetzner Cloud block volumes at £47.73/TB and Cloud snapshots at £11.93/TB are uneconomic for bulk file storage.[87][83][^model]

## Caveats

- Prices are list prices as displayed on 2026-12-31 and exclude VAT. OVHcloud's price page marks new prices effective 1 February 2027, and Scaleway warns that some product prices change from 1 January 2027; R2 changes on 1 January 2027 for new subscriptions.[96][74][95]
- Unlimited traffic on Hetzner dedicated servers and the other "unlimited" VPS plans is subject to the provider's acceptable-use policy and fair-use limits; the 1 Gbps port is the physical egress ceiling in the model.[99]
- The founder-time, support-time, domain, admin and 10,000-customer ops figures are illustrative planning assumptions, not supplier quotes. They should be replaced with actual time tracking once TailCloud has live customers.
- Object storage prices are shown in native currency and converted at the ECB rate; non-GBP prices will move with FX. The model does not include currency hedging.

## Sources

[14] https://www.hetzner.com/storage/storage-share — Hetzner Storage Share - managed Nextcloud
[63] https://developers.cloudflare.com/r2/pricing — Cloudflare R2 pricing
[64] https://www.backblaze.com/cloud-storage/pricing — Backblaze B2 Cloud Storage pricing
[65] https://wasabi.com/pricing — Wasabi pricing
[66] https://www.idrive.com/e2/pricing — IDrive e2 pricing
[67] https://www.storj.io/pricing — Storj pricing
[69] https://www.ovhcloud.com/en/public-cloud/object-storage — OVHcloud Object Storage
[74] https://www.scaleway.com/en/pricing — Scaleway pricing
[75] https://www.netcup.com/en/server/vps — Netcup VPS pricing
[77] https://www.scaleway.com/en/pricing/storage — Scaleway storage pricing
[78] https://contabo.com/en/vps — Contabo VPS pricing
[79] https://contabo.com/en/object-storage — Contabo Object Storage pricing
[80] https://www.ionos.co.uk/servers/vps — IONOS VPS pricing
[81] https://www.hetzner.com/dedicated-rootserver — Hetzner dedicated servers pricing
[82] https://www.hetzner.com/cloud/regular-performance — Hetzner Cloud Regular Performance pricing
[83] https://www.hetzner.com/cloud/cost-optimized — Hetzner Cloud Cost-Optimized pricing
[86] https://www.hetzner.com/storage/object-storage — Hetzner Object Storage pricing
[87] https://www.hetzner.com/cloud/block-storage — Hetzner Cloud block storage pricing
[88] https://www.hetzner.com/storage/storage-box/?country=gb — Hetzner Storage Box pricing
[90] https://stripe.com/gb/pricing — Stripe UK pricing
[91] https://www.gov.uk/vat-rates — UK VAT rates
[92] https://www.ecb.europa.eu/stats/policy_and_exchange_rates/euro_reference_exchange_rates/html/index.en.html — ECB euro reference exchange rates
[93] https://uptimerobot.com/pricing — UptimeRobot pricing
[95] https://developers.cloudflare.com/changelog/post/2026-12-08-r2-pricing-update — Cloudflare R2 pricing update changelog
[96] https://www.ovhcloud.com/en-gb/public-cloud/prices — OVHcloud Public Cloud prices (UK)
[97] https://www.cloudflare.com/products/registrar — Cloudflare Registrar pricing
[99] https://www.hetzner.com/dedicated-rootserver/sx135 — Hetzner SX135 dedicated server
[100] https://www.ovhcloud.com/en-gb/vps — OVHcloud VPS pricing (UK)
