use gk_part_1::chapter11::{Action, Deadline, RULES, Request, Timing};
use legal_core::{IssueKind, Outcome};
use std::fs;
use std::path::Path;

fn example(name: &str) -> Request {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples")
        .join(name);
    serde_json::from_slice(&fs::read(path).unwrap()).unwrap()
}

#[test]
fn readme_examples_are_reproducible_and_explained() {
    for (name, nominal, actual, timing) in [
        (
            "month.json",
            "2025-02-28",
            "2025-02-28",
            Some(Timing::InTime),
        ),
        (
            "office.json",
            "2025-02-15",
            "2025-02-17",
            Some(Timing::Late),
        ),
        (
            "postal.json",
            "2025-03-02",
            "2025-03-03",
            Some(Timing::InTime),
        ),
        ("quarter.json", "2025-12-31", "2026-01-12", None),
        (
            "hours.json",
            "2026-02-02",
            "2026-02-02",
            Some(Timing::InTime),
        ),
    ] {
        let request = example(name);
        let report = request.evaluate();
        let json = serde_json::to_string(&request).unwrap();
        let replay: Request = serde_json::from_str(&json).unwrap();
        assert_eq!(report, replay.evaluate());
        assert_eq!(report.rules, RULES);
        let Outcome::Resolved(Deadline {
            nominal_last_day,
            last_day,
            cutoff_exclusive,
            timing: observed,
            ..
        }) = report.outcome
        else {
            panic!("{name} — {report}");
        };
        assert_eq!(nominal_last_day.to_string(), nominal, "{name}");
        assert_eq!(last_day.to_string(), actual, "{name}");
        assert_eq!(observed, timing, "{name}");
        let date_only = matches!(request.action, Action::DateOnly {});
        assert_eq!(cutoff_exclusive.is_none(), date_only);
        assert_eq!(
            report.steps.iter().any(|s| s.provision.article == 194),
            !date_only
        );
        for day in [nominal, actual] {
            assert!(
                report.steps.iter().any(|s| s.explanation.contains(day)),
                "{report}"
            );
        }
    }
}

#[test]
fn missing_event_preserves_the_reason_and_the_previous_steps() {
    let report = example("missing-event.json").evaluate();
    let Outcome::Unresolved(ref issue) = report.outcome else {
        panic!("{report}")
    };
    assert_eq!(issue.kind, IssueKind::MissingFacts);
    assert_eq!(issue.code, "event_date");
    assert!(
        report
            .steps
            .iter()
            .any(|s| s.explanation.contains("Неизбежность"))
    );
    assert!(report.steps.iter().all(|s| s.provision.article == 190));
}
