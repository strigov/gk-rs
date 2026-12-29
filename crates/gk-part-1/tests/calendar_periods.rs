//! Здесь все дни рабочие, чтобы перенос по ст. 193 не скрывал ошибки в ст. 191–192.
use chrono::{Datelike, NaiveDate, NaiveTime};
use gk_part_1::chapter11::*;
use legal_core::{Fact, IssueKind, Outcome, Report, StepKind};
use std::num::NonZeroU32;

fn date(value: &str) -> NaiveDate {
    value.parse().unwrap()
}

fn count(value: u32) -> NonZeroU32 {
    NonZeroU32::new(value).unwrap()
}

fn evaluate(from: Anchor, period: Period) -> Report<Deadline> {
    let mut request = Request::new(Source::Law, Term::Period { from, period });
    request.calendar = Calendar::AllDays;
    request.evaluate()
}

fn from_date(date: NaiveDate, period: Period) -> Report<Deadline> {
    evaluate(Anchor::Date { date }, period)
}

fn resolved(report: Report<Deadline>) -> Deadline {
    let Outcome::Resolved(deadline) = report.outcome else {
        panic!("{report}");
    };
    assert_eq!(deadline.last_day, deadline.nominal_last_day);
    deadline
}

#[test]
fn supreme_court_inheritance_examples() {
    // П. 38 постановления Пленума ВС РФ от 29.05.2012 № 9.
    // https://www.vsrf.ru/documents/all/8296
    for (name, occurred, first, last) in [
        (
            "Открытие наследства",
            "2012-01-31",
            "2012-02-01",
            "2012-07-31",
        ),
        (
            "Отказ от наследства",
            "2012-03-19",
            "2012-03-20",
            "2012-09-19",
        ),
    ] {
        let event = Event {
            name: name.into(),
            occurred_on: Fact::Known(date(occurred)),
        };
        let report = evaluate(Anchor::Event { event }, Period::Months { count: count(6) });
        let deadline = resolved(report);
        assert_eq!(
            deadline.starts_at,
            Some(date(first).and_time(NaiveTime::MIN))
        );
        assert_eq!(deadline.last_day, date(last));
    }
}

#[test]
fn calendar_days_and_weeks_exclude_anchor_but_include_weekends() {
    let anchor = date("2025-01-31"); // пятница
    for (period, last) in [
        (Period::Days { count: count(1) }, "2025-02-01"),
        (Period::Days { count: count(30) }, "2025-03-02"),
        (Period::Weeks { count: count(2) }, "2025-02-14"),
        (Period::HalfMonth {}, "2025-02-15"),
    ] {
        let deadline = resolved(from_date(anchor, period));
        assert_eq!(
            deadline.starts_at,
            Some(date("2025-02-01").and_time(NaiveTime::MIN))
        );
        assert_eq!(deadline.last_day, date(last), "{period:?}");
    }
}

#[test]
fn calendar_arithmetic_clamps_only_in_the_final_month() {
    for (anchor, period, last) in [
        (
            "2025-01-31",
            Period::Months { count: count(2) },
            "2025-03-31",
        ),
        ("2023-08-31", Period::HalfYear {}, "2024-02-29"),
        ("2024-08-31", Period::HalfYear {}, "2025-02-28"),
        (
            "2024-02-29",
            Period::Years { count: count(4) },
            "2028-02-29",
        ),
        (
            "2023-03-01",
            Period::Years { count: count(1) },
            "2024-03-01",
        ),
    ] {
        let deadline = resolved(from_date(date(anchor), period));
        assert_eq!(deadline.last_day, date(last), "{anchor} {period:?}");
    }
}

#[test]
fn missing_leap_anniversary_is_explained_as_interpretation() {
    let report = from_date(date("2024-02-29"), Period::Years { count: count(1) });
    assert!(
        report
            .steps
            .iter()
            .any(|step| step.provision.article == 192 && step.kind == StepKind::Interpretation)
    );
    assert_eq!(resolved(report).last_day, date("2025-02-28"));
}

#[test]
fn one_month_preserves_day_if_it_exists_otherwise_uses_last_day() {
    // Включая високосное столетие 2000 и невисокосное 2100.
    for year in [2000, 2023, 2024, 2100] {
        for month in 1..=12 {
            for day in 28..=31 {
                let Some(anchor) = NaiveDate::from_ymd_opt(year, month, day) else {
                    continue;
                };
                let last = resolved(from_date(anchor, Period::Months { count: count(1) })).last_day;
                let next_month = month % 12 + 1;
                let next_year = year + i32::from(month == 12);
                assert_eq!(
                    (last.year(), last.month()),
                    (next_year, next_month),
                    "{anchor}"
                );
                match NaiveDate::from_ymd_opt(next_year, next_month, day) {
                    Some(same_day) => assert_eq!(last, same_day, "{anchor}"),
                    None => assert_eq!(last.succ_opt().unwrap().day(), 1, "{anchor}"),
                }
            }
        }
    }
}

#[test]
fn quarters_are_aligned_with_the_start_of_the_calendar_year() {
    for (anchor, n, last) in [
        ("2024-12-31", 1, "2025-03-31"),
        ("2025-03-31", 1, "2025-06-30"),
        ("2025-06-30", 1, "2025-09-30"),
        ("2025-09-30", 1, "2025-12-31"),
        ("2025-09-30", 2, "2026-03-31"),
    ] {
        let period = Period::Quarters {
            count: count(n),
            partial: None,
        };
        let deadline = resolved(from_date(date(anchor), period));
        assert_eq!(
            deadline.starts_at,
            Some(date(anchor).succ_opt().unwrap().and_time(NaiveTime::MIN))
        );
        assert_eq!(deadline.last_day, date(last), "{anchor} {period:?}");
    }
}

#[test]
fn partial_quarter_requires_a_choice() {
    let quarter = |partial| {
        from_date(
            date("2025-11-15"),
            Period::Quarters {
                count: count(1),
                partial,
            },
        )
    };
    let Outcome::Unresolved(issue) = quarter(None).outcome else {
        panic!("Не установлен порядок учёта неполного квартала");
    };
    assert_eq!(issue.kind, IssueKind::NeedsAssessment);
    assert_eq!(issue.provision.article, 192);
    for (choice, last) in [
        (PartialQuarter::Include, "2025-12-31"),
        (PartialQuarter::NextFull, "2026-03-31"),
    ] {
        assert_eq!(resolved(quarter(Some(choice))).last_day, date(last));
    }
}

#[test]
fn large_counts_never_wrap_into_valid_short_periods() {
    for period in [
        Period::Days {
            count: NonZeroU32::MAX,
        },
        Period::Weeks {
            count: count(u32::MAX / 7 + 1),
        },
        Period::Months {
            count: NonZeroU32::MAX,
        },
        Period::Quarters {
            count: count(u32::MAX / 3 + 1),
            partial: None,
        },
        Period::Years {
            count: count(u32::MAX / 12 + 1),
        },
    ] {
        let report = from_date(date("2025-12-31"), period);
        let Outcome::Unresolved(issue) = report.outcome else {
            panic!("Переполнение при расчёте {period:?}");
        };
        assert_eq!(issue.kind, IssueKind::InvalidInput, "{period:?}");
    }
}
