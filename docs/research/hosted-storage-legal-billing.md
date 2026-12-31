# Billing, legal and company setup for selling hosted TailCloud storage (UK)

**Research note for ticket #57. Not legal or tax advice.** This is desk research from primary/regulator sources, checked on 31 December 2026. Fees, thresholds and rules change; confirm the final structure and contracts with a UK solicitor and accountant before taking money. TailCloud is assumed to be the open-source Apache-2.0 project at `github.com/destitutemusic/tailcloud`, operated by a solo UK owner with no company yet.

## Recommended minimum viable setup

**Do before the first paying customer**

- **Incorporate a UK private limited company.** Online incorporation costs £100 and the company is usually registered within 24 hours.[140] A limited company separates the owner's personal assets from business liabilities; a sole trader is personally responsible for all business debts.[118] For a service that holds other people's files, the liability separation is worth the £100 and annual filing overhead.
- **Open a business bank account.** Sole traders are not legally required to have one, but separating finances makes accounting simpler.[145] Banks will ask a limited company for its Certificate of Incorporation and director details.[145]
- **Register with the ICO and budget the data protection fee.** For a micro organisation (turnover ≤ £632,000 or ≤ 10 staff) the fee is £52; direct debit reduces it by £5.[120] Check whether an exemption applies, but assume a hosting controller pays.
- **Use a merchant of record (MoR) for payments.** Paddle charges 5% + 50¢ per checkout transaction, works with sellers worldwide except its unsupported-country list (the UK is not listed), and pays out monthly with a $100 minimum.[101][144][113]
- Paddle acts as reseller and "seller on record" and is responsible for collecting and paying VAT/sales tax.[143]
- Stripe Managed Payments is an alternative MoR at 3.5% per successful transaction on top of standard Stripe processing fees.[146]
- Lemon Squeezy is not a viable new option: it stopped new sign-ups and will stop processing payments on 31 March 2027.[102]
- **Publish four documents before launch:** terms of service plus acceptable-use policy, privacy notice, data processing agreement (DPA), and a public subprocessor list.[135][171] If you use an MoR, the MoR's checkout terms also apply to the customer payment.
- **Offer the statutory 14-day cancellation right and design the checkout around it.** UK consumer contracts for services and digital content have a 14-day cancellation period by default.[133] If you want immediate access to digital content without the cancellation right, you need the consumer's express consent and acknowledgement that the right is lost.[133] From 1 January 2027, the UK's subscription-contract rules add 14-day initial and renewal cooling-off periods, reminder notices and easy exit arrangements.[153]
- **Run a real abuse channel.** Put a monitored email address or web form on the site, publish it in the terms, and act expeditiously once you have actual knowledge of unlawful content.[131][135] Under the EU Digital Services Act, a hosting provider must have an electronic notice-and-action mechanism; the DSA recitals say this applies to file storage and web-hosting services.[135]
- **Keep the hosted-service code private if you want.** Apache-2.0 permits commercial and hosted use and has no copyleft obligation to publish your service code; if you distribute modified code, comply with the licence's notice and licence-copy conditions.[137] The licence does not grant trademark rights.[137]
- **Check the TailCloud name before spending on branding.** A Companies House company-name registration does not give trade mark rights; they are separate regimes.[167] Search the UK trade marks register and consider filing in the relevant class (software/SaaS/hosting).

**Can wait (but plan for it)**

- **UK VAT registration** until taxable turnover exceeds £90,000; with a MoR, the platform is responsible for VAT on consumer supplies, but monitor your own turnover.[138][139]
- **EU VAT registrations / Non-Union VAT MOSS** if you sell digital services direct to EU consumers; a MoR handles this for you.[139][143]
- **US state sales tax registrations** if you sell direct; economic nexus thresholds are state-specific (Virginia: >$100,000 or 200 transactions).[162] A MoR handles sales tax in supported countries.[106]
- **Insurance** is not legally required for a solo owner with no employees, apart from employers' liability if you hire and motor insurance for business vehicles.[160] Get quotes early; professional indemnity starts around £7/month and micro-business cyber cover around £12.42/month, but a file-hosting business holding large data volumes may be rated higher.[159][158]
- **Trademark registration, lawyer-drafted contracts, formal SLA/service credits, and a CLA** can follow once there is revenue; a DCO sign-off is enough for most early outside contributions.[168][152]

## 1. Payments and tax

### Merchant of record vs payment processor

A payment processor (ordinary Stripe) makes you the merchant: you sell to the customer, you are responsible for indirect tax, and you decide where to register.

