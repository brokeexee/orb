//! The published reference figures, pinned.
//!
//! These rows are the worked example used in the Orb documentation. If a
//! change to the model moves any of them, this test fails and the change has
//! to be explained.

use orb_core::Amount;
use orb_sim::cluster::{Contract, REFERENCE_GROUPS};

struct Expected {
    gpus: u32,
    ready: &'static str,
    periods: u64,
    billed_gpu_hours_x2: u64,
    unused_gpu_hours_x2: u64,
    rent: &'static str,
    net: &'static str,
    latest_start: &'static str,
}

const ROWS: [Expected; 5] = [
    Expected {
        gpus: 4,
        ready: "10:52:30",
        periods: 4,
        billed_gpu_hours_x2: 16,
        unused_gpu_hours_x2: 4,
        rent: "12.80",
        net: "+1.66",
        latest_start: "09:07:30",
    },
    Expected {
        gpus: 5,
        ready: "10:36:00",
        periods: 4,
        billed_gpu_hours_x2: 20,
        unused_gpu_hours_x2: 8,
        rent: "16.00",
        net: "-1.54",
        latest_start: "09:24:00",
    },
    Expected {
        gpus: 6,
        ready: "10:25:00",
        periods: 3,
        billed_gpu_hours_x2: 18,
        unused_gpu_hours_x2: 6,
        rent: "14.40",
        net: "+0.06",
        latest_start: "09:35:00",
    },
    Expected {
        gpus: 7,
        ready: "10:17:09",
        periods: 3,
        billed_gpu_hours_x2: 21,
        unused_gpu_hours_x2: 9,
        rent: "16.80",
        net: "-2.34",
        latest_start: "09:42:51",
    },
    Expected {
        gpus: 8,
        ready: "10:11:15",
        periods: 3,
        billed_gpu_hours_x2: 24,
        unused_gpu_hours_x2: 12,
        rent: "19.20",
        net: "-4.74",
        latest_start: "09:48:45",
    },
];

#[test]
fn closed_form_rows() {
    let contract = Contract::reference();
    let table = contract.table(&REFERENCE_GROUPS).unwrap();
    assert_eq!(table.len(), ROWS.len());
    for (row, want) in table.iter().zip(ROWS.iter()) {
        let n = want.gpus;
        assert_eq!(row.gpus, n);
        assert_eq!(row.ready_at.to_string(), want.ready, "ready, {n} GPUs");
        assert_eq!(row.periods, want.periods, "periods, {n} GPUs");
        assert_eq!(
            row.gpu_periods, want.billed_gpu_hours_x2,
            "billed, {n} GPUs"
        );
        assert_eq!(
            row.unused_gpu_time.secs(),
            want.unused_gpu_hours_x2 * 1800,
            "unused, {n} GPUs"
        );
        assert_eq!(row.rent.to_plain(), want.rent, "rent, {n} GPUs");
        assert_eq!(row.net.to_signed(), want.net, "net, {n} GPUs");
        assert_eq!(
            row.latest_start.to_string(),
            want.latest_start,
            "latest start, {n} GPUs"
        );
        assert_eq!(
            row.covers_cost,
            want.net.starts_with('+'),
            "covers, {n} GPUs"
        );
    }
}

#[test]
fn every_row_survives_the_full_machinery() {
    for want in ROWS.iter() {
        let out = orb_sim::run(want.gpus).unwrap();
        assert_eq!(out.agent_net.to_signed(), want.net, "{} GPUs", want.gpus);
        // The provider received exactly the rent, the reviewer exactly the fee.
        let by_label = |label: &str| {
            out.positions
                .iter()
                .find(|p| p.label == label)
                .unwrap()
                .change()
        };
        assert_eq!(by_label("GPU operator").to_plain(), want.rent);
        assert_eq!(by_label("human reviewer"), Amount::from_cents(300));
        assert_eq!(by_label("energy producer"), Amount::from_cents(54));
        assert_eq!(by_label("research customer"), -Amount::from_cents(1800));
    }
}

#[test]
fn overhead_is_the_unused_time_at_list_price() {
    // What started-period billing costs is exactly the unused GPU time
    // multiplied by the hourly rate.
    let contract = Contract::reference();
    for row in contract.table(&REFERENCE_GROUPS).unwrap() {
        let ideal = contract.price - contract.input_cost().unwrap();
        let overhead = ideal - row.net;
        let unused_half_hours = (row.unused_gpu_time.secs() / 1800) as i128;
        let expected = contract
            .rate_per_period()
            .unwrap()
            .times(unused_half_hours)
            .unwrap();
        assert_eq!(overhead, expected, "{} GPUs", row.gpus);
    }
}

#[test]
fn exported_table_matches_the_file_in_data() {
    // `data/reference-cluster.csv` is produced by `orb export`. If the model
    // changes, regenerate the file and review the difference.
    let on_disk = include_str!("../../../data/reference-cluster.csv").replace("\r\n", "\n");
    let fresh = orb_sim::report::cluster_csv(&Contract::reference(), &REFERENCE_GROUPS).unwrap();
    assert_eq!(fresh, on_disk);
}

#[test]
fn contract_files_parse_and_differ_only_where_they_say() {
    let reference = Contract::reference();
    let load = |text: &str| orb_sim::config::parse(text).unwrap();
    assert_eq!(
        load(include_str!("../../../scenarios/reference.contract")),
        reference
    );
    let hourly = load(include_str!("../../../scenarios/hourly-billing.contract"));
    assert_eq!(hourly.period.secs(), 3600);
    assert_eq!(
        Contract {
            period: reference.period,
            ..hourly
        },
        reference
    );
    let quarter = load(include_str!(
        "../../../scenarios/quarter-hour-billing.contract"
    ));
    assert_eq!(quarter.period.secs(), 900);
    let shock = load(include_str!("../../../scenarios/energy-shock.contract"));
    assert_eq!(shock.tariff_per_kwh, Amount::from_cents(60));
    // Finer billing never costs more than coarser billing for the same group.
    for n in 1..=12 {
        let (q, r, h) = (
            quarter.row(n).unwrap(),
            reference.row(n).unwrap(),
            hourly.row(n).unwrap(),
        );
        assert!(q.rent <= r.rent && r.rent <= h.rent, "{n} GPUs");
    }
}
