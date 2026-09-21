#!/usr/bin/env python3
"""Independent check of the verification and price-formation arithmetic.

Recomputes, with `fractions.Fraction` and `math.comb`, the figures asserted
in the Rust tests of `orb-audit`, `orb-oracle` and `orb-stress`, and compares
them with the output of the example programs.

Usage:
    python analysis/audit_check.py            # also runs the Rust examples
    python analysis/audit_check.py --no-cli

Standard library only.
"""

from __future__ import annotations

import math
import subprocess
import sys
from fractions import Fraction as F
from math import comb
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


# --------------------------------------------------------------------------
# Sampling without replacement
# --------------------------------------------------------------------------

def miss(population: int, defects: int, sample: int) -> F:
    return F(comb(population - defects, sample), comb(population, sample))


def min_sample(population: int, defects: int, target: F) -> int:
    for k in range(population + 1):
        if 1 - miss(population, defects, k) >= target:
            return k
    raise AssertionError("unreachable: a full inspection finds every defect")


# --------------------------------------------------------------------------
# Majority voting
# --------------------------------------------------------------------------

def majority(r: int, q: F) -> F:
    return sum(comb(r, j) * q**j * (1 - q) ** (r - j) for j in range(r // 2 + 1, r + 1))


def min_replicas(q: F, target: F, limit: int) -> int | None:
    for r in range(1, limit + 1, 2):
        if majority(r, q) >= target:
            return r
    return None


# --------------------------------------------------------------------------
# Deterrence
# --------------------------------------------------------------------------

def min_penalty_micro(gain_micro: int, detection: F) -> int:
    return math.ceil(gain_micro * (1 - detection) / detection)


# --------------------------------------------------------------------------
# Weighted median
# --------------------------------------------------------------------------

def weighted_median(pairs: list[tuple[F, int]]) -> F:
    pairs = sorted(p for p in pairs if p[1] > 0)
    total = sum(w for _, w in pairs)
    running = 0
    for i, (value, weight) in enumerate(pairs):
        running += weight
        if 2 * running > total:
            return value
        if 2 * running == total:
            return (value + pairs[i + 1][0]) / 2
    raise AssertionError("unreachable")


# --------------------------------------------------------------------------
# Reserve ladder
# --------------------------------------------------------------------------

def liquidation_value(rungs: list[tuple[int, F]]) -> F:
    """Rungs are (face in micro-units, sale discount)."""
    return sum(math.floor(face * (1 - d)) for face, d in rungs)


def fill(requested: int, fee: F, rungs: list[tuple[int, F]]) -> F:
    payout = math.floor(requested * (1 - fee))
    available = liquidation_value(rungs)
    return F(1) if available >= payout else F(available, payout)


# --------------------------------------------------------------------------
# Checks
# --------------------------------------------------------------------------

def check_arithmetic() -> None:
    # orb-audit / sampling
    assert miss(20, 3, 5) == F(91, 228)
    assert min_sample(100, 5, F(95, 100)) == 45
    assert min_sample(100, 5, F(1)) == 96
    total = sum(
        F(comb(7, f) * comb(23, 10 - f), comb(30, 10)) for f in range(0, 8)
    )
    assert total == 1

    # orb-audit / replication
    assert majority(3, F(9, 10)) == F(972, 1000)
    assert majority(9, F(1, 2)) == F(1, 2)
    assert min_replicas(F(8, 10), F(95, 100), 15) == 7
    assert min_replicas(F(8, 10), F(95, 100), 5) is None

    # orb-audit / deterrence
    assert min_penalty_micro(10_000_000, F(20, 100)) == 40_000_000
    assert min_penalty_micro(10_000_000, F(1, 100)) == 990_000_000
    assert min_penalty_micro(4_800_000, 1 - miss(20, 3, 5)) == 3_188_322

    # orb-oracle / stats
    assert weighted_median([(F(150), 3), (F(160), 1), (F(200), 2)]) == 155
    assert weighted_median([(F(150), 1), (F(160), 1), (F(200), 5)]) == 200
    honest = [(F(158), 2), (F(160), 2), (F(163), 2)]
    for attack in (1, 150, 165, 175):
        got = weighted_median(honest + [(F(attack), 3), (F(attack), 2)])
        assert 158 <= got <= 163, (attack, got)

    # orb-stress / redemption
    unit = 1_000_000
    rungs = [(100 * unit, F(0)), (200 * unit, F(2, 100)), (400 * unit, F(10, 100))]
    assert liquidation_value(rungs) == 656 * unit
    assert fill(1000 * unit, F(0), rungs) == F(656, 1000)
    first = next(b for b in range(10_001) if fill(1000 * unit * b // 10_000, F(0), rungs) < 1)
    assert first == 6561


def run_example(name: str) -> str:
    result = subprocess.run(
        ["cargo", "run", "--quiet", "--package", "orb-examples", "--bin", name],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    return result.stdout


def check_examples() -> None:
    out = run_example("sampling_plan")
    population, shorted = 120, 6
    gain_micro = 160 * 10_000 * shorted
    for sample in (5, 10, 20, 30, 40, 60):
        p = 1 - miss(population, shorted, sample)
        row = next(line.split() for line in out.splitlines() if line.split()[:1] == [str(sample)])
        assert row[1] == f"{float(p):.4f}", (sample, row)
        deposit = min_penalty_micro(gain_micro, p)
        assert abs(float(row[2]) - deposit / 1e6) < 5e-7, (sample, row, deposit)
    for percent in (90, 95, 99):
        k = min_sample(population, shorted, F(percent, 100))
        assert f"smallest sample for {percent}% detection: {k} of {population}" in out
    q = F(85, 100)
    for r in (1, 3, 5, 7, 9):
        assert f"{float(majority(r, q)):.5f}" in out, r
    assert f"smallest panel for 99%: {min_replicas(q, F(99, 100), 21)} reviewers" in out

    out = run_example("batch_auction")
    assert "clearing price 1.625" in out and "volume 95 GPU-hours" in out, out


def main() -> int:
    check_arithmetic()
    print("arithmetic: sampling, replication, deterrence, weighted median and ladder agree")
    if "--no-cli" not in sys.argv[1:]:
        check_examples()
        print("examples: sampling_plan and batch_auction match the independent figures")
    return 0


if __name__ == "__main__":
    sys.exit(main())