Stripe's standard UK card fee is 1.5% + £0.20, and Stripe Tax costs 0.5% per transaction where you are registered (Tax Basic) or from $90/month for Tax Complete.[106][108]

A merchant of record sells to the customer itself and resells to you: Paddle says it is the "seller on record" and responsible for VAT/sales tax, while Stripe describes Managed Payments as its merchant-of-record solution.[143][106]

| Provider | Model | Headline fee | Payout timing | Who handles VAT/GST/sales tax |
|---|---|---|---|---|
| Paddle | Merchant of record | 5% + 50¢ per checkout transaction[101] | Monthly; $100 minimum[113] | Paddle[143] |
| Stripe (standard) | Processor | 1.5% + £0.20 UK cards[106] | Standard Stripe schedule; first payout typically 7–14 days[114] | You; Stripe Tax is an add-on[108] |
| Stripe Managed Payments | Merchant of record | 3.5% per successful transaction plus standard processing[146] | Standard Stripe schedule[114] | Stripe[106] |
| Lemon Squeezy | Merchant of record (winding down) | 5% + 50¢; twice-monthly payouts[102] | Closed to new sign-ups; payments stop 31 Mar 2027[102] | Lemon Squeezy, until wind-down[102] |

For a £5–£50/month plan, the fixed fee matters. Paddle's 5% is 25p on £5 and £2.50 on £50, before the 50¢ fixed component.[101]

Stripe Managed Payments on a UK card is 3.5% + 1.5% + £0.20, i.e. 5% + £0.20: £0.45 on £5 and £2.70 on £50.[146][106]

Paddle's single all-in fee and monthly payout are simple; Stripe Managed Payments is slightly cheaper on UK cards and follows Stripe's payout schedule.[146][106][114]

**Recommendation:** default to Paddle as the simplest established MoR for a solo founder; use Stripe Managed Payments if Stripe's eligibility and product rules fit and you prefer faster payouts. Do not self-bill as merchant of record until volume justifies VAT/US-sales-tax administration.

### UK VAT and place of supply

The UK VAT registration threshold is £90,000 of taxable turnover.[138]

Digital services supplied to UK consumers are liable to UK VAT; supplies to consumers outside the UK are not UK VAT, but may be taxable where the consumer is.[139]

For B2C digital services into the EU, a UK business must either register for Non-Union VAT MOSS in an EU member state or register in each member state where it sells; if it sells through a third-party platform or marketplace, the platform is responsible for accounting for VAT instead of the business.[139]

HMRC's list of electronically supplied services includes "website supply or web hosting services".[139]

While you use an MoR, the MoR is the seller to the consumer and accounts for VAT on consumer sales.[143][139] You still have your own VAT position on the B2B supply of the service to the MoR and must watch the £90,000 threshold on your own taxable turnover.[138] Keep records of MoR payouts and statements; if VAT-registered, issue compliant invoices.

### US sales tax

The US has no national sales tax; states assert economic nexus at different thresholds.

Virginia, for example, requires remote sellers with more than $100,000 in annual gross retail sales or 200 or more transactions to Virginia customers to register.[162]

A merchant of record handles sales tax in supported countries, which is the main reason to use one for a global consumer product.[106][143]

If you sell direct through Stripe, turn on Stripe Tax's obligation monitoring and register as thresholds are crossed.[108]

## 2. Entity: sole trader vs private limited company

A sole trader is the simplest structure: you can start trading immediately, keep all profits after tax, and must register for Self Assessment if you earn more than £1,000 in a tax year.[118] The downside is unlimited personal liability: "you are personally responsible for all of the debts of the business".[118] A private limited company is a separate legal person; owners are responsible for business debts only up to the value of their financial investment, though directors still have personal duties and may need insurance.[118]

A company is registered with Companies House before trading. Online incorporation costs £100 and the company is usually registered within 24 hours; postal applications cost £124 and take 8–10 days.[140] After incorporation, directors must keep company and accounting records, prepare annual accounts, file a Company Tax Return, confirm the company information in a confirmation statement, and pay Corporation Tax on profits.[118] A limited company also needs a business bank account in practice; banks ask for the Certificate of Incorporation, director information, company number and registered address.[145]

**When incorporation makes sense:** before taking the first paying customer if you will store third-party files. The liability separation is the main reason, and the £100 fee is small compared with the downside of a data-loss or abuse claim against personal assets. A sole trader structure is acceptable for a free beta with friends; it is a poor fit for a paid hosting service holding customer data. If you incorporate, register the company for Corporation Tax and set up a bookkeeping/accounting routine from day one.

