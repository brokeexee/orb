<picture>
  <source media="(prefers-color-scheme: dark)" srcset="docs/orb-dark.png" />
  <img src="docs/orb.png" alt="Orb ∅. A monetary system for the intelligence age." width="100%" />
</picture>

# ORB (∅)

**Orb is a proposal for a monetary system in which people, companies and autonomous agents can pay one another in a common unit, ∅.** Its purchasing-power target is the cost of a defined basket of electricity, computation and useful work.

Consider an AI agent that sells research. It rents a machine, pays for electricity and hires a specialist to check its answer. The customer pays for a finished report. Four payments belong to one order, yet each party needs different evidence before agreeing that the work is complete.

Orb asks how a single system could handle those payments, limit what the agent may spend and give the unit a measurable relationship to what suppliers can deliver.

[Resources](#resources) · [One order](#one-order) · [Settlement](#settlement) · [Working capital](#working-capital) · [Purchasing power](#purchasing-power) · [Issuance](#issuance) · [Redemption](#redemption) · [Verification](#verification) · [Comparison](#comparison) · [Open questions](#open-questions)

## Resources

![An 18.00 ∅ report pays 9.60 ∅ for GPU time, 3.00 ∅ for review and 0.54 ∅ for electricity. The agent retains 4.86 ∅.](docs/orb-production.png)

*The width of each band shows its share of the fee. The diagram shows how the money is divided, regardless of when each payment settles.*

A power producer can sell a measured quantity of energy. A data center can reserve a particular machine for a specified period. An agent can use both to produce an answer that another party is willing to buy. The contract at each step defines what the buyer receives.

| Resource | What the buyer orders | What can establish delivery |
| :--- | :--- | :--- |
| Energy | kWh at a named meter during a stated interval | Opening and closing readings, time boundaries and an allocation rule for shared equipment |
| Computation | GPU time on an agreed hardware class | Reservation records, device identifiers, start and stop times, billing interval |
| Intelligence | A result that satisfies an agreed test | A delivered artifact, the applicable acceptance criteria and an independent check where required |

A kilowatt-hour is a physical quantity. A GPU-hour only becomes comparable across suppliers once the parties specify the equipment and service conditions. A unit of useful work needs a much narrower definition still.

Suppose a transport company wants the last feasible connection between two bus routes. One bus arrives at 23:58. The next leaves at 00:04. The timetable allows six minutes, but walking between the stops takes seven. A reviewer who checks the route on foot changes the answer the company buys. A record of processor use cannot establish that fact.

Here, *intelligence* means the service of producing a result someone can evaluate. The reserve proposal deals in enforceable commitments to supply particular services. Each contract places a price on a specific deliverable.

## One order

The transport company offers **18.00 ∅** for a checked report. The agent can choose suppliers, subject to a spending mandate. Start with a contract that charges only for active GPU time and bills electricity separately.

![The client pays the agent 18.00 ∅. The agent pays the energy producer 0.54 ∅, GPU operator 9.60 ∅ and reviewer 3.00 ∅, retaining 4.86 ∅.](docs/orb-order.png)

| Payment | Quantity and rate | Change in the agent's balance |
| :--- | :--- | ---: |
| Agent pays the GPU operator | 6 GPU-hours × 1.60 ∅ | −9.60 ∅ |
| Agent pays the electricity supplier | 2.70 kWh × 0.20 ∅ | −0.54 ∅ |
| Agent pays the reviewer | 1 review × 3.00 ∅ | −3.00 ∅ |
| Client pays the agent | 1 accepted report | +18.00 ∅ |
| **Net change** | **Four transfers** | **+4.86 ∅** |

The energy estimate assumes 0.45 kW per active device. Six active GPU-hours therefore require 2.70 kWh. If a hardware quote already covers electricity, the buyer must remove the separate energy charge before comparing bids.

The other four accounts explain exactly where the agent's earnings come from. The client spends 18.00 ∅, the suppliers receive 13.14 ∅ in total and the agent retains 4.86 ∅. Across all five accounts, the balance changes sum to zero. Completing the job creates no new currency.

### What changes when the operator bills reservations?

Keep the report, electricity and review fee fixed. Change the rental terms. The operator now reserves the entire group at 09:00 and bills each started half-hour on every device. One GPU prepares the input for 30 minutes. The group divides the remaining 330 GPU-minutes evenly.

For a group of *n* devices, elapsed time in minutes is **T(n) = 30 + 330/n**. The invoice covers **n × ⌈T(n)/30⌉** half-hour blocks at 0.80 ∅ each. The operator rounds the elapsed time up before multiplying by the device count.

![Five GPUs finish in 96 minutes and cost 16.00 ∅. Six finish in 85 minutes and cost 14.40 ∅. The unfilled part of each bar is paid but unused.](docs/orb-billing.png)

| GPUs | Draft ready | Billed GPU-hours | Rental | Total cost | Net change |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 4 | 10:52:30 | 8 | 12.80 ∅ | 16.34 ∅ | +1.66 ∅ |
| 5 | 10:36:00 | 10 | 16.00 ∅ | 19.54 ∅ | −1.54 ∅ |
| 6 | 10:25:00 | 9 | 14.40 ∅ | 17.94 ∅ | +0.06 ∅ |
| 7 | 10:17:09 | 10.5 | 16.80 ∅ | 20.34 ∅ | −2.34 ∅ |
| 8 | 10:11:15 | 12 | 19.20 ∅ | 22.74 ∅ | −4.74 ∅ |

Five devices run six minutes into a fourth billing period. Six devices finish inside the third. Adding a device eliminates two billable half-hours across the group.

If the reviewer collects drafts at 11:00, four devices give the largest surplus in this table. Delay the start by 20 minutes and four devices miss the review. Six are then the only listed group that reaches the reviewer on time and covers its costs.

The **4.86 ∅** and **0.06 ∅** results describe different contracts for the same six GPU-hours of active work. A buyer needs the rounding rule as well as the quoted rate.

## Settlement

Orb proposes a distributed ledger on which an account holder could authorize a transfer directly, delegate a limited purchasing mandate or deposit funds for a conditional payment. The intended network would support self-custody, small usage payments and short settlement times with predictable fees. Latency, throughput and fees remain design targets.

### Delegating an account

A business might authorize an agent to spend at most 12.00 ∅ in a rolling period, restrict it to approved suppliers and cap individual payments. The owner retains control of the rest of the account.

For an agent that also tracks open reservations, a useful budget calculation is

**Available for new orders = spending limit − settled purchases − outstanding holds**

| Event | Settled | Held | Available |
| :--- | ---: | ---: | ---: |
| Previous purchases | 7.50 ∅ | 0.00 ∅ | 4.50 ∅ |
| Reserve a review | 7.50 ∅ | 3.00 ∅ | 1.50 ∅ |
| Reviewer invoices 2.40 ∅ and releases the hold | 9.90 ∅ | 0.00 ∅ | 2.10 ∅ |

The last entry replaces the hold with the actual charge. Counting both would understate the remaining budget. Ignoring the hold while it is outstanding would let the agent promise the same money twice.

### Metered services and commissioned work

A compute supplier can earn from a prefunded deposit as billing periods begin. For a stream priced at 0.80 ∅ per started half-hour, an 85-minute reservation earns 2.40 ∅ per device. Closing a stream funded with 4.00 ∅ returns the unused 1.60 ∅. The deposit bounds the customer's exposure.

A research commission needs a different agreement. The parties specify the fee, delivery deadline, acceptance test and review window before the client funds escrow.

![Order states from posting and funding to delivery and settlement, with paths for cancellation, refund and dispute.](docs/orb-escrow.png)

* **Before funding**, the client can cancel the order.
* **After funding**, a missed delivery deadline returns the deposit to the client.
* **After delivery**, the review window opens. Explicit acceptance releases the fee. The example terms also permit release when the window expires without a dispute.
* **During a dispute**, the funds remain held until a ruling allocates them. A ruling that awards the worker 75% of an 18.00 ∅ deposit releases 13.50 ∅ to the worker and returns 4.50 ∅ to the client.

Automatic acceptance is a contractual choice with consequences for buyers who cannot review on time. A production system would need to define admissible evidence, who can rule, and how the parties can challenge an error.

### What the ledger can establish

The accounting model represents one ∅ as 1,000,000 integer micro-units. Each journal entry has balanced postings. An entry commits to the preceding record by hash, so a verifier with a trusted checkpoint can detect a rewritten history. A rejected operation must leave balances unchanged.

A distributed network would also need a way for independent participants to agree on the accepted order of entries. Orb separates this consensus problem from physical production. A meter reading may support a supplier's invoice. It gives the supplier no automatic right to issue currency or decide which transfers are final.

## Working capital

At 10:40 a client accepts the report. At 11:00 the payment becomes spendable. Another order arrives at 10:45 and costs 10.14 ∅ to start. Can the agent take it?

If the agent began with 14.00 ∅ and has already paid 13.14 ∅, its available balance is 0.86 ∅. Payment on acceptance would raise that balance to 18.86 ∅ in time for the second booking. Waiting until 11:00 leaves a **9.28 ∅ funding gap** at 10:45.

That distinction motivates a larger experiment. We replayed 320,000 synthetic orders under different client payment schedules, keeping the start time and cost of each order fixed across schedules. This experiment uses the **active-time contract** from the first example, with 4.86 ∅ earned per order.

![Cumulative net flow on the first simulated day. The largest deficit is 105.54 ∅ with immediate payment and 125.82 ∅ with hourly settlement.](docs/orb-cash-flow.png)

Let **C(t)** be cumulative supplier payments through minute *t* and **R(t)** cumulative spendable receipts. The smallest opening balance that covers every debit is the largest positive gap between them.

**B = max(0, maxₜ [C(t) − R(t)])**

We calculate a separate B for each simulated day. Ranking those balances from smallest to largest gives a simple funding test. The 9,500th value, P95, covers at least 95% of the 10,000 days.

![The balance needed at P95 rises from 129.96 ∅ for immediate settlement to 176.10 ∅ for hourly settlement and 229.80 ∅ for two-hour settlement.](docs/orb-intervals.png)

With **129.96 ∅** available each morning, the agent can fund all 32 orders on **9,504 days** when clients pay on acceptance. The same opening balance covers **5,090 days** when clients pay on the hour. The agent would earn 155.52 ∅ on every fully completed day under either schedule.

### Who finances the work before acceptance?

An advance lets the client carry part of the cost. At a 30% advance, the agent receives 5.40 ∅ when work begins and 12.60 ∅ after acceptance. The buyer now has money at risk before receiving a report. A contract needs an explicit rule for recovering that advance if delivery fails.

![Heatmap of shortfall rates at 100 ∅ across ten payment intervals and nine advance percentages. The highlighted hourly row falls from 93.2% with no advance to 1.5% with a 30% advance.](docs/orb-advances.png)

At hourly settlement, increasing the advance from 25% to 30% brings forward just **0.90 ∅ per order**. With 100 ∅ at the start of the day, the number of shortfall days falls from 788 to 146. Under the 30% arrangement, 90.36 ∅ covers at least 95% of days.

<details>
<summary><strong>Experiment design, sensitivity checks and limits</strong></summary>

- **Arrivals.** Each day contains 32 independent, uniformly distributed start times drawn from the 480 minutes between 09:00 and 16:59. Orders may overlap. The draws use NumPy's PCG64 generator with seed 4137.
- **Costs.** At booking, the agent pays 9.60 ∅ for compute and 0.54 ∅ for electricity. A reviewer receives 3.00 ∅ at minute 90. The client accepts at minute 100.
- **Receipts.** An advance is available at booking. The balance arrives at the first payment cutoff at or after acceptance. The first cutoff is 09:00. Immediate payment means receipt at acceptance.
- **Accounting.** Transactions in the same minute offset one another. The simulation tracks every scheduled order, even after a hypothetical balance runs out. A shortfall measures additional financing needed to complete the schedule.
- **Sensitivity.** Adding 30 minutes to each review raises hourly P95 from 176.10 ∅ to 206.52 ∅. Keeping review time fixed and shifting the hourly cutoff through all 60 possible offsets gives P95 values from 173.52 ∅ to 180.24 ∅.
- **Limits.** All clients pay in full, GPU supply is unconstrained, and reviews can run in parallel. There are no financing costs or network fees. A shared review queue could delay several receipts together.

The daily deficit measure adapts the cumulative net debit approach described by the Basel Committee in [Monitoring tools for intraday liquidity management](https://www.bis.org/publ/bcbs248.htm). The order terms and simulation results belong to the Orb example.

</details>

## Purchasing power

A business that holds ∅ today needs a way to ask what the same budget will buy next month. Orb proposes tracking the cost of a **reference basket**. Each component has a fixed quantity and a delivery specification. The weights and the rules for choosing them remain research questions.

Let qᵢ be a base quantity and pᵢ(t) its price at time t. A fixed-quantity index compares the current cost with the cost on the base date.

**C(t) = Σᵢ qᵢ pᵢ(t)**  
**I(t) = 100 × C(t) / C(0)**

![The basket starts with 2 ∅ of energy, 6 ∅ of computation and 2 ∅ of reviewed work. Later the costs are 3, 5 and 2 ∅. Both total 10 ∅.](docs/orb-basket.png)

A firm buying only electricity faces a 50% cost increase in this example. A firm buying the entire basket sees no change. Publishing each component's contribution matters even when the headline index stays at 100.

### Obtaining a comparable price

A price observation needs a timestamp, a location or delivery region, a quantity and the applicable contract terms. A quote for uninterrupted power at a particular facility cannot be silently replaced with a cheaper interruptible tariff.

One proposed pricing rule discards stale reports, filters unusually distant observations, checks that enough independent reporting weight remains and takes a weighted median. For equal-weight quotes of 1.56, 1.59, 1.60, 1.62 and 2.40 ∅, the unfiltered median is 1.60 ∅. If three reporters depend on one upstream source, the apparent independence of the sample is questionable.

Hardware generations also change. Before replacing a reference device, both generations could run the same workload against the same acceptance test. An overlap period would let readers distinguish a change of equipment from a change of price.

**The index measures purchasing power.** Keeping the basket cost near a target would require a monetary response rule, a decision process and sufficient reserves. Orb has yet to establish how those mechanisms would perform under stress.

## Issuance

Under the proposal, a supplier seeking to support issuance must identify a resource, a delivery window and credible demand. An independent party must be able to check the commitment, its enforceability and any prior claims on the same capacity. Running an idle processor or consuming electricity earns no right to issue ∅.

For a verified commitment, let Q be the promised quantity, D the quantity already delivered, v the assessed unit value and h the valuation discount, often called a haircut.

**Eligible collateral = ⌊(Q − D) × v × (1 − h)⌋**

The model rounds down to the smallest accounting unit. A pending, expired, fully delivered or defaulted commitment contributes zero. If a provider promises 100 GPU-hours valued at 1.60 ∅ each and has delivered 25, a 25% haircut leaves 90.00 ∅ of eligible collateral.

### Limiting exposure to one provider

A reserve can depend heavily on one operator even if it holds many separate contracts. Grouping the contracts by provider makes that dependence visible.

![Three providers contribute 600, 300 and 100 ∅ after haircuts. The 50% concentration cap reduces counted collateral to 800 ∅. Liquid cover limits total supply to 720 ∅.](docs/orb-issuance.png)

Suppose the three providers contribute 600, 300 and 100 ∅ after haircuts. Policy allows any one provider to account for at most half of **counted** collateral. The two smaller providers contribute 400 ∅ together, so at most 400 ∅ from the largest provider can count. The collateral ceiling is 800 ∅.

Independently, if liquid assets must cover at least 25% of outstanding supply, 180 ∅ in liquid reserves supports at most 720 ∅.

| Constraint | Calculation | Result |
| :--- | :--- | ---: |
| Collateral ceiling | 400 + 300 + 100 | 800 ∅ |
| Liquidity ceiling | 180 / 0.25 | 720 ∅ |
| Maximum outstanding supply | Lower of the two ceilings | 720 ∅ |
| Remaining issuance capacity | 720 − 650 already issued | **70 ∅** |

The issuer may leave that 70 ∅ of capacity unused. A provider default, a delivery that consumes collateral or a reserve withdrawal can reduce the ceiling. If outstanding supply later exceeds it, halting new issuance alone will leave a shortfall. Loss allocation and recapitalization rules are unresolved.

## Redemption

An enforceable supply contract due next month may have economic value today. A holder requesting settlement this afternoon needs assets that can actually be delivered or sold this afternoon.

Orb considers grouping redemption requests into windows. The reserve would use its most liquid assets first, account for discounts on any assets sold and allocate a common fill fraction to requests in the same window.

Assume two holders request 75 ∅ and 45 ∅ respectively. The reserve can realize 90 ∅ during the window. With fees set to zero for this example, the fill fraction is 90 / 120, or 75%.

| Holder | Requested | Redeemed now | Still held |
| :--- | ---: | ---: | ---: |
| A | 75.00 ∅ | 56.25 ∅ | 18.75 ∅ |
| B | 45.00 ∅ | 33.75 ∅ | 11.25 ∅ |
| **Total** | **120.00 ∅** | **90.00 ∅** | **30.00 ∅** |

The model retires only the redeemed units. The remaining 30 ∅ stays with the holders for a later window. A real redemption agreement would have to specify eligible assets, delivery locations, fees, priority, waiting periods and remedies for default. The basket alone does not entitle a holder to a particular machine or electricity tariff.

## Verification

A payment record answers who transferred funds. A customer disputing a delivery needs evidence about what happened outside the ledger.

For physical resources, the buyer may compare independent meter readings and check whether two reservations overlap on the same device. For a batch of research outputs, a reviewer can test a sample against a pre-agreed standard.

![Sampling curves for batches of 100 items with one, five or ten defective items. Checking 45 items detects at least one of five defects with probability 95.38%.](docs/orb-audit.png)

Suppose a batch contains 100 answers and exactly five are defective. A reviewer chooses k distinct answers uniformly at random after the supplier commits to the batch. Assuming the reviewer recognizes every defect inspected, the probability of finding at least one is

**P(detection) = 1 − C(95, k) / C(100, k)**

Here C(n, k) counts the possible samples of k items from n. Checking 44 items gives a 94.93% detection probability. Checking 45 raises it to 95.38%. If only one answer is defective, the same 45 checks find it just 45% of the time.

This result depends on the assumed defect count. It gives no guarantee that a batch which passes inspection is correct. Two reviewers using the same incorrect timetable may agree perfectly and still miss the connection.

## Comparison

The comparison separates how a unit enters circulation, what settles a transfer and what a holder may claim. The first column describes typical commercial bank deposits in a fiat currency. Legal and operational details vary by jurisdiction.

| Question | Fiat bank deposits | Bitcoin | Orb proposal |
| :--- | :--- | :--- | :--- |
| What defines the unit? | A sovereign monetary denomination | A native unit of the Bitcoin protocol | ∅, with a productive-resource basket as its proposed reference |
| How can new units enter circulation? | Commercial bank lending creates deposits, subject to monetary and banking constraints | Block subsidies follow protocol rules | Verified collateral and liquid cover jointly constrain issuance |
| How are payments recorded? | Bank ledgers and payment systems | A replicated transaction history secured by proof of work | A proposed distributed ledger with balanced postings |
| How is purchasing power treated? | Monetary objectives vary by currency | Market prices determine what BTC buys | A fixed-specification basket would measure deviations from a target |
| How can an agent spend? | Bank mandates, payment APIs and account controls | Software can authorize transactions under key and script conditions | Delegated budgets, approved suppliers, streams and escrow |
| What can a holder redeem? | A claim on the bank, subject to account terms | No protocol claim on a reserve of goods | Proposed reserve windows, subject to available assets and explicit terms |

For background on the existing systems, see the Bank of England's [Money creation in the modern economy](https://www.bankofengland.co.uk/quarterly-bulletin/2014/q1/money-creation-in-the-modern-economy) and the [Bitcoin FAQ](https://bitcoin.org/en/faq). The Orb column describes design choices under study.

## Open questions

The proposed system would let the reviewer spend part of a 3.00 ∅ fee at a print shop that accepts ∅. The shop could pay a paper supplier using the same unit. If that supplier requires a different currency, someone still has to arrange conversion. The practical reach of ∅ depends on where people choose to accept it.

Several questions remain before a public system could support that chain of purchases.

| Question | A useful test |
| :--- | :--- |
| Does the basket still represent what buyers purchase? | Price a fixed set of accepted workloads on successive hardware generations and publish the effect of replacing each component. |
| Can independent parties verify capacity? | Offer overlapping contracts on the same machines through different intermediaries and measure how often duplicate claims escape review. |
| Can the reserve meet claims during a disruption? | Combine a major supplier default with clustered redemptions. Measure proceeds, deferred claims and losses by holder. |
| Can an agent keep trading through delays? | Replay the same orders with a shared review queue, disputed deliveries and missed payments. Record the first rejected booking and the financing gap. |
| What makes a payment final? | Specify consensus, fault assumptions, recovery and fee rules. Measure the time from authorization to spendable funds under load. |

The longer-term objective is to let people, firms and autonomous systems trade labor, energy, computation and finished work in a common unit. A practical first comparison would give two agents identical orders and budgets. One would pay through separate provider credits, the other through a shared balance in ∅. The measures that matter are cost per accepted report, peak funds committed, time to payment and unresolved claims.

