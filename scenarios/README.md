# scenarios

Contract files for `orb cluster`, `orb export` and `orb scenario`:

```sh
orb cluster --contract scenarios/hourly-billing.contract
orb scenario --contract scenarios/quarter-hour-billing.contract 5
```

| File | What differs from the reference |
| --- | --- |
| `reference.contract` | nothing; this is the contract built into the binary |
| `quarter-hour-billing.contract` | rent is billed per started 15 minutes |
| `hourly-billing.contract` | rent is billed per started hour |
| `energy-shock.contract` | electricity costs three times as much |

The format is `key = value`, one per line, with `#` comments. Every key is
required and may appear once; an unknown key is an error. `prep_minutes +
shared_minutes` must equal `active_gpu_hours`, so that the work described is
the work paid for. The parser is `crates/orb-sim/src/config.rs`.