## 3. Data protection (UK GDPR / Data Protection Act 2018)

### Controller vs processor

UK GDPR defines a controller as the body that determines the purposes and means of processing, and a processor as a body that processes personal data on behalf of the controller.[171] A hosting operator will often be both: controller for its own account, billing, security and usage data, and processor for the customer's file content when it stores and serves files only on the customer's instructions.[171] Where you are a processor, your customer is the controller and needs a written contract with you.

### What the processor contract must contain

Article 28 requires a binding written contract setting out the subject-matter, duration, nature and purpose of processing, the types of personal data and categories of data subjects, and the controller's obligations and rights.[171] The processor must process only on documented instructions, ensure confidentiality, take Article 32 security measures, obtain authorisation before engaging subprocessors, assist with data subject rights and breach/security obligations, and delete or return data at the end of the service.[171] Subprocessors need prior specific or general written authorisation; if authorisation is general, the processor must tell the controller about intended changes so the controller can object.[171]

**Practical documents:** a DPA incorporating these terms; a public subprocessor list (for example hosting provider, email provider, payment MoR, support tooling); a data processing register; a retention schedule; and a security policy covering access control, encryption, backups and incident response. The privacy notice must give the Article 13 information: identity and contact details of the controller, purposes and legal basis, recipients, international transfers and safeguards, retention periods and data subject rights.[171]

### Breach notification

The controller must notify the ICO without undue delay and, where feasible, not later than 72 hours after becoming aware of a personal data breach, unless the breach is unlikely to result in a risk to individuals' rights and freedoms; a processor must notify the controller without undue delay.[171] Keep a record of every breach, even if not reportable.[171] Build a short incident procedure now: detect, contain, assess likelihood of risk, notify the ICO if required, tell affected customers, and record the decision.

### Data residency and international transfers

For international transfers, every restricted transfer must be covered by UK adequacy regulations, appropriate safeguards (such as the IDTA or the UK Addendum to the EU SCCs) with a transfer risk assessment, or a specific exception.[123] Keeping the hosting machine in the customer's tailnet in the UK avoids a restricted transfer of file content, but remote administration, support access, backups or monitoring from outside the UK can still be a transfer and need a mechanism.[123] State the hosting location, backup location and any remote access in the DPA and privacy notice.

### ICO registration fee

The ICO data protection fee has three tiers; the micro-organisation tier is £52 where turnover is at most £632,000 or staff are no more than 10.[120] Direct debit reduces the fee by £5.[120] Check the exemption rules if you believe no fee is due, but a paid hosting service processing customer personal data should budget for the fee.

## 4. Hosting liability and abuse

### UK hosting defence

The Electronic Commerce (EC Directive) Regulations 2002 give a hosting provider a defence from damages and criminal sanctions for storing information supplied by a recipient, provided it does not have actual knowledge of unlawful activity or information (or, for damages, awareness of facts making it apparent) and, on obtaining knowledge, acts expeditiously to remove or disable access.[131] This is the core UK safe harbour for user-uploaded files. Operationally, it means: publish an abuse contact, investigate notices promptly, remove or disable access when you have actual knowledge, and keep records of decisions.

### Online Safety Act 2023

The OSA's illegal-content duties apply to regulated user-to-user services and search services, not to every website. A "user-to-user service" is an internet service where content generated, uploaded or shared by a user may be encountered by another user; it does not matter whether content is actually shared if the service has a functionality that allows sharing.[154] A private, single-tenant file store where customers cannot encounter each other's content would normally fall outside that definition; adding public share links, team spaces where one customer's users can see another's uploads, or a marketplace feature could bring it in scope. If the service is in scope, Ofcom says the provider must carry out an illegal-content risk assessment, put safety protections in place, keep records, and complete the assessment within three months of launch.[134]

### EU Digital Services Act

The DSA applies to intermediary services offered to recipients in the EU, regardless of where the provider is established.[135]

Hosting services have a conditional exemption from liability where they lack actual knowledge of illegal content and act expeditiously on obtaining knowledge.[135]

Providers of hosting services must put easy-to-access, user-friendly notice-and-action mechanisms in place, allowing electronic notices with a substantiated explanation, exact URLs, notifier contact details and a good-faith statement.[135]

The DSA recitals expressly say the notice-and-action obligation applies to "file storage and sharing services, web hosting services, advertising servers and paste bins".[135]

