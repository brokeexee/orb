//! Contract files.
//!
//! A contract is a short text file of `key = value` lines. Blank lines and
//! anything after `#` are ignored. Every key is required and may appear only
//! once, so that a typo cannot silently fall back to a default.
//!
//! ```text
//! # an 18.00 job on half-hour billing
//! price              = 18.00
//! review_fee         = 3.00
//! rate_per_gpu_hour  = 1.60
//! active_gpu_hours   = 6
//! watts_per_gpu      = 450
//! tariff_per_kwh     = 0.20
//! prep_minutes       = 30
//! shared_minutes     = 330
//! period_minutes     = 30
//! start              = 09:00
//! review_after_minutes = 120
//! late_input_minutes = 20
//! ```

use crate::cluster::Contract;
use orb_core::{Amount, Duration, Instant, OrbError, Result};
use std::collections::BTreeMap;

const KEYS: [&str; 12] = [
    "price",
    "review_fee",
    "rate_per_gpu_hour",
    "active_gpu_hours",
    "watts_per_gpu",
    "tariff_per_kwh",
    "prep_minutes",
    "shared_minutes",
    "period_minutes",
    "start",
    "review_after_minutes",
    "late_input_minutes",
];

fn at_line(line: usize, message: String) -> OrbError {
    OrbError::Parse(format!("line {line}: {message}"))
}

fn parse_clock(text: &str) -> Option<Instant> {
    let (h, m) = text.split_once(':')?;
    let (h, m): (u64, u64) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60).then(|| Instant::hms(h, m, 0))
}

/// Reads a contract from text.
pub fn parse(text: &str) -> Result<Contract> {
    let mut seen: BTreeMap<&str, (usize, &str)> = BTreeMap::new();
    for (i, raw) in text.lines().enumerate() {
        let line_no = i + 1;
        let line = raw.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let (key, value) = line
            .split_once('=')
            .ok_or_else(|| at_line(line_no, format!("expected `key = value`, found {line:?}")))?;
        let (key, value) = (key.trim(), value.trim());
        let known = KEYS
            .iter()
            .find(|k| **k == key)
            .ok_or_else(|| at_line(line_no, format!("unknown key {key:?}")))?;
        if value.is_empty() {
            return Err(at_line(line_no, format!("{key} has no value")));
        }
        if let Some((first, _)) = seen.insert(known, (line_no, value)) {
            return Err(at_line(
                line_no,
                format!("{key} was already set on line {first}"),
            ));
        }
    }
    if let Some(missing) = KEYS.iter().find(|k| !seen.contains_key(**k)) {
        return Err(OrbError::Parse(format!("missing key {missing:?}")));
    }

    let amount = |key: &str| -> Result<Amount> {
        let (line, value) = seen[key];
        let a: Amount = value
            .parse()
            .map_err(|_| at_line(line, format!("{key}: {value:?} is not an amount")))?;
        if a.is_positive() {
            Ok(a)
        } else {
            Err(at_line(line, format!("{key} must be positive")))
        }
    };
    let whole = |key: &str| -> Result<u64> {
        let (line, value) = seen[key];
        let n: u64 = value
            .parse()
            .map_err(|_| at_line(line, format!("{key}: {value:?} is not a whole number")))?;
        if n > 0 {
            Ok(n)
        } else {
            Err(at_line(line, format!("{key} must be positive")))
        }
    };
    let small = |key: &str| -> Result<u32> {
        u32::try_from(whole(key)?).map_err(|_| OrbError::Parse(format!("{key} is too large")))
    };
    let minutes = |key: &str| -> Result<Duration> { Ok(Duration::from_minutes(whole(key)?)) };

    let (start_line, start_text) = seen["start"];
    let start = parse_clock(start_text)
        .ok_or_else(|| at_line(start_line, format!("start: {start_text:?} is not HH:MM")))?;
    if start.secs() < 3600 {
        return Err(at_line(
            start_line,
            "start must be 01:00 or later, to leave room for setup".into(),
        ));
    }

    let contract = Contract {
        price: amount("price")?,
        review_fee: amount("review_fee")?,
        rate_per_gpu_hour: amount("rate_per_gpu_hour")?,
        active_gpu_hours: small("active_gpu_hours")?,
        watts_per_gpu: small("watts_per_gpu")?,
        tariff_per_kwh: amount("tariff_per_kwh")?,
        prep: minutes("prep_minutes")?,
        shared: minutes("shared_minutes")?,
        period: minutes("period_minutes")?,
        start,
        review_after: minutes("review_after_minutes")?,
        late_input: minutes("late_input_minutes")?,
    };
    // The work described must add up to the GPU-hours being paid for.
    let described = contract.prep.secs() + contract.shared.secs();
    let active = contract.active_gpu_hours as u64 * 3600;
    if described != active {
        return Err(OrbError::Invalid(format!(
            "prep + shared is {} min but active_gpu_hours is {} min",
            described / 60,
            active / 60
        )));
    }
    Ok(contract)
}

