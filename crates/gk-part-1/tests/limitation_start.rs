use chrono::NaiveDate;
use gk_part_1::{chapter11::Period, chapter12::*};
use legal_core::{Fact, IssueKind, Outcome};

fn d(day: &str) -> NaiveDate {
    day.parse().unwrap()
}

fn resolved(request: &Request) -> Assessment {
    let report = request.evaluate();
    let Outcome::Resolved(result) = report.outcome else {
        panic!("{report}");
    };
    result
}

fn knowledge(violation: Fact<NaiveDate>, defendant: Fact<NaiveDate>) -> Request {
    Request::new(
        d("2025-04-01"),
        Start::Knowledge {
            violation_on: d("2021-01-11"),
            violation_known: violation,
            defendant_known: defendant,
        },
    )
}

#[test]
fn both_violation_and_defendant_must_be_known() {
    let early = "2021-01-15";
    let late = "2022-06-10";
    for (a, b) in [(early, late), (late, early)] {
        let result = resolved(&knowledge(Fact::Known(d(a)), Fact::Known(d(b))));
        assert_eq!(result.starts_on, Some(d("2022-06-11")));
        assert_eq!(result.last_day, Some(d("2025-06-10")));
        assert_eq!(result.status, Status::Running);
    }
}

#[test]
fn unknown_and_disputed_facts_have_distinct_results() {
    let known = Fact::Known(d("2022-06-10"));
    for (request, kind, code) in [
        (
            knowledge(Fact::Unknown, known.clone()),
            IssueKind::MissingFacts,
            "violation_known",
        ),
        (
            knowledge(known, Fact::Disputed),
            IssueKind::NeedsAssessment,
            "defendant_known",
        ),
    ] {
        let report = request.evaluate();
        let Outcome::Unresolved(issue) = report.outcome else {
            panic!("{report}")
        };
        assert_eq!(issue.provision.article, 200);
        assert_eq!((issue.kind, issue.code), (kind, code));
    }
}

#[test]
fn ten_year_limit_can_expire_before_knowledge_unless_exempt_under_327_fz() {
    let mut request = Request::new(
        d("2025-01-10"),
        Start::Knowledge {
            violation_on: d("2014-05-14"),
            violation_known: Fact::Known(d("2024-06-10")),
            defendant_known: Fact::Known(d("2024-06-10")),
        },
    );
    let ordinary = resolved(&request);
    assert_eq!(ordinary.status, Status::Expired);
    assert_eq!(ordinary.starts_on, None);
    assert_eq!(ordinary.last_day, Some(d("2024-05-14")));

    request.cap = Cap::ReligiousProperty;
    let exception = resolved(&request);
    assert_eq!(exception.status, Status::Running);
    assert_eq!(exception.last_day, Some(d("2027-06-10")));
    assert!(request.evaluate().to_string().contains("327-ФЗ"));
}

#[test]
fn demand_allows_a_grace_period() {
    for (grace_until, first, last) in [
        (None, "2022-06-11", "2025-06-10"),
        (Some(d("2022-06-17")), "2022-06-18", "2025-06-17"),
    ] {
        let start = Start::Demand {
            incurred_on: d("2020-01-10"),
            demanded_on: d("2022-06-10"),
            grace_until,
        };
        let result = resolved(&Request::new(d("2025-06-12"), start));
        assert_eq!(result.starts_on, Some(d(first)));
        assert_eq!(result.last_day, Some(d(last)));
    }
}

#[test]
fn absence_of_demand_does_not_remove_the_outer_limit() {
    let start = Start::AwaitingDemand {
        incurred_on: d("2015-06-10"),
    };
    let mut request = Request::new(d("2025-06-10"), start);
    let pending = resolved(&request);
    assert_eq!(pending.status, Status::NotStarted);
    assert_eq!(pending.starts_on, None);
    request.as_of = d("2025-06-11");
    let expired = resolved(&request);
    assert_eq!(expired.status, Status::Expired);
    assert_eq!(expired.last_day, Some(d("2025-06-10")));
}

#[test]
fn recourse_runs_from_performance_of_the_main_obligation() {
    let start = Start::Recourse {
        performed_on: d("2022-06-10"),
    };
    let result = resolved(&Request::new(d("2025-06-10"), start));
    assert_eq!(result.starts_on, Some(d("2022-06-11")));
    assert_eq!(result.last_day, Some(d("2025-06-10")));
}

#[test]
fn agreement_cannot_replace_the_general_or_special_period() {
    let start = Start::Fixed {
        due_on: d("2024-06-10"),
    };
    let mut request = Request::new(d("2025-06-11"), start);
    request.agreed_period = Some(Period::HalfYear {});
    assert_eq!(resolved(&request).last_day, Some(d("2027-06-10")));
    request.special = Some(Special {
        law: "Специальный закон (тест)".into(),
        period: Period::Years {
            count: 1.try_into().unwrap(),
        },
    });
    assert_eq!(resolved(&request).last_day, Some(d("2025-06-10")));
    let report = request.evaluate();
    for article in [197, 198] {
        assert!(report.steps.iter().any(|s| s.provision.article == article));
    }
}
