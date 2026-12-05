//! `orb`: a command-line front end to the reference model.
//!
//! Every command is a pure computation. Nothing is read from the network,
//! nothing is written to disk, and the same arguments always print the same
//! text.

use orb_basket::{contributions, laspeyres, Basket, Prices};
use orb_core::{sha256, Amount, OrbError, Ratio, Resource, Result};
use orb_meter::Confusion;
use orb_sim::cluster::{Contract, REFERENCE_GROUPS};
use orb_sim::report;
use std::process::ExitCode;

const USAGE: &str = "\
orb - reference model for a resource-backed unit of account

USAGE:
    orb <command> [arguments]

COMMANDS:
    cluster [N ...]            Cost and timing of the job for each group size N
                               (default: 4 5 6 7 8)
    export [N ...]             The same table as CSV with exact fields
    scenario [N]               Play the job through issuance, the ledger, a
                               usage stream and escrow (default: 6)
    index E C W                Laspeyres index of the reference basket after
                               multiplying the energy, compute and work prices
                               by E, C and W percent (100 = unchanged)
    kappa A B C D              Cohen's kappa for the 2x2 table [[A B] [C D]]
    hash TEXT                  SHA-256 of TEXT, as used for journal chaining
    help                       This text

OPTIONS:
    --contract FILE            For cluster, export and scenario: read the
                               contract from FILE instead of using the
                               reference one (see scenarios/)
";

fn parse<T: std::str::FromStr>(s: &str, what: &str) -> Result<T> {
    s.parse::<T>()
        .map_err(|_| OrbError::Parse(format!("{what} {s:?}")))
}

/// Splits off `--contract FILE` and loads it; the reference contract otherwise.
fn contract_option(args: &[String]) -> Result<(Contract, Vec<String>)> {
    let mut rest = Vec::new();
    let mut contract = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--contract" {
            let path = it
                .next()
                .ok_or_else(|| OrbError::Invalid("--contract needs a file".into()))?;
            let text = std::fs::read_to_string(path)
                .map_err(|e| OrbError::Invalid(format!("cannot read {path}: {e}")))?;
            contract = Some(
                orb_sim::config::parse(&text)
                    .map_err(|e| OrbError::Invalid(format!("{path}: {e}")))?,
            );
        } else {
            rest.push(a.clone());
        }
    }
    Ok((contract.unwrap_or_else(Contract::reference), rest))
}

fn groups(args: &[String]) -> Result<Vec<u32>> {
    if args.is_empty() {
        return Ok(REFERENCE_GROUPS.to_vec());
    }
    args.iter().map(|a| parse::<u32>(a, "group size")).collect()
}

fn cmd_cluster(args: &[String]) -> Result<String> {
    let (contract, rest) = contract_option(args)?;
    let groups = groups(&rest)?;
    let mut out = report::cluster_table(&contract, &groups)?;
    match contract.best(&groups)? {
        Some(best) => out.push_str(&format!(
            "\nbest group that covers its cost and absorbs a {}-minute delay: {} GPUs ({})\n",
            contract.late_input.secs() / 60,
            best.gpus,
            best.net.to_signed()
        )),
        None => out.push_str("\nno group both covers its cost and absorbs the delay\n"),
    }
    Ok(out)
}

fn cmd_export(args: &[String]) -> Result<String> {
    let (contract, rest) = contract_option(args)?;
    report::cluster_csv(&contract, &groups(&rest)?)
}

fn cmd_scenario(args: &[String]) -> Result<String> {
    let (contract, rest) = contract_option(args)?;
    let gpus = match rest.first() {
        Some(a) => parse::<u32>(a, "group size")?,
        None => 6,
    };
    Ok(report::scenario(&orb_sim::scenario::run_with(
        contract, gpus,
    )?))
}