/// Writes a contract in the format [`parse`] reads.
pub fn render(c: &Contract) -> String {
    let clock = c.start.to_string();
    format!(
        "price                = {}\n\
         review_fee           = {}\n\
         rate_per_gpu_hour    = {}\n\
         active_gpu_hours     = {}\n\
         watts_per_gpu        = {}\n\
         tariff_per_kwh       = {}\n\
         prep_minutes         = {}\n\
         shared_minutes       = {}\n\
         period_minutes       = {}\n\
         start                = {}\n\
         review_after_minutes = {}\n\
         late_input_minutes   = {}\n",
        c.price.to_plain(),
        c.review_fee.to_plain(),
        c.rate_per_gpu_hour.to_plain(),
        c.active_gpu_hours,
        c.watts_per_gpu,
        c.tariff_per_kwh.to_plain(),
        c.prep.secs() / 60,
        c.shared.secs() / 60,
        c.period.secs() / 60,
        &clock[..5],
        c.review_after.secs() / 60,
        c.late_input.secs() / 60,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reference_contract_round_trips() {
        let reference = Contract::reference();
        let text = render(&reference);
        assert_eq!(parse(&text).unwrap(), reference);
    }

    #[test]
    fn comments_and_spacing_are_ignored() {
        let text = render(&Contract::reference())
            .replace("price ", "# the customer pays this\n\n   price ")
            .replace("= 450", "=450   # per GPU");
        assert_eq!(parse(&text).unwrap(), Contract::reference());
    }

    #[test]
    fn errors_name_the_line() {
        let good = render(&Contract::reference());
        let typo = good.replace("review_fee", "reveiw_fee");
        assert!(parse(&typo).unwrap_err().to_string().contains("line 2"));
        let twice = format!("{good}price = 20.00\n");
        let err = parse(&twice).unwrap_err().to_string();
        assert!(err.contains("line 13") && err.contains("line 1"), "{err}");
        let bad_value = good.replace("= 450", "= lots");
        assert!(parse(&bad_value)
            .unwrap_err()
            .to_string()
            .contains("line 5"));
        let no_equals = good.replace("start                = 09:00", "start 09:00");
        assert!(parse(&no_equals)
            .unwrap_err()
            .to_string()
            .contains("line 10"));
    }

    #[test]
    fn missing_and_inconsistent_values() {
        let good = render(&Contract::reference());
        let missing: String = good
            .lines()
            .filter(|l| !l.starts_with("tariff"))
            .map(|l| format!("{l}\n"))
            .collect();
        assert!(parse(&missing)
            .unwrap_err()
            .to_string()
            .contains("tariff_per_kwh"));
        let inconsistent = good.replace("= 330", "= 300");
        assert!(matches!(parse(&inconsistent), Err(OrbError::Invalid(_))));
        let midnight = good.replace("09:00", "00:30");
        assert!(parse(&midnight).is_err());
        let zero = good.replace("= 18.00", "= 0");
        assert!(parse(&zero).is_err());
    }
}
