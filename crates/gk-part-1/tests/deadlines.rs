use chrono::{NaiveDate, NaiveDateTime};
use gk_part_1::chapter11::*;
use legal_core::{Fact, IssueKind, Outcome, Provision, Report, StepKind};
use legal_time::{CalendarOverrides, FederalCalendar, WorkCalendar};
use serde_json::json;
use std::num::NonZeroU32;

fn date(d: &str) -> NaiveDate {
    d.parse().unwrap()
}
fn at(when: &str) -> NaiveDateTime {
    when.parse().unwrap()
}
fn day(d: &str) -> Request {
    Request::new(Source::Court, Term::Date { date: date(d) })
}

fn resolved(report: Report<Deadline>) -> Deadline {
    let Outcome::Resolved(deadline) = report.outcome else {
        panic!("{report}")
    };
    deadline
}

fn issue(report: Report<Deadline>, kind: IssueKind, code: &str) {
    let Outcome::Unresolved(ref problem) = report.outcome else {
        panic!("{report}")
    };
    assert_eq!(problem.kind, kind, "{report}");
    assert_eq!(problem.code, code, "{report}");
    assert!(!problem.message.is_empty());
    assert!(!report.steps.is_empty());
}

fn event(occurred_on: Fact<NaiveDate>, inevitable: Fact<bool>) -> Request {
    Request::new(
        Source::Law,
        Term::Event {
            event: Event {
                name: "Событие".into(),
                occurred_on,
            },
            inevitable,
        },
    )
}

#[test]
fn absolute_date_and_event_have_no_extra_day_under_article_191() {
    let moment = date("2025-02-28");
    let absolute = day("2025-02-28").evaluate();
    let by_event = event(Fact::Known(moment), Fact::Known(true)).evaluate();
    for report in [absolute, by_event] {
        assert!(
            !report
                .steps
                .iter()
                .any(|s| matches!(s.provision.article, 191 | 192))
        );
        let d = resolved(report);
        assert_eq!(d.starts_at, None);
        assert_eq!(d.last_day, moment);
        assert_eq!(d.timing, None);
    }
}

#[test]
fn uncertainty_is_not_a_negative_fact() {
    let occurrence = Fact::Known(date("2026-01-16"));
    for status in [Fact::Disputed, Fact::Unknown] {
        issue(
            event(occurrence.clone(), status).evaluate(),
            IssueKind::NeedsAssessment,
            "inevitability",
        );
    }
    issue(
        event(occurrence, Fact::Known(false)).evaluate(),
        IssueKind::NotApplicable,
        "contingent_event",
    );
    issue(
        event(Fact::Unknown, Fact::Known(true)).evaluate(),
        IssueKind::MissingFacts,
        "event_date",
    );
    issue(
        event(Fact::Disputed, Fact::Known(true)).evaluate(),
        IssueKind::NeedsAssessment,
        "disputed_date",
    );
}

#[test]
fn period_anchor_requires_a_date_but_no_inevitability_finding() {
    let period = |occurred_on| Term::Period {
        from: Anchor::Event {
            event: Event {
                name: "Передача".into(),
                occurred_on,
            },
        },
        period: Period::Days {
            count: NonZeroU32::MIN,
        },
    };
    let unresolved = Request::new(Source::Transaction, period(Fact::Unknown)).evaluate();
    issue(unresolved, IssueKind::MissingFacts, "event_date");
    let known = Request::new(Source::Transaction, period(Fact::Known(date("2025-02-28"))));
    let result = resolved(known.evaluate());
    assert_eq!(result.starts_at, Some(at("2025-03-01T00:00:00")));
    assert_eq!(result.nominal_last_day, date("2025-03-01"));
    assert_eq!(result.last_day, date("2025-03-03"));
}

#[test]
fn federal_rollover_handles_holidays_and_working_saturdays() {
    for (given, expected) in [
        ("2025-02-15", "2025-02-17"),
        ("2025-05-01", "2025-05-05"),
        ("2025-11-01", "2025-11-01"),
        ("2025-12-31", "2026-01-12"),
        ("2026-12-31", "2027-01-11"),
    ] {
        let result = resolved(day(given).evaluate());
        assert_eq!(result.nominal_last_day, date(given));
        assert_eq!(result.last_day, date(expected));
        assert_eq!(
            result.cutoff_exclusive.unwrap().date(),
            date(expected).succ_opt().unwrap()
        );
    }
}

