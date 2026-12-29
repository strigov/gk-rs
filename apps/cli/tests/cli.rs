use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use serde_json::{Value, json};

fn gk() -> Command {
    Command::new(env!("CARGO_BIN_EXE_gk"))
}

fn month() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/month.json")
}

fn recognition() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/limitation/recognition.json")
}

fn from_stdin(args: &[&str], text: &str) -> Output {
    let mut child = gk()
        .args(args)
        .arg("-")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(text.as_bytes())
        .unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn help_is_also_the_default() {
    for args in [vec![], vec!["-h"], vec!["--help"]] {
        let output = gk().args(args).output().unwrap();
        assert!(output.status.success());
        let help = String::from_utf8(output.stdout).unwrap();
        assert!(help.contains("cargo run -- examples/month.json"));
        assert!(help.contains("--limitation --json examples/limitation/recognition.json"));
        assert!(output.stderr.is_empty());
    }
}

#[test]
fn example_prints_explanation() {
    let output = gk().arg(month()).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty());
    let stdin = from_stdin(&[], &fs::read_to_string(month()).unwrap());
    assert!(stdin.status.success(), "{stdin:?}");
    assert_eq!(stdin.stdout, output.stdout);
    let report = String::from_utf8(output.stdout).unwrap();
    for expected in [
        "ст. 190",
        "ст. 191",
        "п. 3 ст. 192",
        "ст. 193",
        "п. 1 ст. 194",
        "Последний день — 2025-02-28",
        "2025-03-01 00:00:00",
        "Действие совершено в срок.",
    ] {
        assert!(
            report.contains(expected),
            "В отчёте нет «{expected}» — {report}"
        );
    }
}

fn json_report(output: &Output) -> Value {
    assert!(output.stderr.is_empty(), "{output:?}");
    let report: Value = serde_json::from_slice(&output.stdout).unwrap();
    for field in ["title", "edition", "version", "source"] {
        assert!(
            report["rules"][field]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty()),
            "{report}"
        );
    }
    let steps = report["steps"].as_array().unwrap();
    assert!(!steps.is_empty(), "{report}");
    for step in steps {
        assert!(step["provision"]["article"].is_u64(), "{step}");
        assert!(
            step["explanation"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty()),
            "{step}"
        );
    }
    report
}

#[test]
fn json_from_stdin_with_bom_matches_file() {
    let text = fs::read_to_string(month()).unwrap();
    let stdin = from_stdin(&["--json"], &format!("\u{feff}{text}"));
    let file = gk().arg("--json").arg(month()).output().unwrap();
    assert!(stdin.status.success(), "{stdin:?}");
    assert!(file.status.success(), "{file:?}");
    assert_eq!(stdin.stdout, file.stdout);
    let report = json_report(&stdin);
    assert_eq!(report["outcome"]["status"], "resolved");
    let result = &report["outcome"]["data"];
    assert_eq!(result["starts_at"], "2025-02-01T00:00:00");
    assert_eq!(result["last_day"], "2025-02-28");
    assert_eq!(result["cutoff_exclusive"], "2025-03-01T00:00:00");
    assert_eq!(result["timing"], "in_time");
}

#[test]
fn limitation_accepts_file_and_stdin_in_either_flag_order() {
    let file = gk()
        .args(["--limitation", "--json"])
        .arg(recognition())
        .output()
        .unwrap();
    let text = fs::read_to_string(recognition()).unwrap();
    let stdin = from_stdin(&["--json", "--limitation"], &text);
    assert!(file.status.success(), "{file:?}");
    assert!(stdin.status.success(), "{stdin:?}");
    assert_eq!(file.stdout, stdin.stdout);
    let report = json_report(&file);
    assert_eq!(report["outcome"]["status"], "resolved");
    let result = &report["outcome"]["data"];
    assert_eq!(result["status"], "running");
    assert_eq!(result["last_day"], "2027-05-17");
}

