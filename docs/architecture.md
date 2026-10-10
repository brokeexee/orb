# Architecture

## Dependency graph

```text
            orb-cli        examples        tests        benches
               |               |             |             |
               +-------+-------+-------------+-------------+
                       |
                    orb-sim
      _________________|______________________________
     |          |            |            |           |
orb-basket  orb-reserve  orb-settlement  orb-meter    |
     |        |    |         |            |           |
     |        | orb-stress orb-ledger     |    orb-oracle  orb-audit
     |________|____|_________|____________|_______|________|
                             |
                         orb-core
```

`orb-core` depends on nothing. Each domain crate depends on `orb-core` only,
with two exceptions: `orb-settlement` moves funds and therefore depends on
`orb-ledger`, and `orb-stress` exercises the reserve and depends on
`orb-reserve`. `orb-oracle` and `orb-audit` are leaves used by the examples
and the workspace tests. Only `orb-sim` sees all of them. The domain crates do not know
about each other: the reserve does not touch the ledger, and the ledger does
not know why an amount was minted. Wiring them together is the scenario's
job, which keeps each rule testable alone.

## Crates

### orb-core

| Module | Contents |
| --- | --- |
| `amount` | `Amount`: signed `i128` micro-units; checked arithmetic; multiplication by a fraction with one rounding at the end; exact proportional `split` |
| `ratio` | `Ratio`: reduced fraction with positive denominator; `Rounding::{Floor, Ceil, HalfEven}`; `div_round` |
| `time` | `Instant` and `Duration` in whole seconds; started and completed periods |
| `id` | `AccountId`, `JobId`, `CommitmentId`, `MeterId`, `StreamId`; `Resource::{Energy, Compute, Work}` |
| `hash` | SHA-256 with an incremental `Hasher` and length-prefixed fields |
| `error` | `OrbError`, one error type for the workspace |

### orb-basket

`Basket` is a list of resource quantities and `Prices` a table of unit
prices. `index` gives Laspeyres, Paasche and Fisher index numbers and a
decomposition of a Laspeyres move by resource. `chain::ChainIndex` carries a
level across reweightings.

Invariants:

* expenditure shares sum to exactly one;
* contributions sum to exactly `index - 1`;
* reweighting leaves the level unchanged.

### orb-reserve

`Commitment` is a provider's promise with a life cycle
(`Pending -> Verified -> Delivered | Defaulted | Expired`). Only verified,
undelivered quantity counts as collateral, less a haircut.

`issuance::Book` holds commitments, liquid reserves and supply, and enforces
two limits: supply may not exceed counted collateral, and liquid reserves
must cover a minimum fraction of supply. A per-provider concentration cap is
applied to collateral as a fixed point (see `docs/model.md`).

`ladder::Ladder` orders reserve assets by tier and reports what a draw costs
in face value. `redemption::Window` settles simultaneous redemptions at a
common fill rate.

Invariants:

* `issue` never takes supply over either limit;
* a draw never raises more than requested and never more than the ladder's
  liquidation value;
* for every redemption, `paid + fee + deferred = requested`.

### orb-ledger

`journal::Ledger` is a double-entry ledger. Every entry balances to zero,
and every entry's digest covers its sequence number, time, memo, postings
and the previous digest.

`policy::SpendPolicy` is checked on debits: a cap per payment, a budget over
a rolling window, an allow-list of payees. `stream::StreamBook` implements
usage payments from a deposit held in a per-stream escrow account.

Invariants:

* all balances sum to zero (`trial_balance`);
* supply equals minus the issuance account's balance;
* only the issuance account may be negative;
* replaying the journal reproduces every balance and every digest
  (`verify`);
* a rejected entry leaves balances, policies and the journal untouched.

### orb-settlement

`engine::Engine` runs jobs through
`Posted -> Funded -> Delivered -> Settled`, with `Disputed` and `Refunded`
as the other paths. Two timeouts are applied by `tick`: a funded job with no
delivery by the deadline is refunded, and a delivered job with no response
by the end of the review window is paid.

`batch::clear` clears a batch of limit orders at one price.

Invariants:

* while a job is funded, delivered or disputed, its escrow holds exactly the
  price; in every other state it holds nothing (`audit`);
* a settled or refunded job has paid out exactly its price;
* in a cleared batch, quantity bought equals quantity sold, value paid
  equals value received, and no order trades through its limit.

The escrow state machine is also written out in `spec/Escrow.tla`.

### orb-meter

`reading::Series` accepts cumulative readings in time order, refuses a
falling counter, interpolates exactly and commits to the whole series with a
digest. `billing` computes energy charges and rent by started period.
`agreement::Confusion` computes Cohen's kappa as an exact fraction.

### orb-oracle

`stats` has the weighted median, trimmed mean and median absolute deviation
on integer amounts. `feed::aggregate` keeps each reporter's latest report,
drops stale ones, drops reports far from the first-pass median, and returns
the weighted median of the rest, subject to a quorum.

Invariant: reporters holding less than half of the weight cannot move the
result outside the range of the other reports.

### orb-audit

`sampling` is the hypergeometric arithmetic of inspecting part of a delivery.
`replication` is the binomial arithmetic of a majority of independent
checkers. `deterrence` turns a detection probability into the deposit that
makes under-delivery unprofitable in expectation.

Results are exact fractions. Where the exact fraction does not fit in
`i128` the functions return `Overflow`; they never return a rounded value
as if it were exact.

### orb-stress

`redemption::sweep` applies redemption shocks of increasing size to copies of
a ladder; `first_shortfall` finds, by binary search, the smallest shock that
is not met in full. `default::provider_defaults` fails each provider in turn
on a copy of the book. Under a concentration cap defaults interact: losing
one provider can lower how much of another's collateral is counted.

### orb-sim

`cluster::Contract` is the closed-form model of the worked example, and
`config` reads one from a `key = value` file (see `scenarios/`).
`scenario::run` executes the same job against the real ledger, reserve book,
stream book and settlement engine, then audits everything. The test
`the_ledger_agrees_with_the_closed_form` requires the two to agree exactly
for every group size.

## Data flow of the scenario

```text
providers ── register ──> reserve book ── verify ──> collateral limit ─┐
liquid reserves ───────────────────────────────────> liquidity limit ──┼─> issue
                                                                       │
                              ledger <── mint ─────────────────────────┘
                                 │
customer ── fund ──> job escrow  │
agent ── deposit ──> stream escrow ── usage ──> GPU operator
agent ── by meter ─────────────────────────────> energy producer
agent ─────────────────────────────────────────> reviewer
job escrow ── review window passes ────────────> agent
```

## Testing

See [testing.md](testing.md) for the layers and what each one is for.