#[test]
fn no_guesses_past_the_last_covered_year() {
    let report = day("2027-12-31").evaluate();
    assert!(report.to_string().contains("2028-01-01"));
    issue(report, IssueKind::MissingFacts, "calendar_day");
    let local = CalendarOverrides::new(FederalCalendar, "Местный календарь")
        .with_day(date("2025-03-03"), false);
    let report = day("2025-03-02").evaluate_with(&local);
    assert!(report.to_string().contains("Местный календарь"));
    assert_eq!(resolved(report).last_day, date("2025-03-04"));
}

#[test]
fn endless_nonworking_calendar_does_not_loop_forever() {
    struct Closed;
    impl WorkCalendar for Closed {
        fn name(&self) -> &str {
            "Закрыто"
        }
        fn is_working_day(&self, _: NaiveDate) -> Option<bool> {
            Some(false)
        }
    }
    issue(
        day("2026-01-01").evaluate_with(&Closed),
        IssueKind::MissingFacts,
        "calendar_limit",
    );
}

#[test]
fn strict_sunday_performance_needs_explicit_grounds() {
    let mut request = day("2025-03-02");
    request.rollover = Rollover::Fixed(String::new());
    issue(request.evaluate(), IssueKind::MissingFacts, "fixed_reason");
    request.rollover = Rollover::Fixed("Проведение концерта именно в воскресенье".into());
    let report = request.evaluate();
    assert!(
        report
            .steps
            .iter()
            .any(|s| s.provision.article == 193 && s.kind == StepKind::Interpretation)
    );
    assert_eq!(resolved(report).last_day, date("2025-03-02"));
}

#[test]
fn midnight_is_a_strict_boundary_for_general_and_both_written_documents() {
    for (time, expected) in [
        ("2025-03-03T23:59:59.999999999", Timing::InTime),
        ("2025-03-04T00:00:00", Timing::Late),
    ] {
        let observed = Some(at(time));
        for (action, point) in [
            (
                Action::General {
                    performed_at: observed,
                },
                1,
            ),
            (
                Action::Postal {
                    document: WrittenDocument::Notice,
                    accepted_at: observed,
                },
                2,
            ),
            (
                Action::Postal {
                    document: WrittenDocument::Statement,
                    accepted_at: observed,
                },
                2,
            ),
        ] {
            let mut request = day("2025-03-02");
            request.action = action;
            let report = request.evaluate();
            assert_eq!(
                report.steps.last().unwrap().provision,
                Provision::article(194).point(point)
            );
            assert_eq!(resolved(report).timing, Some(expected));
        }
    }
}

fn office(close: Option<&str>, performed_at: Option<&str>) -> Action {
    Action::Organization {
        closes_at: close.map(|value| value.parse().unwrap()),
        performed_at: performed_at.map(at),
    }
}

#[test]
fn office_uses_actual_operating_cutoff_on_shifted_day() {
    let mut request = day("2025-03-02");
    for (when, expected) in [
        ("2025-03-03T16:59:59", Timing::InTime),
        ("2025-03-03T17:00:00", Timing::Late),
        ("2025-03-03T17:00:01", Timing::Late),
    ] {
        request.action = office(Some("17:00:00"), Some(when));
        let result = resolved(request.evaluate());
        assert_eq!(result.cutoff_exclusive, Some(at("2025-03-03T17:00:00")));
        assert_eq!(result.timing, Some(expected));
    }
    request.action = office(None, None);
    let report = request.evaluate();
    assert!(report.to_string().contains("2025-03-03"));
    issue(report, IssueKind::MissingFacts, "operation_hours");
    request.action = office(Some("00:00:00"), None);
    issue(
        request.evaluate(),
        IssueKind::NeedsAssessment,
        "midnight_closing",
    );
}

fn hours(anchor: &str, count: u32, start: Option<HourStart>) -> Request {
    Request::new(
        Source::Transaction,
        Term::Period {
            from: Anchor::Date { date: date(anchor) },
            period: Period::Hours {
                count: NonZeroU32::new(count).unwrap(),
                start,
            },
        },
    )
}

fn exact(time: &str) -> Option<HourStart> {
    Some(HourStart::At(time.parse().unwrap()))
}

