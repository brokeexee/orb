//! Provider defaults, one at a time.

use orb_core::{AccountId, Amount, CommitmentId, Ratio, Result};
use orb_reserve::{Book, Status};
use std::collections::BTreeSet;

/// What the default of one provider does to the book.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DefaultResult {
    pub provider: AccountId,
    /// Commitments of that provider that were verified and are now defaulted.
    pub commitments: Vec<CommitmentId>,
    pub collateral_before: Amount,
    pub collateral_after: Amount,
    /// Supply left above the collateral limit.
    pub shortfall: Amount,
    /// `shortfall / supply`, or zero when nothing is in issue.
    pub uncovered_share: Ratio,
}

/// Defaults every verified commitment of `provider` on a copy of the book.
pub fn provider_default(book: &Book, provider: AccountId) -> Result<DefaultResult> {
    let collateral_before = book.collateral_limit()?;
    let mut copy = book.clone();
    let ids: Vec<CommitmentId> = book
        .commitments()
        .filter(|c| c.provider == provider && c.status == Status::Verified)
        .map(|c| c.id)
        .collect();
    for id in &ids {
        copy.default(*id)?;
    }
    let collateral_after = copy.collateral_limit()?;
    let supply = copy.supply();
    let shortfall = if supply > collateral_after {
        supply - collateral_after
    } else {
        Amount::ZERO
    };
    let uncovered_share = if supply.is_zero() {
        Ratio::ZERO
    } else {
        shortfall.ratio_to(supply)?
    };
    Ok(DefaultResult {
        provider,
        commitments: ids,
        collateral_before,
        collateral_after,
        shortfall,
        uncovered_share,
    })
}

/// The result of each provider defaulting alone, in provider order.
pub fn provider_defaults(book: &Book) -> Result<Vec<DefaultResult>> {
    let providers: BTreeSet<AccountId> = book
        .commitments()
        .filter(|c| c.status == Status::Verified)
        .map(|c| c.provider)
        .collect();
    providers
        .into_iter()
        .map(|p| provider_default(book, p))
        .collect()
}

/// The single default that leaves the largest shortfall, if any provider exists.
pub fn worst_default(book: &Book) -> Result<Option<DefaultResult>> {
    Ok(provider_defaults(book)?.into_iter().max_by(|a, b| {
        a.shortfall
            .cmp(&b.shortfall)
            .then(b.provider.cmp(&a.provider))
    }))
}

/// The largest supply that survives any single provider's default with no
/// shortfall: the smallest post-default collateral limit.
pub fn single_default_safe_supply(book: &Book) -> Result<Amount> {
    let results = provider_defaults(book)?;
    Ok(results
        .iter()
        .map(|r| r.collateral_after)
        .min()
        .unwrap_or(Amount::ZERO))
}

#[cfg(test)]
mod tests {
    use super::*;
    use orb_core::{Instant, Resource};
    use orb_reserve::Policy;

    fn book(cap_percent: i64, units: &[(u64, u64)], supply: i64) -> Book {
        let policy =
            Policy::new(Ratio::from_percent(10), Ratio::from_percent(cap_percent)).unwrap();
        let mut book = Book::new(policy);
        for (provider, quantity) in units {
            let id = book
                .register(
                    AccountId(*provider),
                    Resource::Compute,
                    *quantity,
                    Amount::from_units(1),
                    Ratio::ZERO,
                    Instant::from_secs(1_000_000),
                )
                .unwrap();
            book.verify(id, Instant::from_secs(1)).unwrap();
        }
        book.add_liquid(Amount::from_units(10_000)).unwrap();
        if supply > 0 {
            book.issue(Amount::from_units(supply)).unwrap();
        }
        book
    }

    #[test]
    fn the_largest_provider_is_the_worst_default() {
        let b = book(100, &[(1, 500), (2, 300), (3, 200)], 800);
        let worst = worst_default(&b).unwrap().unwrap();
        assert_eq!(worst.provider, AccountId(1));
        assert_eq!(worst.collateral_before, Amount::from_units(1_000));
        assert_eq!(worst.collateral_after, Amount::from_units(500));
        assert_eq!(worst.shortfall, Amount::from_units(300));
        assert_eq!(worst.uncovered_share, Ratio::new(3, 8).unwrap());
    }

    #[test]
    fn small_defaults_are_absorbed() {
        let b = book(100, &[(1, 500), (2, 300), (3, 200)], 800);
        let results = provider_defaults(&b).unwrap();
        assert_eq!(results.len(), 3);
        assert_eq!(results[2].provider, AccountId(3));
        assert_eq!(results[2].shortfall, Amount::ZERO);
        // The original book is untouched.
        assert_eq!(b.collateral_limit().unwrap(), Amount::from_units(1_000));
    }

    #[test]
    fn safe_supply_under_single_defaults() {
        let b = book(100, &[(1, 500), (2, 300), (3, 200)], 0);
        assert_eq!(
            single_default_safe_supply(&b).unwrap(),
            Amount::from_units(500)
        );
    }

    #[test]
    fn a_cap_makes_defaults_interact() {
        // Under a 50% cap, 600 + 300 + 100 counts as 800. If the 300 fails,
        // the 600 is clipped to the remaining 100, so 200 counts: the loss
        // of a 300 commitment removes 600 of counted collateral.
        let b = book(50, &[(1, 600), (2, 300), (3, 100)], 0);
        let results = provider_defaults(&b).unwrap();
        assert_eq!(results[1].collateral_before, Amount::from_units(800));
        assert_eq!(results[1].collateral_after, Amount::from_units(200));
        // If the 600 fails, 300 is clipped to 100: 200 counts as well.
        assert_eq!(results[0].collateral_after, Amount::from_units(200));
    }

    #[test]
    fn an_empty_book_has_no_worst_case() {
        let b = book(100, &[], 0);
        assert!(worst_default(&b).unwrap().is_none());
        assert_eq!(single_default_safe_supply(&b).unwrap(), Amount::ZERO);
    }
}
