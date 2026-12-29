use chrono::NaiveDate as Date;
use gk_part_1::{
    chapter11::{Calendar, Period},
    chapter12::*,
};
use legal_core::{Fact, IssueKind, Outcome, Report};
use serde_json::{Value, json};

fn d(s: &str) -> Date {
    s.parse().unwrap()
}

fn example(name: &str) -> Request {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/limitation")
        .join(name);
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

fn resolved(request: &Request) -> Assessment {
    let report = request.evaluate();
    let Outcome::Resolved(answer) = report.outcome else {
        panic!("{report}")
    };
    answer
}

fn issue(report: Report<Assessment>, kind: IssueKind, code: &str) {
    let Outcome::Unresolved(ref problem) = report.outcome else {
        panic!("{report}")
    };
    assert_eq!(problem.kind, kind, "{report}");
    assert_eq!(problem.code, code, "{report}");
    assert!(!report.steps.is_empty());
}

fn fixed(as_of: &str, events: Value) -> Request {
    serde_json::from_value(json!({
        "as_of": as_of, "calendar":"all_days", "start": {"type":"fixed","due_on":"2022-06-10"}, "events":events,
    })).unwrap()
}

#[test]
fn supreme_court_307_es23_884_pretrial_matters() {
    // ВС РФ, 02.08.2023, № 307-ЭС23-884. Исходная дата и влияние претензии.
    let mut request = example("claim.json");
    let with = resolved(&request);
    assert_eq!(with.starts_on, Some(d("2018-04-06")));
    assert_eq!(with.last_day, Some(d("2021-05-05")));
    assert_eq!(with.status, Status::Running);
    request.events.clear();
    let without = resolved(&request);
    assert_eq!(without.last_day, Some(d("2021-04-05")));
    assert_eq!(without.status, Status::Expired);
}

#[test]
fn supreme_court_89_kg24_8_k7_order_excludes_time_in_court() {
    // ВС РФ, 10.09.2024, № 89-КГ24-8-К7. Первый просроченный платёж.
    let mut request = example("order.json");
    let answer = resolved(&request);
    assert_eq!(answer.status, Status::InCourt);
    assert_eq!(answer.last_day, None);
    request.events.pop();
    let answer = resolved(&request);
    assert_eq!(answer.nominal_last_day, Some(d("2023-04-09")));
    assert_eq!(answer.last_day, Some(d("2023-04-10")));
    request.events.clear();
    assert_eq!(resolved(&request).status, Status::Expired);
}

#[test]
fn recognition_and_cession_apply_in_date_order() {
    let mut case = example("recognition.json");
    let original = case.evaluate();
    case.events.reverse();
    assert_eq!(original, case.evaluate());
    let answer = resolved(&case);
    assert_eq!(answer.starts_on, Some(d("2024-05-16")));
    assert_eq!(answer.nominal_last_day, Some(d("2027-05-15")));
    assert_eq!(answer.last_day, Some(d("2027-05-17")));
    case.events.remove(0);
    assert_eq!(resolved(&case).last_day, Some(d("2025-03-14")));
}

#[test]
fn only_written_recognition_after_expiry_restarts() {
    let mut case = fixed("2026-01-01", json!([]));
    for (form, expected) in [(false, "2025-06-10"), (true, "2028-06-11")] {
        case.events = vec![Event::Recognition {
            on: d("2025-06-11"),
            established: Fact::Known(true),
            written: Fact::Known(form),
        }];
        assert_eq!(resolved(&case).last_day, Some(d(expected)));
    }
    case.events = vec![Event::Recognition {
        on: d("2025-06-11"),
        established: Fact::Known(true),
        written: Fact::Unknown,
    }];
    issue(case.evaluate(), IssueKind::MissingFacts, "written");
}

#[test]
fn recognition_on_shifted_last_day_is_timely_and_disputed_recognition_stops() {
    let mut case = Request::new(
        d("2025-03-04"),
        Start::Fixed {
            due_on: d("2022-03-02"),
        },
    );
    let event = |established| Event::Recognition {
        on: d("2025-03-03"),
        established,
        written: Fact::Unknown,
    };
    case.events = vec![event(Fact::Known(true))];
    assert_eq!(resolved(&case).nominal_last_day, Some(d("2028-03-03")));
    assert_eq!(resolved(&case).last_day, None); // будущий календарь не определён
    case.events = vec![event(Fact::Known(false))];
    assert_eq!(resolved(&case).status, Status::Expired);
    case.events = vec![event(Fact::Disputed)];
    issue(case.evaluate(), IssueKind::NeedsAssessment, "recognition");
}

#[test]
fn suspensions_test_last_six_months_and_full_short_period() {
    let mut case = example("suspension.json");
    assert_eq!(resolved(&case).last_day, Some(d("2027-04-15")));
    for ground in [
        Ground::ForceMajeure,
        Ground::ArmedForcesUnderMartialLaw,
        Ground::LegalActSuspended,
        Ground::Moratorium,
    ] {
        case.events = vec![Event::Suspension {
            from: d("2025-02-01"),
            resumed_on: Some(d("2025-03-01")),
            ground,
        }];
        assert_eq!(resolved(&case).last_day, Some(d("2026-10-05")));
        case.events = vec![Event::Suspension {
            from: d("2026-01-01"),
            resumed_on: None,
            ground,
        }];
        let result = resolved(&case);
        assert_eq!(result.status, Status::Suspended);
        assert_eq!(result.last_day, None);
    }
    let mut short = fixed(
        "2022-10-01",
        json!([{"type":"suspension", "ground":"moratorium","from":"2022-06-20","resumed_on":"2022-08-10"}]),
    );
    short.special = Some(Special {
        law: "Тестовая норма".into(),
        period: Period::Months {
            count: 3.try_into().unwrap(),
        },
    });
    assert_eq!(resolved(&short).last_day, Some(d("2022-11-10")));
}

#[test]
fn pretrial_uses_actual_duration_or_default_and_never_adds_six_month_floor() {
    for (ended, last) in [(Some("2025-06-05"), "2025-06-14"), (None, "2025-12-10")] {
        let case = fixed(
            "2025-12-12",
            json!([{"type":"pretrial","from":"2025-06-01","ended_on":ended}]),
        );
        assert_eq!(resolved(&case).last_day, Some(d(last)));
    }
    let open = fixed(
        "2025-07-01",
        json!([{"type":"pretrial","from":"2025-06-01"}]),
    );
    assert_eq!(resolved(&open).status, Status::Suspended);
}

#[test]
fn court_outcomes_change_the_unspent_balance() {
    for (outcome, last) in [
        (json!({"type":"returned"}), "2025-06-10"),
        (
            json!({"type":"left_without_review","effective_on":"2025-07-01","claimant_fault":true}),
            "2025-07-10",
        ),
        (
            json!({"type":"left_without_review","effective_on":"2025-07-01","claimant_fault":false}),
            "2026-01-01",
        ),
        (
            json!({"type":"criminal_claim","verdict_effective_on":"2025-07-01"}),
            "2026-01-01",
        ),
        (
            json!({"type":"order_cancelled","on":"2025-07-01"}),
            "2026-01-01",
        ),
        (
            json!({"type":"terminated","effective_on":"2025-07-01"}),
            "2026-01-01",
        ),
    ] {
        let case = fixed(
            "2025-09-01",
            json!([{"type":"court","filed_on":"2025-06-01","outcome":outcome}]),
        );
        assert_eq!(resolved(&case).last_day, Some(d(last)), "{outcome}");
    }
    let case = fixed(
        "2025-09-01",
        json!([{"type":"court","filed_on":"2025-06-01","outcome":{"type":"criminal_claim"}}]),
    );
    assert_eq!(resolved(&case).status, Status::InCourt);
}

#[test]
fn overlapping_or_invalid_intervals_are_not_double_counted() {
    let overlap = fixed(
        "2025-08-01",
        json!([
            {"type":"pretrial","from":"2025-05-01","ended_on":"2025-05-15"},
            {"type":"court","filed_on":"2025-05-10","outcome":{"type":"pending"}}
        ]),
    );
    issue(overlap.evaluate(), IssueKind::NeedsAssessment, "overlap");
    let reversed = fixed(
        "2025-07-01",
        json!([{"type":"pretrial","from":"2025-05-01","ended_on":"2025-04-15"}]),
    );
    issue(reversed.evaluate(), IssueKind::InvalidInput, "interval");
    let future = fixed(
        "2025-06-01",
        json!([{"type":"party_change","on":"2025-06-02"}]),
    );
    issue(future.evaluate(), IssueKind::InvalidInput, "future_event");
}

#[test]
fn restoration_must_also_pass_the_objective_cap() {
    let mut case = example("restoration.json");
    assert_eq!(
        resolved(&case).court_effect,
        CourtEffect::NeedsJudicialAssessment
    );
    case.calendar = Calendar::AllDays;
    case.events.clear();
    case.start = Some(Start::Fixed {
        due_on: d("2015-02-01"),
    });
    let r = case.restoration.as_mut().unwrap();
    r.from = d("2018-01-01");
    r.through = d("2018-02-01");
    assert_eq!(resolved(&case).court_effect, CourtEffect::GroundForDenial);
}

#[test]
fn shifted_end_does_not_shorten_the_restoration_window_for_short_terms() {
    let mut case = example("restoration.json");
    case.calendar = Calendar::Weekdays;
    case.as_of = d("2025-09-09");
    case.events.clear();
    case.start = Some(Start::Fixed {
        due_on: d("2025-03-06"),
    });
    case.special = Some(Special {
        law: "Тестовая норма".into(),
        period: Period::HalfYear {},
    });
    let r = case.restoration.as_mut().unwrap();
    r.from = d("2025-03-07");
    r.through = d("2025-03-08");
    let answer = resolved(&case);
    assert_eq!(answer.last_day, Some(d("2025-09-08")));
    assert_eq!(answer.court_effect, CourtEffect::NeedsJudicialAssessment);
}

#[test]
fn special_exclusions_and_unknown_facts_stay_distinct() {
    assert_eq!(
        resolved(&example("health.json")).compensation_from,
        Some(d("2023-10-06"))
    );
    issue(
        example("unknown.json").evaluate(),
        IssueKind::NeedsAssessment,
        "defendant_known",
    );
    let mut case = fixed("2026-01-01", json!([]));
    case.claim = Claim::AntiCorruptionRecovery {};
    case.start = None;
    assert_eq!(resolved(&case).status, Status::Exempt);
    case.claim = Claim::Ordinary {};
    issue(case.evaluate(), IssueKind::MissingFacts, "start");
}

#[test]
fn same_day_and_reversed_court_events_need_clarification_even_after_expiry() {
    let collision = fixed(
        "2025-06-11",
        json!([
            {"type":"recognition","on":"2025-06-10","established":{"known":true}},
            {"type":"court","filed_on":"2025-06-10","outcome":{"type":"pending"}}
        ]),
    );
    issue(
        collision.evaluate(),
        IssueKind::NeedsAssessment,
        "same_day_events",
    );
    let reversed = fixed(
        "2025-09-01",
        json!([{
            "type":"court","filed_on":"2025-07-10","outcome":{"type":"order_cancelled","on":"2025-07-05"}
        }]),
    );
    issue(reversed.evaluate(), IssueKind::InvalidInput, "interval");
}

#[test]
fn a_timely_recognition_matters_across_the_original_ten_year_ceiling() {
    let mut case = Request::new(
        d("2025-01-15"),
        Start::Knowledge {
            violation_on: d("2014-06-02"),
            violation_known: Fact::Known(d("2023-01-12")),
            defendant_known: Fact::Known(d("2023-04-01")),
        },
    );
    let recognition = |date| Event::Recognition {
        on: d(date),
        established: Fact::Known(true),
        written: Fact::Known(true),
    };
    // 2 июня — воскресенье. 3 июня остаётся последним днём.
    case.events = vec![recognition("2024-06-03")];
    assert_eq!(resolved(&case).last_day, Some(d("2027-06-03")));
    case.events = vec![recognition("2024-06-04")];
    issue(
        case.evaluate(),
        IssueKind::NeedsAssessment,
        "recognition_after_cap",
    );
}

#[test]
fn actual_end_of_six_month_window_and_procedural_limits() {
    let mut case = Request::new(
        d("2025-09-09"),
        Start::Fixed {
            due_on: d("2022-09-06"),
        },
    );
    case.calendar = Calendar::Weekdays;
    // 6 сентября сдвигается на 8-е. Препятствие прекратилось до 9 марта.
    case.events = vec![Event::Suspension {
        from: d("2025-03-07"),
        resumed_on: Some(d("2025-03-08")),
        ground: Ground::Moratorium,
    }];
    assert_eq!(resolved(&case).last_day, Some(d("2025-09-08")));
    let mut case = fixed(
        "2025-07-01",
        json!([{"type":"pretrial","from":"2025-06-01",
        "limit":{"unit":"days","count":10}, "ended_on":"2025-06-20"}]),
    );
    assert_eq!(resolved(&case).last_day, Some(d("2025-06-20")));
    case.events = vec![Event::Pretrial {
        from: d("2025-06-11"),
        limit: None,
        ended_on: None,
    }];
    assert_eq!(resolved(&case).status, Status::Expired);
}
