//! From reports to a price.

use crate::stats::{relative_distance, weighted_median};
use orb_core::{AccountId, Amount, Duration, Instant, OrbError, Ratio, Resource, Result};
use std::collections::BTreeMap;

/// One reporter's statement of a unit price.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Report {
    pub reporter: AccountId,
    pub resource: Resource,
    pub price: Amount,
    /// The reporter's weight, for example verified volume delivered.
    pub weight: u64,
    pub at: Instant,
}

/// Aggregation rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Config {
    /// Reports older than this are ignored.
    pub max_age: Duration,
    /// Fewest distinct reporters that may set a price.
    pub quorum: usize,
    /// Reports further than this from the first-pass median are ignored.
    pub max_deviation: Ratio,
}

/// The outcome for one resource.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Aggregate {
    pub resource: Resource,
    pub price: Amount,
    /// Reporters whose report was used.
    pub used: Vec<AccountId>,
    pub stale: Vec<AccountId>,
    pub outliers: Vec<AccountId>,
    /// Lowest and highest price among the reports used.
    pub low: Amount,
    pub high: Amount,
}

impl Aggregate {
    /// `(high - low) / price`: how far the used reports disagree.
    pub fn dispersion(&self) -> Result<Ratio> {
        (self.high - self.low).ratio_to(self.price)
    }
}

/// Aggregates the reports for `resource` as of `now`.
///
/// Steps: keep each reporter's latest report; drop stale ones; take the
/// weighted median; drop reports further than `max_deviation` from it; take
/// the weighted median of the rest. Fails if fewer than `quorum` reporters
/// remain at the end.
pub fn aggregate(
    reports: &[Report],
    resource: Resource,
    now: Instant,
    config: &Config,
) -> Result<Aggregate> {
    let mut latest: BTreeMap<AccountId, Report> = BTreeMap::new();
    for r in reports.iter().filter(|r| r.resource == resource) {
        if !r.price.is_positive() {
            return Err(OrbError::Invalid(format!(
                "{} reported a non-positive price",
                r.reporter
            )));
        }
        if r.at > now {
            return Err(OrbError::Invalid(format!(
                "{} reported from the future",
                r.reporter
            )));
        }
        match latest.get(&r.reporter) {
            Some(prev) if prev.at >= r.at => {}
            _ => {
                latest.insert(r.reporter, *r);
            }
        }
    }

    let mut stale = Vec::new();
    let mut fresh = Vec::new();
    for r in latest.values() {
        if now.saturating_since(r.at) > config.max_age {
            stale.push(r.reporter);
        } else if r.weight > 0 {
            fresh.push(*r);
        }
    }
    let quorum_error = |have: usize| {
        OrbError::LimitExceeded(format!(
            "{resource}: {have} usable reporters, quorum is {}",
            config.quorum
        ))
    };
    if fresh.len() < config.quorum.max(1) {
        return Err(quorum_error(fresh.len()));
    }

    let pairs =
        |rs: &[Report]| -> Vec<(Amount, u64)> { rs.iter().map(|r| (r.price, r.weight)).collect() };
    let first = weighted_median(&pairs(&fresh))?;

    let mut outliers = Vec::new();
    let mut kept = Vec::new();
    for r in &fresh {
        if relative_distance(r.price, first)? > config.max_deviation {
            outliers.push(r.reporter);
        } else {
            kept.push(*r);
        }
    }
    if kept.len() < config.quorum.max(1) {
        return Err(quorum_error(kept.len()));
    }

    let price = weighted_median(&pairs(&kept))?;
    let low = kept
        .iter()
        .map(|r| r.price)
        .min()
        .expect("kept is not empty");
    let high = kept
        .iter()
        .map(|r| r.price)
        .max()
        .expect("kept is not empty");
    Ok(Aggregate {
        resource,
        price,
        used: kept.iter().map(|r| r.reporter).collect(),
        stale,
        outliers,
        low,
        high,
    })
}