#[test]
fn wrong_chapter_and_mixed_requests_are_rejected() {
    let deadline = fs::read_to_string(month()).unwrap();
    let limitation = fs::read_to_string(recognition()).unwrap();
    let mut mixed: Value = serde_json::from_str(&limitation).unwrap();
    mixed["term"] = serde_json::from_str::<Value>(&deadline).unwrap()["term"].clone();
    for (output, chapter) in [
        (from_stdin(&[], &limitation), 11),
        (from_stdin(&["--limitation"], &deadline), 12),
        (
            from_stdin(&["--limitation", "--json"], &mixed.to_string()),
            12,
        ),
    ] {
        assert_eq!(output.status.code(), Some(1), "{output:?}");
        assert!(output.stdout.is_empty());
        let error = String::from_utf8(output.stderr).unwrap();
        assert!(
            error.contains(&format!("для главы {chapter} ГК РФ")),
            "{error}"
        );
    }
}

#[test]
fn missing_event_date_returns_an_explained_issue() {
    let request = json!({
        "source": "transaction",
        "term": {
            "type": "event",
            "event": { "name": "Наступление весны" },
            "inevitable": { "known": true }
        }
    });
    let output = from_stdin(&["--json"], &request.to_string());
    assert_eq!(output.status.code(), Some(2), "{output:?}");
    let report = json_report(&output);
    assert_eq!(report["outcome"]["status"], "unresolved");
    let issue = &report["outcome"]["data"];
    assert_eq!(issue["kind"], "missing_facts");
    assert_eq!(issue["provision"]["article"], 190);
    assert!(
        issue["message"]
            .as_str()
            .is_some_and(|s| !s.trim().is_empty())
    );
}

#[test]
fn invalid_requests_are_distinct_from_missing_facts() {
    let original: Value = serde_json::from_str(&fs::read_to_string(month()).unwrap()).unwrap();
    let mut unknown = original.clone();
    unknown["term"]["period"]["counnt"] = json!(2);
    let mut impossible = original.clone();
    impossible["term"]["from"]["date"] = json!("2025-02-29");
    let mut zero = original;
    zero["term"]["period"]["count"] = json!(0);

    for request in [unknown, impossible, zero] {
        let output = from_stdin(&["--json"], &request.to_string());
        assert_eq!(output.status.code(), Some(1), "{request} — {output:?}");
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8(output.stderr).unwrap().contains("JSON"));
    }
}

#[test]
fn invalid_input_goes_to_stderr() {
    for output in [
        gk().arg("--unknown").output().unwrap(),
        gk().arg("--json").output().unwrap(),
        gk().args(["a", "b"]).output().unwrap(),
        gk().arg("missing-dir/нет файла.json").output().unwrap(),
        from_stdin(&["--json"], "{"),
    ] {
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8(output.stderr).unwrap().contains("Ошибка"));
    }
}

#[test]
fn catalog_handles_fractional_numbers_and_repealed_articles() {
    let output = gk().args(["--catalog", "9.1", "--json"]).output().unwrap();
    assert!(output.status.success());
    let list: Vec<Value> = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(list.len(), 5);
    assert!(list.iter().all(|v| v["chapter"] == "9.1"));
    assert_eq!(list[1]["branches"][1]["provision"]["paragraph_id"], "1.1");
    let out = gk().args(["--article", "123.20-4"]).output().unwrap();
    assert!(
        String::from_utf8(out.stdout)
            .unwrap()
            .contains("п. 12 ст. 123.20-4")
    );
    let out = gk().args(["--article", "95", "--json"]).output().unwrap();
    let retired: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(retired["active"], false);
    assert_eq!(retired["branches"], json!([]));
}

