#!/usr/bin/env python3
"""TailCloud hosted storage node unit-cost model (list prices, 2026-12-31).

Currency: GBP. Infrastructure list prices are ex-VAT; customer prices in the
margin tables are UK VAT-inclusive retail prices (VAT at 20%). FX is the ECB
reference rate for 30 Dec 2026 (1 EUR = 0.83448 GBP; 1 EUR = 1.0597 USD).

Run: python3 cost_model.py
"""

from math import ceil

# --- FX (ECB reference rates, 30 Dec 2026) ---------------------------------
EUR_GBP = 0.83448
EUR_USD = 1.0597
USD_GBP = EUR_GBP / EUR_USD  # ~0.78747

# --- Dedicated-server reference architecture -------------------------------
# Hetzner SX135: 8 x 22 TB SATA HDD, 2 x 1.92 TB NVMe, 128 GB RAM, 1 Gbps,
# unlimited traffic, EUR 449/month ex-VAT, EUR 224 one-off setup.
NODE_EUR = 449.00
NODE_SETUP_EUR = 224.00
NODE_LIFE_MONTHS = 36
NODE_EFFECTIVE_EUR = NODE_EUR + NODE_SETUP_EUR / NODE_LIFE_MONTHS

# RAIDZ2 across 8 x 22 TB = 6 data drives = 132 TB usable. Plan for 80% fill.
USABLE_TB = 6 * 22.0
FILL_TARGET = 0.80
CAPACITY_TB_PER_NODE = USABLE_TB * FILL_TARGET  # 105.6 TB

# 1 Gbps sustained for a month = 324 TB; use 80% for planning = 259.2 TB.
EGRESS_TB_PER_NODE = (1e9 / 8 * 2_592_000) / 1e12 * 0.80

# Offsite backup: Hetzner Storage Box BX41, 20 TB, EUR 40.60/month, unlimited
# traffic. Boxes are bought in 20 TB increments.
BACKUP_BOX_EUR = 40.60
BACKUP_BOX_TB = 20.0

# Alternative primary stores (for comparison / egress sensitivity).
HOBJ_BASE_EUR = 6.49          # includes 1 TB storage + 1 TB egress
HOBJ_INCLUDED_TB = 1.0
HOBJ_EXTRA_TB_EUR = 6.26
HOBJ_EGRESS_EUR_PER_TB = 1.00
CPX22_EUR = 16.99             # host/control node if primary is object storage
CPX22_CUSTOMERS = 100
R2_USD_PER_GB_MONTH = 0.0185  # from 2027-01-01; current is 0.015 until Mar 2027
WASABI_USD_PER_TB_MONTH = 7.99
B2_USD_PER_TB_MONTH = 6.95

# --- Fixed and variable operating assumptions (illustrative) ---------------
MONITORING_USD = 12.00                      # UptimeRobot Solo, $144/yr
MONITORING_GBP = MONITORING_USD * USD_GBP
DOMAIN_GBP = 1.00                           # ~GBP 12/yr, at-cost registrar
ADMIN_GBP = 30.00                           # accounting/email/invoicing
FOUNDER_GBP = 400.00                        # 10 h/month at GBP 40/h
BASE_FIXED_GBP = MONITORING_GBP + DOMAIN_GBP + ADMIN_GBP + FOUNDER_GBP
FIXED_BY_N = {100: BASE_FIXED_GBP, 1_000: BASE_FIXED_GBP, 10_000: 3_000.00}
SUPPORT_GBP_PER_CUSTOMER = 0.50             # ~1 min/customer/month at GBP 30/h

# --- Commercial assumptions -------------------------------------------------
VAT = 0.20
PAYMENT_RATE = 0.025      # Stripe EU cards 2.5%; UK cards are 1.5%
PAYMENT_FIXED = 0.20      # per successful charge
PRICE_POINTS = [5.0, 10.0, 20.0]  # retail prices, GBP incl. VAT
MIX = [(0.1, 0.70), (1.0, 0.25), (5.0, 0.05)]  # (TB per customer, share)
REF_TB = sum(tb * share for tb, share in MIX)  # 0.57 TB average


def gbp_from_eur(x):
    return x * EUR_GBP


def backup_cost(total_tb):
    boxes = ceil(total_tb / BACKUP_BOX_TB)
    return boxes * BACKUP_BOX_EUR * EUR_GBP, boxes


def dedicated_primary(total_tb, egress_tb):
    storage_nodes = ceil(total_tb / CAPACITY_TB_PER_NODE)
    egress_nodes = ceil(egress_tb / EGRESS_TB_PER_NODE)
    nodes = max(storage_nodes, egress_nodes)
    return nodes * NODE_EFFECTIVE_EUR * EUR_GBP, nodes, egress_nodes