The micro/small-enterprise exclusion in DSA Article 19 applies only to providers of "online platforms", not to every hosting provider; a small file-storage service that is not an online platform is still a hosting provider subject to the Article 16 notice-and-action mechanism.[135] Terms and conditions must state any restrictions on use, and any content-moderation policies, in clear, plain, intelligible and public language.[135]

### Practical abuse channel

For a solo operator, a shared `abuse@` mailbox or simple web form is enough at launch. Collect the information the DSA describes (explanation, URL, contact, good-faith statement) so you can assess notices consistently.[135] Log every report, acknowledge receipt, make a decision, and remove or disable access expeditiously where the content is clearly unlawful or infringing.[131][135] Publish an acceptable-use policy that prohibits illegal content, malware, CSAM, harassment, spam and unauthorised copyrighted material, and reserve the right to suspend accounts. Copyright complaints should go through the same channel: treat a sufficiently specific notice as knowledge, act expeditiously, and keep a record.[131] If the service adds user-to-user sharing, re-run the OSA assessment and expand the abuse process accordingly.[154]

## 5. Customer terms and consumer law

### Terms of service and acceptable use

The terms should cover: what the hosted service is (storage on the operator's machine in the customer's tailnet), account and payment terms, acceptable use, suspension/termination, data export and deletion, backup limitations, security responsibilities, liability caps, governing law and complaints. Under the DSA, terms must state restrictions and content-moderation policies in plain language.[135] The acceptable-use policy should be incorporated by reference and should give the operator a clear right to remove illegal content and suspend accounts.

### 14-day cancellation / withdrawal rights

UK distance contracts for services and digital content not supplied on a tangible medium have a 14-day cancellation period starting when the contract is entered into; the consumer can cancel without reason and without liability.[133] If you begin supplying digital content immediately, you must not begin before the end of the cancellation period unless the consumer has given express consent and acknowledged that the right to cancel will be lost.[133] For a subscription storage service, either honour the 14-day cancellation, or design a clear consent/acknowledgement step at checkout if relying on the digital-content exception; get advice on whether a hosted service is characterised as a service or digital content.

In the EU, the Consumer Rights Directive likewise gives a 14-day withdrawal period.[170] The digital-content exception applies only where performance began with the consumer's prior express consent and acknowledgement that the right is lost; the service exception applies only after the service has been fully performed and the consumer consented and acknowledged.[170] If you sell to EU consumers, mirror the stricter of the UK/EU rules in the checkout and terms.

### Auto-renewal and subscription rules (from 1 January 2027)

The UK's new subscription-contract rules apply to contracts entered into on or after 1 January 2027.[153] They include a 14-day initial cooling-off period starting on the day the contract is entered into, a renewal cooling-off period, reminder notices before renewals, key pre-contract information, arrangements that let consumers bring the contract to an end easily, and end-of-contract notices.[153] A monthly £5–£50 plan should therefore have: clear price and renewal disclosure at checkout, a reminder before renewal where required, a simple online cancel button or equivalent, and confirmation of cancellation. Check the guidance for the timing and content of reminder notices and the renewal cooling-off notice.[153]

### Liability caps and fairness

A trader cannot exclude or restrict liability for death or personal injury resulting from negligence by a consumer contract term or notice.[172] Other liability caps must be fair: an unfair term is not binding on the consumer, and a term is unfair if, contrary to good faith, it causes a significant imbalance in the parties' rights and obligations to the consumer's detriment.[172] A typical hosting cap (for example, a stated multiple of monthly fees paid, with a carve-out for death/personal injury, fraud and wilful misconduct) needs a fairness review; do not assume a cap is enforceable just because the customer clicked "agree".

### SLA and service credits

An SLA and service credits are optional commercial terms for a small hosting service. If you offer them, draft them as a clear remedy (for example, service credits for availability shortfalls), state whether they are the sole remedy, and make sure they do not conflict with the statutory rights consumers have under the Consumer Rights Act 2015. For business customers, an SLA with availability, support response and credit terms is a commercial choice, not a legal requirement.

### VAT invoicing

Invoices must include a unique identification number, the supplier's name, address and contact details, the customer's name and address, a clear description of the service, the supply date, invoice date, amounts charged, VAT amount if applicable, and the total.[166] A sole trader invoice must also show the trader's name and any business name used; a limited company must show its full registered name as on the Certificate of Incorporation.[166] With an MoR, the MoR handles the customer invoice/receipt as seller on record; the operator still keeps payout statements and accounts for its own supply to the MoR.[143]

