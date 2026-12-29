use serde_json::Value;
use std::{path::Path, process::Command};

fn run(args: &[&str], code: i32) -> Value {
    let result = Command::new(env!("CARGO_BIN_EXE_gk"))
        .args(args)
        .arg("--json")
        .output()
        .unwrap();
    assert_eq!(
        result.status.code(),
        Some(code),
        "{}",
        String::from_utf8_lossy(&result.stderr)
    );
    assert!(result.stderr.is_empty());
    serde_json::from_slice(&result.stdout).unwrap()
}

fn case(file: &str, code: i32) -> Vec<Value> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/part2")
        .join(format!("{file}.json"));
    let report = run(&["--case", path.to_str().unwrap()], code);
    report["checks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| {
            let r = &c["report"];
            assert!(!r["steps"].as_array().unwrap().is_empty());
            assert_eq!(r["rules"]["version"], env!("CARGO_PKG_VERSION"));
            r["outcome"]["data"].clone()
        })
        .collect()
}

#[test]
fn catalog_works_for_both_parts_and_escrow() {
    let catalog = run(&["--catalog"], 0);
    let all = catalog.as_array().unwrap();
    assert_eq!(all.len(), 1298);
    assert_eq!(all.iter().filter(|x| x["active"] == true).count(), 1263);
    assert_eq!(all.last().unwrap()["number"], "1109");
    let chapter = run(&["--catalog", "47.1"], 0);
    assert_eq!(chapter[0]["number"], "926.1");
    assert!(
        chapter[0]["rules"]["title"]
            .as_str()
            .unwrap()
            .contains("вторая")
    );
    for id in ["553", "815", "816"] {
        let r = run(&["--article", id], 0);
        assert_eq!(r["active"], false);
        assert!(r["branches"].as_array().unwrap().is_empty());
    }
    let r = run(&["--template", "1081:3.1:1"], 0);
    assert_eq!(r["checks"][0]["input"]["id"], "1081:3.1:1");
}

#[test]
fn sales_and_supply_examples() {
    let s = case("sale", 0);
    assert_eq!(s[0]["status"], "applies");
    assert_eq!(s[1]["buyer_pays_kopecks"], 25000);
    assert_eq!(s[1]["last_day"], "2025-03-03");
    let supply = case("supply", 0);
    assert_eq!(supply[1]["total_kopecks"], 13500);
}

#[test]
fn proof_and_limitation_are_checked_separately() {
    let d = case("defect", 0);
    assert_eq!(d[0]["discovery_limit"], "2024-05-12");
    assert_eq!(d[0]["limitation"]["last_day"], "2027-05-06");
    let p = case("proof", 2);
    assert_eq!(p[0]["code"], "discovery_proof");
    assert_eq!(p[1]["status"], "applies");
}

#[test]
fn loan_deposit_and_mixed_reports() {
    let l = case("loan", 0);
    assert_eq!(l[0]["status"], "applies");
    assert_eq!(l[1]["due_on"], "2024-03-04");
    assert_eq!(l[1]["total_kopecks"], 10123497);
    assert_eq!(l[2]["starts_on"], "2024-03-05");
    let d = case("deposit", 0);
    assert_eq!(d[0]["interest_kopecks"], 606885);
    assert_eq!(d[1]["last_day"], "2025-11-10");
}

#[test]
fn compensation_and_unjust_enrichment() {
    let h = case("harm", 0);
    assert_eq!(h[0]["total_kopecks"], 1755000);
    assert_eq!(h[1]["payment_kopecks"], 1732500);
    let e = case("enrichment", 0);
    assert_eq!(e[0]["total_kopecks"], 366320);
    assert_eq!(e[1]["subpoint"], 3);
}