fn cmd_index(args: &[String]) -> Result<String> {
    if args.len() != 3 {
        return Err(OrbError::Invalid("index needs three percentages".into()));
    }
    let basket = Basket::from_units(2, 6, 2)?;
    let p0 = Prices::new()
        .with(Resource::Energy, Amount::from_cents(20))?
        .with(Resource::Compute, Amount::from_cents(160))?
        .with(Resource::Work, Amount::from_cents(300))?;
    let mut p1 = p0.clone();
    for (resource, arg) in Resource::ALL.iter().zip(args) {
        let percent = parse::<i64>(arg, "percentage")?;
        if percent <= 0 {
            return Err(OrbError::Invalid("percentages must be positive".into()));
        }
        p1 = p1.shocked(*resource, Ratio::from_percent(percent))?;
    }
    let level = laspeyres(&basket, &p0, &p1)?;
    let mut t = report::Table::new(&[
        "resource", "quantity", "before", "after", "relative", "share", "points",
    ]);
    for c in contributions(&basket, &p0, &p1)? {
        t.push(vec![
            c.resource.to_string(),
            format!("{} {}", basket.quantity(c.resource), c.resource.unit()),
            p0.get(c.resource)?.to_plain(),
            p1.get(c.resource)?.to_plain(),
            c.relative.to_decimal(4),
            c.base_share.to_decimal(4),
            c.points.to_decimal(4),
        ]);
    }
    Ok(format!(
        "{}\nbundle cost {} -> {}\nindex {} (exactly {})\n",
        t.render(),
        basket.cost(&p0)?.to_plain(),
        basket.cost(&p1)?.to_plain(),
        level.to_decimal(6),
        level
    ))
}

fn cmd_kappa(args: &[String]) -> Result<String> {
    if args.len() != 4 {
        return Err(OrbError::Invalid("kappa needs four counts".into()));
    }
    let v: Vec<u64> = args
        .iter()
        .map(|a| parse::<u64>(a, "count"))
        .collect::<Result<_>>()?;
    let table = Confusion::from_rows(&[&v[0..2], &v[2..4]])?;
    Ok(format!(
        "items     {}\nobserved  {} = {}\nexpected  {} = {}\nkappa     {} = {}\n",
        table.total(),
        table.observed()?,
        table.observed()?.to_decimal(4),
        table.expected()?,
        table.expected()?.to_decimal(4),
        table.kappa()?,
        table.kappa()?.to_decimal(4),
    ))
}

fn run(args: &[String]) -> Result<String> {
    let (command, rest) = match args.split_first() {
        Some((c, rest)) => (c.as_str(), rest),
        None => return Ok(USAGE.to_string()),
    };
    match command {
        "cluster" => cmd_cluster(rest),
        "scenario" => cmd_scenario(rest),
        "export" => cmd_export(rest),
        "index" => cmd_index(rest),
        "kappa" => cmd_kappa(rest),
        "hash" => Ok(format!("{}\n", sha256(rest.join(" ").as_bytes()))),
        "help" | "-h" | "--help" => Ok(USAGE.to_string()),
        other => Err(OrbError::Invalid(format!(
            "unknown command {other:?}; try `orb help`"
        ))),
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(text) => {
            print!("{text}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("orb: {e}");
            ExitCode::from(2)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(s: &str) -> Vec<String> {
        s.split_whitespace().map(String::from).collect()
    }

    #[test]
    fn no_arguments_prints_usage() {
        assert!(run(&[]).unwrap().contains("USAGE"));
    }

    #[test]
    fn cluster_names_the_best_group() {
        let out = run(&args("cluster")).unwrap();
        assert!(out.contains("6 GPUs (+0.06)"), "{out}");
    }

    #[test]
    fn index_of_unchanged_prices_is_one() {
        let out = run(&args("index 100 100 100")).unwrap();
        assert!(out.contains("index 1.000000 (exactly 1)"), "{out}");
    }

    #[test]
    fn kappa_matches_the_library() {
        let out = run(&args("kappa 20 5 10 15")).unwrap();
        assert!(out.contains("kappa     2/5 = 0.4000"), "{out}");
    }

    #[test]
    fn hash_of_abc() {
        let out = run(&args("hash abc")).unwrap();
        assert!(out.starts_with("ba7816bf8f01cfea"));
    }

    #[test]
    fn bad_input_is_an_error() {
        assert!(run(&args("cluster x")).is_err());
        assert!(run(&args("index 100 100")).is_err());
        assert!(run(&args("nonsense")).is_err());
    }
}
