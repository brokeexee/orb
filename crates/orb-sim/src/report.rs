//! Plain-text rendering of tables and runs.

use crate::cluster::{Contract, Row};
use crate::scenario::Outcome;
use orb_core::{Result, UNIT};

/// A minimal column-aligned table. The first column is left-aligned, the
/// rest right-aligned, which suits a label followed by figures.
pub struct Table {
    head: Vec<String>,
    rows: Vec<Vec<String>>,
}

impl Table {
    pub fn new(head: &[&str]) -> Table {
        Table {
            head: head.iter().map(|s| s.to_string()).collect(),
            rows: Vec::new(),
        }
    }

    pub fn push(&mut self, row: Vec<String>) {
        debug_assert_eq!(row.len(), self.head.len());
        self.rows.push(row);
    }

    pub fn render(&self) -> String {
        let cols = self.head.len();
        let mut width = vec![0usize; cols];
        for row in std::iter::once(&self.head).chain(self.rows.iter()) {
            for (i, cell) in row.iter().enumerate() {
                width[i] = width[i].max(cell.chars().count());
            }
        }
        let line = |row: &Vec<String>| -> String {
            let mut out = String::new();
            for (i, cell) in row.iter().enumerate() {
                let pad = width[i] - cell.chars().count();
                if i > 0 {
                    out.push_str("  ");
                }
                if i == 0 {
                    out.push_str(cell);
                    out.push_str(&" ".repeat(pad));
                } else {
                    out.push_str(&" ".repeat(pad));
                    out.push_str(cell);
                }
            }
            out.trim_end().to_string()
        };
        let mut out = line(&self.head);
        out.push('\n');
        out.push_str(&"-".repeat(width.iter().sum::<usize>() + 2 * (cols - 1)));
        out.push('\n');
        for row in &self.rows {
            out.push_str(&line(row));
            out.push('\n');
        }
        out
    }
}

fn yes_no(b: bool) -> String {
    if b { "yes" } else { "no" }.to_string()
}

/// The group-size table for a contract.
pub fn cluster_table(contract: &Contract, groups: &[u32]) -> Result<String> {
    let mut t = Table::new(&[
        "GPUs",
        "ready",
        "periods",
        "GPU-h billed",
        "GPU-h unused",
        "rent",
        "total",
        "net",
        "latest start",
        "covers",
        "absorbs delay",
    ]);
    for row in contract.table(groups)? {
        t.push(cluster_cells(contract, &row));
    }
    let mut out = format!(
        "price {}, review {}, energy {}, rent limit {}\n\n",
        contract.price,
        contract.review_fee,
        contract.energy()?,
        contract.rent_limit()?
    );
    out.push_str(&t.render());
    Ok(out)
}

/// The group-size table as CSV, one row per group, with exact fields.
///
/// `ready_after_s` and `slack_s` are fractions of a second written as
/// `numerator/denominator` when they are not whole.
pub fn cluster_csv(contract: &Contract, groups: &[u32]) -> Result<String> {
    let mut out = String::from(
        "gpus,ready_at,ready_after_s,periods,gpu_periods,unused_gpu_s,rent,energy,total_cost,net,slack_s,latest_start,covers_cost,absorbs_late_input\n",
    );
    for row in contract.table(groups)? {
        out.push_str(&format!(
            "{},{},{},{},{},{},{},{},{},{},{},{},{},{}\n",
            row.gpus,
            row.ready_at,
            row.ready_after,
            row.periods,
            row.gpu_periods,
            row.unused_gpu_time.secs(),
            row.rent.to_plain(),
            row.energy.to_plain(),
            row.total_cost.to_plain(),
            row.net.to_plain(),
            row.slack,
            row.latest_start,
            row.covers_cost,
            row.absorbs_late_input,
        ));
    }
    Ok(out)
}

fn half_hours(secs: u64) -> String {
    // GPU time in hours with one decimal when it is a multiple of 6 minutes.
    let tenths = secs / 360;
    if secs % 360 == 0 {
        if tenths % 10 == 0 {
            format!("{}", tenths / 10)
        } else {
            format!("{}.{}", tenths / 10, tenths % 10)
        }
    } else {
        format!("{:.2}", secs as f64 / 3600.0)
    }
}

fn cluster_cells(contract: &Contract, row: &Row) -> Vec<String> {
    vec![
        row.gpus.to_string(),
        row.ready_at.to_string(),
        row.periods.to_string(),
        half_hours(row.gpu_periods * contract.period.secs()),
        half_hours(row.unused_gpu_time.secs()),
        row.rent.to_plain(),
        row.total_cost.to_plain(),
        row.net.to_signed(),
        row.latest_start.to_string(),
        yes_no(row.covers_cost),
        yes_no(row.absorbs_late_input),
    ]
}

/// A full account of one scenario run.
pub fn scenario(out: &Outcome) -> String {
    let mut s = format!(
        "Research job with {} GPUs (amounts in {UNIT})\n\n",
        out.row.gpus
    );
    for (at, text) in &out.log {
        s.push_str(&format!("{at}  {text}\n"));
    }
    s.push('\n');
    let mut t = Table::new(&["account", "kind", "opening", "closing", "change"]);
    for p in &out.positions {
        t.push(vec![
            p.label.clone(),
            p.kind.name().to_string(),
            p.opening.to_plain(),
            p.closing.to_plain(),
            p.change().to_signed(),
        ]);
    }
    s.push_str(&t.render());
    s.push_str(&format!(
        "\ninputs at list prices  {}\nprice less inputs      {}\nagent result           {}\nbilling overhead       {}\n",
        out.input_cost.to_plain(),
        (out.contract.price - out.input_cost).to_signed(),
        out.agent_net.to_signed(),
        (out.contract.price - out.input_cost - out.agent_net).to_plain(),
    ));
    s.push_str(&format!(
        "\nsupply {}  collateral limit {}  liquidity limit {}\njournal: {} entries, head {}\n",
        out.supply,
        out.headroom.collateral_limit,
        out.headroom.liquidity_limit,
        out.journal_entries,
        out.journal_head
    ));
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cluster::REFERENCE_GROUPS;

    #[test]
    fn table_columns_line_up() {
        let mut t = Table::new(&["name", "value"]);
        t.push(vec!["a".into(), "1.00".into()]);
        t.push(vec!["longer".into(), "12.50".into()]);
        let text = t.render();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines[0], "name    value");
        assert_eq!(lines[2], "a        1.00");
        assert_eq!(lines[3], "longer  12.50");
    }

    #[test]
    fn cluster_table_carries_the_reference_figures() {
        let text = cluster_table(&Contract::reference(), &REFERENCE_GROUPS).unwrap();
        for needle in [
            "10:52:30", "+1.66", "-1.54", "+0.06", "-2.34", "-4.74", "09:48:45", "10.5",
        ] {
            assert!(text.contains(needle), "missing {needle} in\n{text}");
        }
    }

    #[test]
    fn scenario_report_mentions_every_account() {
        let out = crate::scenario::run(6).unwrap();
        let text = scenario(&out);
        for p in &out.positions {
            assert!(text.contains(&p.label));
        }
        assert!(text.contains("accepted by silence"));
    }
}