#[test]
fn template_can_be_filled_and_run_without_retyping_labels() {
    let output = gk().args(["--template", "421:1:1"]).output().unwrap();
    assert!(output.status.success());
    let mut template: Value = serde_json::from_slice(&output.stdout).unwrap();
    let unknown = from_stdin(&["--case", "--json"], &template.to_string());
    assert_eq!(unknown.status.code(), Some(2));
    for fact in template["checks"][0]["input"]["facts"]
        .as_object_mut()
        .unwrap()
        .values_mut()
    {
        assert_eq!(*fact, "unknown");
        *fact = json!(true);
    }
    let yes = from_stdin(&["--case"], &template.to_string());
    assert!(yes.status.success());
    let text = String::from_utf8(yes.stdout).unwrap();
    assert!(text.contains("п. 1 ст. 421") && text.contains("Понуждать"));
}

#[test]
fn part_one_example_results_and_partial_reports() {
    let case = |name: &str, code: i32| {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/part1")
            .join(format!("{name}.json"));
        let out = gk().args(["--case", "--json"]).arg(path).output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(code),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        let checks = report["checks"].as_array().unwrap();
        assert!(
            checks
                .iter()
                .all(|v| !v["report"]["steps"].as_array().unwrap().is_empty())
        );
        checks
            .iter()
            .map(|v| v["report"]["outcome"]["data"].clone())
            .collect::<Vec<_>>()
    };
    let contract = case("contract", 0);
    assert_eq!(contract[0]["status"], "applies");
    assert_eq!(contract[1]["last_day"], "2026-02-02");
    assert_eq!(contract[2], "concluded");
    let debt = case("debt", 0);
    assert_eq!(debt[0]["limitation"]["starts_on"], "2024-02-27");
    assert_eq!(debt[1]["interest_kopecks"], 17486);
    let property = case("property", 0);
    assert_eq!(property[0]["amounts"][0]["amount_kopecks"], 33334);
    assert_eq!(property[1]["timing"], "in_time");
    let payment = case("payment", 0);
    assert_eq!(payment[0]["to_principal_kopecks"], 60000);
    assert_eq!(payment[1]["passive_remaining_kopecks"], 50000);
    let people = case("participants", 0);
    assert_eq!(people[0]["last_day"], "2025-11-06");
    assert_eq!(people[1]["effect"], "consent_required");
    assert_eq!(people[2]["nominal_last_day"], "2025-02-28");
    assert_eq!(people[3]["passed"], true);
    let partial = case("disputed", 2);
    assert_eq!(partial[0]["kind"], "needs_assessment");
    assert_eq!(partial[1]["passed"], false);
}

#[test]
fn case_accepts_both_legacy_formats() {
    let deadline: Value = serde_json::from_str(&fs::read_to_string(month()).unwrap()).unwrap();
    let limitation: Value =
        serde_json::from_str(&fs::read_to_string(recognition()).unwrap()).unwrap();
    let input = json!({"checks":[{"type":"deadline","input":deadline},{"type":"limitation","input":limitation}]});
    let output = from_stdin(&["--json", "--case"], &input.to_string());
    assert!(output.status.success());
    let result: Value = serde_json::from_slice(&output.stdout).unwrap();
    for (i, args, path) in [
        (0, vec!["--json"], month()),
        (1, vec!["--limitation", "--json"], recognition()),
    ] {
        let old = gk().args(args).arg(path).output().unwrap();
        assert_eq!(
            result["checks"][i]["report"],
            serde_json::from_slice::<Value>(&old.stdout).unwrap()
        );
    }
}

#[test]
fn malformed_case_and_conflicting_commands_are_errors() {
    for args in [
        &["--template", "95"][..],
        &["--catalog", "bad"],
        &["--article", "0"],
        &["--case", "--limitation", "-"],
    ] {
        let output = gk().args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(1));
        assert!(output.stdout.is_empty());
    }
    for invalid in [
        json!({"checks":[]}),
        json!({"checks":[{"type":"rule","input":{"id":"450:3:1","facts":{}}}]}),
        json!({"checks":[{"type":"rule","input":{"id":"421:1:1","facts":{"x":"да"}}}]}),
        json!({"checks":[{"type":"vote","input":{},"extra":true}]}),
    ] {
        let output = from_stdin(&["--case"], &invalid.to_string());
        assert_eq!(output.status.code(), Some(1));
        assert!(!output.stderr.is_empty());
    }
}