#[test]
fn hour_start_is_explicit_and_midnight_belongs_to_the_ending_day() {
    issue(
        hours("2025-02-27", 24, None).evaluate(),
        IssueKind::NeedsAssessment,
        "hour_start",
    );
    let end = resolved(hours("2025-02-27", 24, Some(HourStart::NextDay)).evaluate());
    assert_eq!(end.starts_at, Some(at("2025-02-28T00:00:00")));
    assert_eq!(end.last_day, date("2025-02-28"));
    assert_eq!(end.cutoff_exclusive, Some(at("2025-03-01T00:00:00")));
    let end = resolved(hours("2025-02-28", 4, exact("22:30:00")).evaluate());
    assert_eq!(end.nominal_last_day, date("2025-03-01"));
    assert_eq!(end.cutoff_exclusive, Some(at("2025-03-03T02:30:00")));
}

#[test]
fn hourly_cutoff_and_operation_hours_both_apply() {
    let mut request = hours("2025-03-03", 4, exact("14:30:00"));
    request.action = office(Some("17:30:00"), None);
    assert_eq!(
        resolved(request.evaluate()).cutoff_exclusive,
        Some(at("2025-03-03T17:30:00"))
    );
    request.action = office(Some("19:00:00"), None);
    assert_eq!(
        resolved(request.evaluate()).cutoff_exclusive,
        Some(at("2025-03-03T18:30:00"))
    );
    request.action = office(Some("14:30:00"), None);
    issue(
        request.evaluate(),
        IssueKind::NeedsAssessment,
        "no_action_window",
    );
    request.action = Action::Postal {
        document: WrittenDocument::Notice,
        accepted_at: Some(at("2025-03-03T18:30:00")),
    };
    assert_eq!(resolved(request.evaluate()).timing, Some(Timing::Late));
}

#[test]
fn early_action_is_distinct_from_late_or_timely() {
    let mut request = hours("2026-02-02", 2, exact("15:30:00"));
    request.action = Action::General {
        performed_at: Some(at("2026-02-02T15:29:59")),
    };
    assert_eq!(
        resolved(request.evaluate()).timing,
        Some(Timing::BeforeStart)
    );
}

#[test]
fn chrono_leap_seconds_are_not_ordinary_local_times() {
    issue(
        hours("2025-03-04", 3, exact("13:59:60")).evaluate(),
        IssueKind::InvalidInput,
        "leap_second",
    );
    let mut request = day("2025-03-04");
    for action in [
        office(Some("16:59:60"), None),
        office(Some("17:00:00"), Some("2025-03-04T16:59:60")),
        Action::Postal {
            document: WrittenDocument::Notice,
            accepted_at: Some(at("2025-03-04T16:59:60")),
        },
    ] {
        request.action = action;
        issue(request.evaluate(), IssueKind::InvalidInput, "leap_second");
    }
}

#[test]
fn half_periods_do_not_accept_a_silently_ignored_count() {
    for unit in ["half_month", "half_year"] {
        assert!(serde_json::from_value::<Period>(json!({"unit":unit})).is_ok());
        assert!(serde_json::from_value::<Period>(json!({"unit":unit,"count":2})).is_err());
    }
}

#[test]
fn sub_nanosecond_precision_is_rejected_instead_of_truncated() {
    let office = json!({
        "type":"organization",
        "closes_at":"17:00:00.0000000009",
        "performed_at":"2025-03-03T17:00:00.0000000001"
    });
    assert!(serde_json::from_value::<Action>(office).is_err());
    let start = json!({"at":"17:00:00.0000000001"});
    assert!(serde_json::from_value::<HourStart>(start).is_err());
    let postal = json!({"type":"postal", "document":"statement", "accepted_at":"2025-03-03T17:00:00.0000000001"});
    assert!(serde_json::from_value::<Action>(postal).is_err());
}

#[test]
fn maximum_dates_fail_without_panicking() {
    let mut request = Request::new(
        Source::Law,
        Term::Date {
            date: NaiveDate::MAX,
        },
    );
    request.calendar = Calendar::AllDays;
    issue(
        request.evaluate(),
        IssueKind::InvalidInput,
        "date_out_of_range",
    );
    issue(
        hours("2025-03-04", u32::MAX, Some(HourStart::NextDay)).evaluate(),
        IssueKind::InvalidInput,
        "date_out_of_range",
    );
}
