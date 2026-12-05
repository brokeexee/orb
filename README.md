# Orb reference model

Orb (∅) is a proposal for a unit of account tied to three productive
resources: energy, computation and accepted work. This repository is the
**reference model** for that proposal: a Rust workspace that implements the
arithmetic of the design and checks it.

It is a model, not a network. There is no consensus layer, no node, no
wallet and no token here, and nothing in this repository moves real value.
What it does contain is every rule of the design that can be stated as a
calculation, written with exact integer arithmetic and covered by tests.

## What is implemented

| Crate | What it answers |
| --- | --- |
| [`orb-core`](crates/orb-core) | Amounts in micro-units, exact fractions, explicit rounding, model time, typed identifiers, SHA-256 |
| [`orb-basket`](crates/orb-basket) | What does the reference bundle cost, how far has its price moved, and which resource moved it? |
| [`orb-reserve`](crates/orb-reserve) | What is a commitment worth as collateral, how much may be in issue, what does a redemption cost the reserve? |
| [`orb-ledger`](crates/orb-ledger) | Double-entry journal with a hash chain, spending policies for agent accounts, usage-based payment streams |
| [`orb-settlement`](crates/orb-settlement) | Escrow for commissioned work with deadlines, silent acceptance and dispute rulings; uniform-price batch clearing |
| [`orb-meter`](crates/orb-meter) | Meter series and their commitments, billing by started period, agreement between independent checkers |
| [`orb-oracle`](crates/orb-oracle) | One price from many reports: weighted median, staleness, outlier rejection, quorum |
| [`orb-audit`](crates/orb-audit) | How much checking is enough: sampling, replicated review, the deposit that deters under-delivery |
| [`orb-stress`](crates/orb-stress) | Redemption shocks of increasing size and single-provider defaults, run on copies of the reserve |
| [`orb-sim`](crates/orb-sim) | A closed-form scheduling model, contract files, and an end-to-end scenario that must agree with the model to the micro-unit |
| [`orb-cli`](crates/orb-cli) | The `orb` command |

The workspace has no third-party dependencies.

## Build and test

Requires Rust 1.75 or later.

```sh
cargo test --workspace
cargo run -p orb-cli -- help
```

Two Python scripts re-derive the figures independently and compare them with
the Rust output (standard library only):

```sh
python analysis/crosscheck.py     # cluster table, index, kappa, concentration cap
python analysis/audit_check.py    # sampling, review panels, deposits, weighted median
```

`scripts/check.sh` (or `scripts/check.ps1` on Windows) runs everything CI
runs: formatting, clippy with warnings denied, the tests, both cross-checks
and a comparison of `data/` with fresh output.

## The worked example

One research job is used throughout. The customer pays 18.00 ∅. The work
needs six GPU-hours at 1.60 ∅ per hour, 2.7 kWh at 0.20 ∅ and one human
review at 3.00 ∅, so the inputs cost 13.14 ∅ at list prices. Rent is billed
per started half hour for every GPU in the group.

```text
$ orb cluster
price 18.00 ∅, review 3.00 ∅, energy 0.54 ∅, rent limit 14.46 ∅

GPUs     ready  periods  GPU-h billed  GPU-h unused   rent  total    net  latest start  covers  absorbs delay
-------------------------------------------------------------------------------------------------------------
4     10:52:30        4             8             2  12.80  16.34  +1.66      09:07:30     yes             no
5     10:36:00        4            10             4  16.00  19.54  -1.54      09:24:00      no            yes
6     10:25:00        3             9             3  14.40  17.94  +0.06      09:35:00     yes            yes
7     10:17:09        3          10.5           4.5  16.80  20.34  -2.34      09:42:51      no            yes
8     10:11:15        3            12             6  19.20  22.74  -4.74      09:48:45      no            yes

best group that covers its cost and absorbs a 20-minute delay: 6 GPUs (+0.06)
```

`orb scenario 6` plays the same job through the whole model: commitments are
registered and verified, 130 ∅ is issued inside both issuance limits, the
customer funds an escrow, the agent pays the GPU operator through a usage
stream and the energy producer by meter, and the job settles when the review
window passes. The agent's balance changes by exactly +0.06 ∅, the journal
verifies, and all balances sum to zero.

These are figures from a worked example with stated assumptions. They are
not measurements of a running system.

Other commands:

```sh
orb cluster --contract scenarios/hourly-billing.contract   # same job, billed by the hour
orb export                                                 # the table as CSV
orb index 300 100 87     # energy triples, work falls 13%: the index moves 0.125%
orb kappa 20 5 10 15     # Cohen's kappa for a 2x2 table: 2/5
orb hash abc             # SHA-256, as used to chain the journal
```

## Design rules

1. **No floats in balances.** Amounts are `i128` micro-units; fractions are
   reduced `i128/i128`; every division names its rounding rule. The two
   places a float appears (the Fisher index and report formatting) cannot
   feed back into a balance.
2. **Explicit time.** There is no wall clock. Every operation takes the
   current instant as an argument, so every run is reproducible.
3. **Check, then apply.** State-changing operations validate everything
   first and then commit, so a rejected operation changes nothing.
4. **Invariants are executable.** `Ledger::verify`, `Ledger::trial_balance`
   and `Engine::audit` re-derive the state from the record and are called by
   the tests and by the scenario itself.

See [docs/architecture.md](docs/architecture.md) for the structure and the
invariants each crate maintains, and [docs/model.md](docs/model.md) for the
formulas.

## Examples

Four small programs in `examples/` use the library crates directly:

```sh
cargo run -p orb-examples --bin price_shock      # reports -> prices -> index move
cargo run -p orb-examples --bin redemption_run   # redemption shocks and provider defaults
cargo run -p orb-examples --bin batch_auction    # one batch cleared at a single price
cargo run -p orb-examples --bin sampling_plan    # sample sizes, review panels, deposits
```

## Layout

```text
crates/      the library crates and the `orb` command
tests/       workspace-level property tests on generated inputs
examples/    runnable programs that use the libraries
benches/     a timing harness (standard library only)
scenarios/   contract files for `--contract`
data/        tables produced by the model, kept for diffing
analysis/    independent cross-checks in Python
spec/        TLA+ specification of the escrow state machine
scripts/     the full local check, and regeneration of data/
docs/        architecture, formulas, testing
```

The TLA+ module in `spec/` mirrors the settlement engine and states its
safety and liveness properties. It has not yet been run through the TLC
model checker; the note at the top of the file says so.

## Scope and limits

* The model is single-process and in-memory. Distribution, networking,
  signatures and key management are out of scope.
* SHA-256 is implemented here to keep the workspace dependency-free and is
  tested against the standard vectors. It has not been reviewed for
  side-channel resistance and should not be reused for secrets.
* Prices, haircuts, caps and fees are parameters of the examples, chosen to
  make the arithmetic easy to follow. They are not recommendations.

## License

MIT. See [LICENSE](LICENSE).