/// Aggregates every resource. Fails if any one of them has no quorum.
pub fn price_table(reports: &[Report], now: Instant, config: &Config) -> Result<Vec<Aggregate>> {
    Resource::ALL
        .iter()
        .map(|r| aggregate(reports, *r, now, config))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: u64) -> Instant {
        Instant::from_secs(s)
    }

    fn config() -> Config {
        Config {
            max_age: Duration::from_minutes(10),
            quorum: 3,
            max_deviation: Ratio::from_percent(10),
        }
    }

    fn report(who: u64, cents: i64, weight: u64, at: u64) -> Report {
        Report {
            reporter: AccountId(who),
            resource: Resource::Compute,
            price: Amount::from_cents(cents),
            weight,
            at: t(at),
        }
    }

    #[test]
    fn honest_reports_give_their_median() {
        let reports = [
            report(1, 158, 1, 900),
            report(2, 160, 1, 950),
            report(3, 163, 1, 990),
        ];
        let a = aggregate(&reports, Resource::Compute, t(1000), &config()).unwrap();
        assert_eq!(a.price, Amount::from_cents(160));
        assert_eq!(a.used.len(), 3);
        assert_eq!(a.dispersion().unwrap(), Ratio::new(5, 160).unwrap());
    }

    #[test]
    fn stale_and_superseded_reports_are_ignored() {
        let reports = [
            report(1, 300, 1, 100), // superseded below
            report(1, 158, 1, 900),
            report(2, 160, 1, 950),
            report(3, 163, 1, 990),
            report(4, 500, 9, 300), // stale
        ];
        let a = aggregate(&reports, Resource::Compute, t(1000), &config()).unwrap();
        assert_eq!(a.price, Amount::from_cents(160));
        assert_eq!(a.stale, vec![AccountId(4)]);
    }

    #[test]
    fn outliers_are_dropped() {
        let reports = [
            report(1, 158, 1, 990),
            report(2, 160, 1, 990),
            report(3, 163, 1, 990),
            report(4, 320, 1, 990),
        ];
        let a = aggregate(&reports, Resource::Compute, t(1000), &config()).unwrap();
        assert_eq!(a.outliers, vec![AccountId(4)]);
        assert_eq!(a.price, Amount::from_cents(160));
        assert_eq!(a.high, Amount::from_cents(163));
    }

    #[test]
    fn a_minority_cannot_move_the_price() {
        // Honest reporters hold 6 of 11 weight and report 158..163. Whatever
        // the others say, the result stays inside that range.
        let honest = [
            report(1, 158, 2, 990),
            report(2, 160, 2, 990),
            report(3, 163, 2, 990),
        ];
        for attack in [1i64, 100, 150, 165, 175, 400, 100_000] {
            let mut reports = honest.to_vec();
            reports.push(report(8, attack, 3, 990));
            reports.push(report(9, attack, 2, 990));
            let a = aggregate(&reports, Resource::Compute, t(1000), &config()).unwrap();
            assert!(
                a.price >= Amount::from_cents(158) && a.price <= Amount::from_cents(163),
                "attack at {attack} moved the price to {}",
                a.price
            );
        }
    }

    #[test]
    fn quorum_is_required() {
        let reports = [report(1, 158, 1, 990), report(2, 160, 1, 990)];
        assert!(matches!(
            aggregate(&reports, Resource::Compute, t(1000), &config()),
            Err(OrbError::LimitExceeded(_))
        ));
        // No reports at all for another resource.
        assert!(aggregate(&reports, Resource::Energy, t(1000), &config()).is_err());
        assert!(price_table(&reports, t(1000), &config()).is_err());
    }

    #[test]
    fn malformed_reports_are_errors() {
        let future = [report(1, 158, 1, 2000)];
        assert!(aggregate(&future, Resource::Compute, t(1000), &config()).is_err());
        let zero = [report(1, 0, 1, 990)];
        assert!(aggregate(&zero, Resource::Compute, t(1000), &config()).is_err());
    }
}
