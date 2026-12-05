#!/usr/bin/env python3
"""Independent re-derivation of the reference figures.

This script shares no code with the Rust workspace. It recomputes the
cluster table, an index decomposition, Cohen's kappa and the concentration
cap with Python's exact `fractions.Fraction`, then runs the `orb` binary and
checks that both implementations print the same numbers.

Usage:
    python analysis/crosscheck.py            # builds and runs `orb` via cargo
    python analysis/crosscheck.py --no-cli   # arithmetic only

Standard library only.
"""

from __future__ import annotations

import math
import subprocess
import sys
from dataclasses import dataclass
from fractions import Fraction as F
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent


# --------------------------------------------------------------------------
# Reference contract (all money in hundredths of a unit)
# --------------------------------------------------------------------------

PRICE = 1800
REVIEW = 300
RATE_PER_GPU_HOUR = 160
ACTIVE_GPU_HOURS = 6
WATTS_PER_GPU = 450
TARIFF_PER_KWH = 20
PREP_S = 1800
SHARED_S = 19800
PERIOD_S = 1800
START_S = 9 * 3600
REVIEW_AFTER_S = 7200
LATE_INPUT_S = 1200
GROUPS = [4, 5, 6, 7, 8]


def clock(seconds: int) -> str:
    return f"{seconds // 3600:02d}:{seconds // 60 % 60:02d}:{seconds % 60:02d}"


def round_half_even(x: F) -> int:
    return round(x)  # Python rounds Fractions half to even


def money(cents: F | int, signed: bool = False) -> str:
    cents = F(cents)
    assert cents.denominator == 1, cents
    value = int(cents)
    sign = "-" if value < 0 else ("+" if signed and value > 0 else "")
    return f"{sign}{abs(value) // 100}.{abs(value) % 100:02d}"


@dataclass
class Row:
    gpus: int
    ready: str
    periods: int
    rent: str
    total: str
    net: str
    latest_start: str
    covers: bool
    absorbs: bool


def cluster_row(n: int) -> Row:
    ready = F(PREP_S) + F(SHARED_S, n)
    periods = math.ceil(ready / PERIOD_S)
    rent = F(RATE_PER_GPU_HOUR * PERIOD_S, 3600) * n * periods
    energy = F(ACTIVE_GPU_HOURS * WATTS_PER_GPU * TARIFF_PER_KWH, 1000)
    total = REVIEW + energy + rent
    net = PRICE - total
    slack = REVIEW_AFTER_S - ready
    return Row(
        gpus=n,
        ready=clock(START_S + round_half_even(ready)),
        periods=periods,
        rent=money(rent),
        total=money(total),
        net=money(net, signed=True),
        latest_start=clock(START_S + max(0, round_half_even(slack))),
        covers=net >= 0,
        absorbs=slack >= LATE_INPUT_S,
    )


# --------------------------------------------------------------------------
# Index numbers
# --------------------------------------------------------------------------

def laspeyres(quantities: list[F], p0: list[F], p1: list[F]) -> F:
    before = sum(q * p for q, p in zip(quantities, p0))
    after = sum(q * p for q, p in zip(quantities, p1))
    return after / before


def contributions(quantities: list[F], p0: list[F], p1: list[F]) -> list[F]:
    before = sum(q * p for q, p in zip(quantities, p0))
    return [(q * a / before) * (b / a - 1) for q, a, b in zip(quantities, p0, p1)]


# --------------------------------------------------------------------------
# Cohen's kappa
# --------------------------------------------------------------------------

def kappa(table: list[list[int]]) -> tuple[F, F, F]:
    n = sum(map(sum, table))
    k = len(table)
    po = F(sum(table[i][i] for i in range(k)), n)
    rows = [sum(table[i]) for i in range(k)]
    cols = [sum(table[i][j] for i in range(k)) for j in range(k)]
    pe = F(sum(r * c for r, c in zip(rows, cols)), n * n)
    return po, pe, (po - pe) / (1 - pe)


# --------------------------------------------------------------------------
# Concentration cap: iterate the clipping until it stops changing anything
# --------------------------------------------------------------------------

def capped_total(values: list[F], cap: F) -> F:
    """Fixed point of `v_i <- min(v_i, cap * sum(v))` reached from above."""
    current = list(values)
    for _ in range(10_000):
        total = sum(current)
        ceiling = cap * total
        clipped = [min(v, ceiling) for v in current]
        if clipped == current:
            return total
        current = clipped
    # The iteration converges geometrically; return the limit it approaches.
    return sum(current)