## 6. Open source licence, branding and contributions

### Apache-2.0 and a paid hosted service

Apache-2.0 grants a perpetual, worldwide, royalty-free copyright licence to reproduce, prepare derivative works, publicly display, perform, sublicense and distribute the work, plus a patent licence.[137] It is permissive, not copyleft: you can run a paid hosted service, modify the code, and keep your service-specific code private. If you distribute the work or derivative works, you must include a copy of the licence, keep notices, mark modified files and include any NOTICE file; private hosted use without distribution does not trigger source-disclosure obligations.[137] The licence does not grant trademark rights.[137]

### TailCloud branding

As the project owner, you can use the TailCloud name for the hosted service, but do a clearance check first. Registering a company name at Companies House does not protect it under trade mark law; Companies House and the IPO are separate registers with different rules.[167] Search the UK trade marks register for identical/similar marks in the relevant classes (for example, software, SaaS, hosting), consider registering "TailCloud" (or "TailCloud Hosted"), and avoid language suggesting that contributors or the open-source project endorse the paid service. If an earlier mark exists in the relevant class, use a distinct brand or get advice.

### CLA and DCO

Apache projects use an Individual Contributor License Agreement (ICLA) for maintainers and large contributors, while small contributions are made under clause 5 of Apache-2.0.[152] A Contributor License Agreement is optional for TailCloud; it is most useful if you want to relicense, dual-license or create an explicit patent grant. A lightweight alternative is a Developer Certificate of Origin (DCO) sign-off, under which the contributor certifies that they created the contribution or have the right to submit it under the project's licence.[168] For a solo project, add a `CONTRIBUTING.md` requiring DCO sign-off (`Signed-off-by`) on commits and state that contributions are licensed under Apache-2.0; add a CLA only if you have a concrete licensing reason.

## 7. Insurance

The only insurance the law requires for a small business is employers' liability if people work for you and motor insurance for business vehicles.[160] Professional indemnity (PI) and cyber insurance are not legally required, but they are relevant: PI covers claims that your services caused a client financial loss, and cyber covers losses from data breaches, hacking or loss of digital data.[160] For a hosting service that stores customer files and may face a deletion, outage or breach claim, cyber cover is the more directly relevant policy; PI matters if you give advice or offer business SLAs.

Indicative UK costs from broker/industry guides: PI starts from about £7/month (around £81/year) for £1m cover for a low-risk freelancer or small business, with IT contractors among the cheapest 10% at about £8.05/month.[159] Cyber cover for a micro business under £250,000 turnover with a £100,000 limit starts from around £12.42/month; firms holding large volumes of personal or card data are "materially higher, priced individually".[158] These are "from" prices and assume basic controls; insurers will ask about MFA, backups and data volumes.[158]

**At launch:** not legally required for a solo owner with no staff. Get a cyber quote before the first paying customer, and a PI quote if you will serve businesses or promise an SLA. A micro operator can budget roughly £20/month combined at the low end (about £12.42 cyber + £7 PI), rising with data volume and limits.[158][159]

## 8. Costs at a glance

| Item | Typical cost | Source |
|---|---|---|
| UK Ltd incorporation (online) | £100; usually within 24 hours | [140] |
| ICO data protection fee (tier 1 micro) | £52; £5 discount by direct debit | [120] |
| Paddle MoR fee | 5% + 50¢ per checkout transaction | [101] |
| Stripe standard UK card fee | 1.5% + £0.20 | [106] |
| Stripe Managed Payments | 3.5% + standard processing | [146] |
| Stripe Tax | 0.5% per transaction, or from $90/month | [108] |
| PI insurance (low-risk, £1m) | from about £7/month | [159] |
| Cyber insurance (micro, £100k limit) | from about £12.42/month | [158] |

## Bottom line

The lightest legitimate setup is a UK private limited company (£100), an ICO tier-1 registration (£52), a merchant-of-record account (Paddle at 5% + 50¢, or Stripe Managed Payments at 3.5% + processing), and a four-document customer pack (terms/AUP, privacy notice, DPA, subprocessor list) with a real abuse channel. You can defer VAT registration until £90,000, insurance until you have business customers (but get quotes), trademark registration until the brand is proven, and lawyer-reviewed contracts until shortly before launch. The two things not to defer are the company/ICO registrations and a credible process for acting on abuse reports: those are the parts that protect the owner personally when something goes wrong.

## Sources