def customer_cost_dedicated(n, tb_each, fixed_gbp, egress_ratio=1.0):
    total_tb = n * tb_each
    primary, nodes, _ = dedicated_primary(total_tb, total_tb * egress_ratio)
    backup, boxes = backup_cost(total_tb)
    total = primary + backup + n * SUPPORT_GBP_PER_CUSTOMER + fixed_gbp
    return {
        "primary_pc": primary / n,
        "backup_pc": backup / n,
        "support_pc": SUPPORT_GBP_PER_CUSTOMER,
        "fixed_pc": fixed_gbp / n,
        "total_pc": total / n,
        "nodes": nodes,
        "boxes": boxes,
    }


def payment_fee(gross_price):
    return PAYMENT_RATE * gross_price + PAYMENT_FIXED


def net_revenue(gross_price):
    return gross_price / (1 + VAT)


def break_even(tb_each, price, max_n=50_000):
    for n in range(1, max_n + 1):
        total_tb = n * tb_each
        primary, _, _ = dedicated_primary(total_tb, total_tb)
        backup, _ = backup_cost(total_tb)
        cost = (primary + backup + n * SUPPORT_GBP_PER_CUSTOMER
                + BASE_FIXED_GBP + n * payment_fee(price))
        if n * net_revenue(price) >= cost:
            return n
    return None


def egress_sensitivity_costs(n, tb_each, ratio):
    """Infra GBP/customer/month at n customers, incl. offsite backup."""
    total_tb = n * tb_each
    egress_tb = total_tb * ratio
    # Dedicated SX135
    ded_primary, _, _ = dedicated_primary(total_tb, egress_tb)
    backup, _ = backup_cost(total_tb)
    ded = (ded_primary + backup) / n
    # Hetzner Object Storage primary + CPX22 host nodes + Storage Box backup
    hobj = (HOBJ_BASE_EUR + max(0.0, total_tb - HOBJ_INCLUDED_TB) * HOBJ_EXTRA_TB_EUR
            + max(0.0, egress_tb - HOBJ_INCLUDED_TB) * HOBJ_EGRESS_EUR_PER_TB)
    hobj += ceil(n / CPX22_CUSTOMERS) * CPX22_EUR
    hobj = gbp_from_eur(hobj)
    hobj_total = (hobj + backup) / n
    # Wasabi primary (free egress; 1 TB account minimum already exceeded at n>=100)
    wasabi = max(1.0, total_tb) * WASABI_USD_PER_TB_MONTH * USD_GBP
    wasabi_total = (wasabi + backup) / n
    # Cloudflare R2 primary (free egress), billed per GB (1 TB = 1000 GB)
    r2 = total_tb * 1000 * R2_USD_PER_GB_MONTH * USD_GBP
    r2_total = (r2 + backup) / n
    return ded, hobj_total, wasabi_total, r2_total


def money(x):
    return f"{x:,.2f}"


def pct(x):
    return f"{x:.1f}%"