def capped_total_closed_form(values: list[F], cap: F) -> F:
    ordered = sorted(values, reverse=True)
    for m in range(len(ordered) + 1):
        left = 1 - cap * m
        if left <= 0:
            continue
        total = sum(ordered[m:], F(0)) / left
        ceiling = cap * total
        if all(v >= ceiling for v in ordered[:m]) and all(v <= ceiling for v in ordered[m:]):
            return total
    return F(0)


# --------------------------------------------------------------------------
# Checks
# --------------------------------------------------------------------------

EXPECTED = {
    4: ("10:52:30", 4, "12.80", "+1.66", "09:07:30"),
    5: ("10:36:00", 4, "16.00", "-1.54", "09:24:00"),
    6: ("10:25:00", 3, "14.40", "+0.06", "09:35:00"),
    7: ("10:17:09", 3, "16.80", "-2.34", "09:42:51"),
    8: ("10:11:15", 3, "19.20", "-4.74", "09:48:45"),
}


def check_arithmetic() -> list[Row]:
    rows = [cluster_row(n) for n in GROUPS]
    for row in rows:
        want = EXPECTED[row.gpus]
        got = (row.ready, row.periods, row.rent, row.net, row.latest_start)
        assert got == want, f"{row.gpus} GPUs: {got} != {want}"

    q = [F(2), F(6), F(2)]
    p0 = [F(20), F(160), F(300)]
    p1 = [F(60), F(160), F(261)]
    level = laspeyres(q, p0, p1)
    assert level == F(801, 800), level
    assert sum(contributions(q, p0, p1)) == level - 1

    po, pe, k = kappa([[20, 5], [10, 15]])
    assert (po, pe, k) == (F(7, 10), F(1, 2), F(2, 5))

    cap = F(1, 2)
    values = [F(600), F(300), F(100)]
    assert capped_total_closed_form(values, cap) == 800
    # The naive iteration approaches the same value from above.
    assert abs(capped_total(values, cap) - 800) < F(1, 10**6)
    assert capped_total_closed_form([F(300)] * 3, cap) == 900
    assert capped_total_closed_form([F(600)], cap) == 0
    return rows


def run_cli(*args: str) -> str:
    result = subprocess.run(
        ["cargo", "run", "--quiet", "--package", "orb-cli", "--", *args],
        cwd=ROOT,
        check=True,
        capture_output=True,
        text=True,
        encoding="utf-8",
    )
    return result.stdout


def check_cli(rows: list[Row]) -> None:
    out = run_cli("cluster")
    lines = {line.split()[0]: line.split() for line in out.splitlines() if line[:1].isdigit()}
    for row in rows:
        cells = lines[str(row.gpus)]
        for value in (row.ready, str(row.periods), row.rent, row.total, row.net, row.latest_start):
            assert value in cells, f"{row.gpus} GPUs: {value} missing from {cells}"
        assert cells[-2] == ("yes" if row.covers else "no")
        assert cells[-1] == ("yes" if row.absorbs else "no")

    out = run_cli("index", "300", "100", "87")
    assert "exactly 801/800" in out, out

    out = run_cli("kappa", "20", "5", "10", "15")
    assert "kappa     2/5" in out, out

    for row in rows:
        out = run_cli("scenario", str(row.gpus))
        result = next(line for line in out.splitlines() if line.startswith("agent result"))
        assert result.split()[-1] == row.net, f"{row.gpus} GPUs: {result}"


def main() -> int:
    rows = check_arithmetic()
    print(f"arithmetic: {len(rows)} cluster rows, index, kappa and cap agree with the reference")
    if "--no-cli" not in sys.argv[1:]:
        check_cli(rows)
        print("cli: cluster, index, kappa and scenario output match the independent figures")
    print()
    print(f"{'GPUs':>4}  {'ready':>8}  {'periods':>7}  {'rent':>6}  {'total':>6}  {'net':>6}  latest start")
    for r in rows:
        print(f"{r.gpus:>4}  {r.ready:>8}  {r.periods:>7}  {r.rent:>6}  {r.total:>6}  {r.net:>6}  {r.latest_start}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
