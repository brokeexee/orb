# data

Tables produced by the model, kept under version control so that a change in
the figures shows up as a diff.

| File | Produced by |
| --- | --- |
| `reference-cluster.csv` | `orb export` |
| `cluster-<name>.csv` | `orb export --contract scenarios/<name>.contract 1 2 ... 12` |

`scripts/regenerate-data.sh` rewrites all of them. A test in
`crates/orb-sim/tests/reference_figures.rs` fails if `reference-cluster.csv`
no longer matches the model.

Columns: `ready_after_s` and `slack_s` are exact and may be fractions written
as `numerator/denominator`. Money columns are decimal with at least two
places. `gpu_periods` counts billed periods summed over all GPUs.

These are outputs of a worked example, not observations of a running system.