def main():
    print("## Cost model assumptions")
    print()
    print(f"- FX: EUR/GBP {EUR_GBP:.5f}; USD/GBP {USD_GBP:.5f} (ECB, 30 Dec 2026)")
    print(f"- Node: Hetzner SX135 EUR {NODE_EUR:.2f}/mo + EUR {NODE_SETUP_EUR:.0f} "
          f"setup over {NODE_LIFE_MONTHS} months = EUR {NODE_EFFECTIVE_EUR:.2f}/mo")
    print(f"- Capacity/node: {USABLE_TB:.0f} TB RAIDZ2 usable x {FILL_TARGET:.0%} fill "
          f"= {CAPACITY_TB_PER_NODE:.1f} TB; egress port limit {EGRESS_TB_PER_NODE:.1f} TB/mo")
    print(f"- Offsite backup: BX41 EUR {BACKUP_BOX_EUR:.2f} per {BACKUP_BOX_TB:.0f} TB "
          f"(= GBP {gbp_from_eur(BACKUP_BOX_EUR/BACKUP_BOX_TB):.2f}/TB/mo)")
    print(f"- Fixed ops: GBP {BASE_FIXED_GBP:.2f}/mo at <=1,000 customers "
          f"(monitoring GBP {MONITORING_GBP:.2f}, domain GBP {DOMAIN_GBP:.2f}, "
          f"admin GBP {ADMIN_GBP:.2f}, founder GBP {FOUNDER_GBP:.2f}); "
          f"GBP {FIXED_BY_N[10_000]:.2f}/mo at 10,000")
    print(f"- Support: GBP {SUPPORT_GBP_PER_CUSTOMER:.2f}/customer/mo; VAT {VAT:.0%}; "
          f"payment {PAYMENT_RATE:.1%} + GBP {PAYMENT_FIXED:.2f} per charge")
    print(f"- Reference mix: {MIX}; average {REF_TB:.2f} TB/customer")
    print()

    print("## Per-customer monthly cost by storage tier (GBP, before payment fees)")
    print()
    print("| Tier | Customers | Primary | Offsite backup | Support | Fixed ops | Total |")
    print("|---|---:|---:|---:|---:|---:|---:|")
    for tb in (0.1, 1.0, 5.0):
        label = "100 GB" if tb < 0.5 else ("1 TB" if tb == 1.0 else "5 TB")
        for n in (100, 1_000, 10_000):
            c = customer_cost_dedicated(n, tb, FIXED_BY_N[n])
            print(f"| {label} | {n:,} | {money(c['primary_pc'])} | "
                  f"{money(c['backup_pc'])} | {money(c['support_pc'])} | "
                  f"{money(c['fixed_pc'])} | {money(c['total_pc'])} |")
    print()

    print("## Reference mix: total monthly cost and margin at GBP 10/customer (incl. VAT)")
    print()
    print("| Customers | Stored TB | Nodes | Backup boxes | Primary | Backup | Support | Fixed | Payment | Total | Net revenue | Margin | Margin % | Cost/customer |")
    print("|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|")
    for n in (100, 1_000, 10_000):
        total_tb = n * REF_TB
        primary, nodes, _ = dedicated_primary(total_tb, total_tb)
        backup, boxes = backup_cost(total_tb)
        fixed = FIXED_BY_N[n]
        support = n * SUPPORT_GBP_PER_CUSTOMER
        pay = n * payment_fee(10.0)
        total = primary + backup + fixed + support + pay
        rev = n * net_revenue(10.0)
        margin = rev - total
        print(f"| {n:,} | {total_tb:,.1f} | {nodes} | {boxes} | {money(primary)} | "
              f"{money(backup)} | {money(support)} | {money(fixed)} | {money(pay)} | "
              f"{money(total)} | {money(rev)} | {money(margin)} | {pct(margin/rev*100)} | "
              f"{money(total/n)} |")
    print()

    print("## Gross margin at GBP 5 / 10 / 20 per month (VAT-inclusive retail)")
    print()
    print("Cost includes primary storage, offsite backup, support and fixed ops; "
          "margin also deducts Stripe fees.")
    print()
    print("| Tier | Customers | Cost/cust | GBP 5 | GBP 10 | GBP 20 |")
    print("|---|---:|---:|---:|---:|---:|")
    for tb in (0.1, 1.0, 5.0):
        label = "100 GB" if tb < 0.5 else ("1 TB" if tb == 1.0 else "5 TB")
        for n in (100, 1_000, 10_000):
            c = customer_cost_dedicated(n, tb, FIXED_BY_N[n])["total_pc"]
            cells = []
            for p in PRICE_POINTS:
                m = net_revenue(p) - payment_fee(p) - c
                cells.append(f"{money(m)} ({pct(m/net_revenue(p)*100)})")
            print(f"| {label} | {n:,} | {money(c)} | " + " | ".join(cells) + " |")
    print()

    print("## Break-even customers to cover fixed ops (reference architecture)")
    print()
    print("| Average storage | GBP 5 | GBP 10 | GBP 20 |")
    print("|---|---:|---:|---:|")
    for tb, label in ((0.1, "100 GB"), (1.0, "1 TB"), (5.0, "5 TB"), (REF_TB, "Reference mix (0.57 TB)")):
        row = []
        for p in PRICE_POINTS:
            be = break_even(tb, p)
            row.append(f"{be:,}" if be else "never <=50k")
        print(f"| {label} | " + " | ".join(row) + " |")
    print()

    print("## Egress sensitivity: infra cost per customer (GBP/mo, incl. backup)")
    print()
    print("Download ratio = TB downloaded per TB stored per month, at 1,000 customers.")
    print()
    print("| Tier | Download ratio | Dedicated SX135 | Hetzner Object Storage | Wasabi | Cloudflare R2 |")
    print("|---|---:|---:|---:|---:|---:|")
    for tb, label in ((1.0, "1 TB"), (5.0, "5 TB")):
        for ratio in (1, 3, 10):
            ded, hobj, wasabi, r2 = egress_sensitivity_costs(1_000, tb, ratio)
            print(f"| {label} | {ratio}x | {money(ded)} | {money(hobj)} | "
                  f"{money(wasabi)} | {money(r2)} |")
    print()


if __name__ == "__main__":
    main()
