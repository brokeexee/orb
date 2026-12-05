# Formulas

Every formula below is implemented in the named function and covered by a
test in the same file.

## Rounding

All amounts are integers `a` of micro-units (10⁻⁶ ∅). A product with a
fraction `p/q` is computed as `a·p` first and divided once:

```text
floor      ⌊a·p / q⌋
ceil       ⌈a·p / q⌉
half-even  nearest integer, ties to the even one
```

`orb_core::ratio::div_round`. Where one side could gain from the rounding,
the rule is chosen against it: collateral rounds down, face value sold to
meet a claim rounds up, a dispute share rounds down with the remainder
returned. Prices and charges with no such asymmetry round half-even.

## Basket and index

With quantities `qᵢ` and prices `pᵢ`:

```text
cost            C(p) = Σ qᵢ pᵢ
share           sᵢ   = qᵢ pᵢ⁰ / C(p⁰)
Laspeyres       L    = C(p¹) / C(p⁰)                  (base quantities)
Paasche         P    = C'(p¹) / C'(p⁰)                (current quantities)
Fisher          F    = √(L · P)
contribution    cᵢ   = sᵢ · (pᵢ¹ / pᵢ⁰ − 1),   Σ cᵢ = L − 1
```

`orb_basket::index`. The decomposition matters because `L = 1` does not mean
nothing happened: in the test `a_flat_index_can_hide_a_shock` energy triples
and the index is unchanged.

A chained index multiplies step factors and carries the level across a
change of quantities:

```text
observe prices   level ← level · C(p_new) / C(p_old)
reweight         level ← level          (quantities replaced)
```

`orb_basket::chain::ChainIndex`.

## Collateral

For a verified commitment of `Q` units with `D` delivered, unit value `v`
and haircut `h`:

```text
collateral = ⌊(Q − D) · v · (1 − h)⌋
```

`orb_reserve::commitment::Commitment::collateral_value`. Pending, delivered,
defaulted and expired commitments count as zero.

## Concentration cap

Let `Vᵢ` be collateral per provider and `c` the cap. Counted collateral is
the largest `T` satisfying

```text
T = Σ min(Vᵢ, c·T)
```

If the `m` largest providers are clipped and the rest sum to `U`, then
`T = U + m·c·T`, so

```text
T = U / (1 − m·c)
```

The implementation tries `m = 0, 1, 2, …` and accepts the first `m` for
which the clipped providers are all at least `c·T` and the others at most
`c·T`. Example with `c = 1/2`: providers of 600, 300 and 100 give `m = 1`,
`U = 400`, `T = 800`. A single provider under a 50% cap gives `T = 0`: it
cannot be half of a total it makes up alone.

`orb_reserve::issuance::Book::collateral_limit`.

## Issuance limits

With liquid reserves `R` and minimum cover `k`:

```text
collateral limit   S ≤ T
liquidity limit    S ≤ ⌊R / k⌋
headroom           min(T, ⌊R / k⌋) − S
```

`orb_reserve::issuance::Book::headroom`.

## Reserve ladder

Rungs are sold in tier order. A rung with face `F` and sale discount `d`
fetches `⌊F·(1 − d)⌋`. To raise a remaining need `n` from a rung that can
cover it:

```text
face sold = ⌈n / (1 − d)⌉        proceeds = n
```

The cost of a draw is `face sold − raised`.
`orb_reserve::ladder::Ladder::plan`.

## Redemption window

With requests `rⱼ`, fee `f` and liquidation value `A`:

```text
full payout   W = ⌊(Σ rⱼ)(1 − f)⌋
fill          φ = 1            if A ≥ W
              φ = A / W        otherwise
redeemed      ⌊rⱼ · φ⌋
paid          ⌊redeemed · (1 − f)⌋
deferred      rⱼ − redeemed
```

Every holder in a window gets the same `φ`.
`orb_reserve::redemption::Window::close`.

## Usage stream

With rate `ρ` per period of length `τ`, opened at `t₀`, deposit `D`:

```text
periods billed at t   ⌈(t − t₀) / τ⌉
accrued               min(ρ · periods, D)
refund on close       D − accrued
```

`orb_ledger::stream::Stream::accrued`.

## Batch clearing

Sort bids by limit descending and offers ascending; match units while the
bid limit is at least the offer limit. With `b*` and `a*` the limits of the
last matched bid and offer:

```text
price = ⌊(b* + a*) / 2⌋ ,   a* ≤ price ≤ b*
```

`orb_settlement::batch::clear`.

## Agreement

For a `k × k` table of counts `nᵢⱼ` with total `N`:

```text
p_o   = Σ nᵢᵢ / N
p_e   = Σ (row sumᵢ · column sumᵢ) / N²
kappa = (p_o − p_e) / (1 − p_e)
```

`orb_meter::agreement::Confusion::kappa`.

## The worked example

A group of `n` GPUs, serial preparation `a` seconds, parallel work `w`
single-GPU seconds, period `τ`, hourly rate `g`:

```text
ready after   T(n) = a + w / n
periods       k(n) = ⌈T(n) / τ⌉
rent          n · k(n) · g · τ / 3600
energy        active GPU-hours · watts / 1000 · tariff
net           price − review − energy − rent
slack         review slot − T(n)
```

With `a = 1800`, `w = 19800`, `τ = 1800`: `T(n)/τ = (n + 11)/n`, so
`k(n) = ⌈(n + 11)/n⌉`. The rent `n·k(n)` half-hours is not monotone in `n`:
it rises while `k` is constant and drops when a larger group finishes inside
an earlier period.

`orb_sim::cluster::Contract::row`.