[101] https://www.paddle.com/pricing — Paddle pricing
[102] https://www.lemonsqueezy.com/pricing — Lemon Squeezy pricing
[106] https://stripe.com/gb/payments/pricing — Stripe Payments pricing (UK)
[108] https://stripe.com/tax/pricing — Stripe Tax pricing
[113] https://www.paddle.com/help/manage/get-paid/when-and-how-do-i-get-paid — Paddle: When and how do I get paid?
[114] https://docs.stripe.com/payouts — Receive payouts from Stripe
[118] https://www.gov.uk/set-up-business — Set up a business - GOV.UK
[120] https://ico.org.uk/for-organisations/data-protection-fee/data-protection-fee — Guide to the data protection fee - ICO
[123] https://ico.org.uk/for-organisations/uk-gdpr-guidance-and-resources/international-transfers/a-brief-guide-to-international-transfers — A brief guide to international transfers - ICO
[131] https://www.legislation.gov.uk/uksi/2002/2013/regulation/19 — eCommerce Regulations 2002 reg 19
[133] https://www.legislation.gov.uk/uksi/2013/3134/part/3 — Consumer Contracts Regulations 2013 Part 3
[134] https://www.ofcom.org.uk/online-safety/illegal-and-harmful-content/illegal-content-duties-under-the-online-safety-act — Ofcom illegal content duties
[135] https://eur-lex.europa.eu/eli/reg/2022/2065/oj/eng — EU Digital Services Act (Regulation 2022/2065)
[137] https://www.apache.org/licenses/LICENSE-2.0 — Apache License 2.0
[138] https://www.gov.uk/how-vat-works/vat-thresholds — How VAT works: VAT thresholds - GOV.UK
[139] https://www.gov.uk/guidance/the-vat-rules-if-you-supply-digital-services-to-private-consumers — VAT rules for supplies of digital services to consumers - GOV.UK
[140] https://www.gov.uk/limited-company-formation/register-your-company — Set up a private limited company: Register your company - GOV.UK
[143] https://www.paddle.com/help/start/intro-to-paddle/how-paddle-is-able-to-take-on-your-vat-and-tax-responsibilities — How Paddle takes on VAT and tax responsibilities - Paddle
[144] https://www.paddle.com/help/start/intro-to-paddle/which-countries-are-supported-by-paddle — Which countries are supported by Paddle?
[145] https://www.business.gov.uk/support/accounting-tax-cashflow/getting-a-business-bank-account — Getting a business bank account - Business.gov.uk
[146] https://stripe.com/gb/managed-payments — Stripe Managed Payments (UK)
[152] https://www.apache.org/licenses/contributor-agreements.html — Apache Software Foundation contributor agreements
[153] https://assets.publishing.service.gov.uk/media/6b198c6032c9f5eec411ecb6/subscription-contracts-rules-guidance.pdf — Guidance on the subscription contracts rules (DMCCA and SCRs)
[154] https://www.legislation.gov.uk/ukpga/2023/50/part/2 — Online Safety Act 2023 Part 2
[158] https://www.premier-insurance.co.uk/guides/cyber/how-much-does-cyber-insurance-cost-uk — How much does cyber insurance cost in the UK? - Premier Insurance
[159] https://cresswellinsure.com/professional-indemnity-insurance/cost — Professional Indemnity Insurance Cost UK: Average Prices (2026) - Cresswell
[160] https://www.business.gov.uk/support/regulations-and-licensing/insuring-your-business — Insuring your business - Business.gov.uk
[162] https://www.tax.virginia.gov/remote-sellers-marketplace-facilitators-economic-nexus — Remote Sellers, Marketplace Facilitators, Economic Nexus - Virginia Tax
[166] https://www.gov.uk/invoicing-and-taking-payment-from-customers/invoices-what-they-must-include — Invoicing and taking payment from customers: invoices - what they must include - GOV.UK
[167] https://companieshouse.blog.gov.uk/2019/02/12/choosing-a-company-name-trading-name-or-trade-mark — Choosing a company name, trading name or trade mark - Companies House blog
[168] https://developercertificate.org — Developer Certificate of Origin 1.1
[170] https://eur-lex.europa.eu/eli/dir/2011/83/art_16/oj/eng — EU Consumer Rights Directive Art 9 and 16 (withdrawal)
[171] https://www.legislation.gov.uk/eur/2016/679/contents — UK GDPR (Regulation (EU) 2016/679 as retained in UK law) - Arts 4, 13, 28, 33
[172] https://www.legislation.gov.uk/ukpga/2015/15/contents — Consumer Rights Act 2015 - ss 62 and 65
