# Testing

The model is only worth having if its numbers can be trusted, so it is
checked in five independent ways.

## 1. Unit tests

Each source file ends in a `tests` module that covers the functions in that
file with hand-computed cases. The expected values are written out in the
test, usually with the arithmetic in a comment, so that a reader can check
them without running anything.

```sh
cargo test --workspace --lib
```

## 2. Pinned reference figures

`crates/orb-sim/tests/reference_figures.rs` holds the rows of the worked
example as literals and compares them with the closed-form model, with the
end-to-end scenario, and with `data/reference-cluster.csv`. Any change that
moves a published figure fails here.

## 3. Property tests on generated inputs

`tests/properties.rs` and `tests/settlement_walk.rs` generate inputs from a
seeded generator (`tests/support/lib.rs`, SplitMix64, no dependency) and
assert invariants rather than values:

| Test | Invariant |
| --- | --- |
| `ratio_arithmetic_obeys_the_field_laws` | commutativity, associativity, distributivity, inverses |
| `rounding_modes_bracket_the_exact_value` | floor <= half-even <= ceil, at most one micro-unit apart |
| `split_conserves_and_is_fair_to_a_micro_unit` | parts sum to the whole; each part is within one micro-unit of its exact share |
| `the_ledger_conserves_value_under_random_traffic` | balances sum to zero; supply changes only by mint and burn; a refusal changes nothing |
| `any_single_altered_posting_is_detected` | changing any posting by one micro-unit fails verification |
| `batch_clearing_is_balanced_and_respects_limits` | bought = sold, paid = received, nobody trades through a limit, no trade is left on the table |
| `a_ladder_draw_accounts_for_every_unit` | raised + shortfall = requested; rungs are sold in tier order |
| `a_redemption_window_treats_holders_alike` | paid + fee + deferred = requested; one fill rate for all |
| `the_weighted_median_lies_among_the_majority` | a minority of weight cannot move the median out of the majority's range |
| `the_books_stay_consistent_whatever_the_parties_do` | escrow audit and trial balance hold after every random action |
| `every_undisputed_job_finishes_without_help` | once funded, a job terminates by timeouts alone unless it is in dispute |
| `parties_end_with_what_the_jobs_say` | every balance can be rebuilt from the job records |

A failure prints its seed. Seeds are fixed, so the run is the same every
time; this is deterministic generated testing, not fuzzing.

```sh
cargo test -p orb-integration
```

## 4. Independent re-derivation

`analysis/crosscheck.py` and `analysis/audit_check.py` recompute the figures
with Python's `fractions.Fraction` and `math.comb`, sharing no code with the
Rust workspace, and compare them with the output of the `orb` binary and of
the example programs. Two implementations in two languages agreeing is much
stronger evidence than one implementation agreeing with its own tests.

## 5. Specification

`spec/Escrow.tla` states the escrow state machine and its conservation and
termination properties in TLA+. It has not yet been run through TLC; the
random walks in layer 3 check the same properties on the implementation in
the meantime.

## What is not tested

* Concurrency: the model is single-threaded by design.
* Adversarial inputs at the byte level: there is no parser for untrusted
  binary data. The contract-file parser is covered by unit tests only.
* Performance: `benches/` reports timings for comparison between changes on
  one machine. No performance figure is claimed anywhere.
