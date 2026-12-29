use chrono::{Datelike, NaiveDate, Weekday};
use legal_time::{AllDays, CalendarOverrides, FederalCalendar, Weekdays, WorkCalendar};

fn date(s: &str) -> NaiveDate {
    s.parse().unwrap()
}

#[test]
fn federal_calendar_matches_published_monthly_totals() {
    // В сводных числах календаря 2020 года оба особых дня включены
    // в рабочие. В прикладном расчёте их статус устанавливают отдельно.
    let calendar =
        CalendarOverrides::new(FederalCalendar, "Для сверки с производственным календарём")
            .with_day(date("2020-06-24"), true)
            .with_day(date("2020-07-01"), true);
    for (year, expected) in [
        (2014, [17, 20, 20, 22, 19, 19, 23, 21, 22, 23, 18, 23]),
        (2015, [15, 19, 21, 22, 18, 21, 23, 21, 22, 22, 20, 23]),
        (2016, [15, 20, 21, 21, 19, 21, 21, 23, 22, 21, 21, 22]),
        (2017, [17, 18, 22, 20, 20, 21, 21, 23, 21, 22, 21, 21]),
        (2018, [17, 19, 20, 21, 20, 20, 22, 23, 20, 23, 21, 21]),
        (2019, [17, 20, 20, 22, 18, 19, 23, 22, 21, 23, 20, 22]),
        (2020, [17, 19, 21, 22, 17, 21, 23, 21, 22, 22, 20, 23]),
        (2021, [15, 19, 22, 22, 19, 21, 22, 22, 22, 21, 20, 22]),
        (2022, [16, 19, 22, 21, 18, 21, 21, 23, 22, 21, 21, 22]),
        (2023, [17, 18, 22, 20, 20, 21, 21, 23, 21, 22, 21, 21]),
        (2024, [17, 20, 20, 21, 20, 19, 23, 22, 21, 23, 21, 21]),
        (2025, [17, 20, 21, 22, 18, 19, 23, 21, 22, 23, 19, 22]),
        (2026, [15, 19, 21, 22, 19, 21, 23, 21, 22, 22, 20, 22]),
        (2027, [15, 19, 22, 22, 19, 21, 22, 22, 22, 21, 20, 22]),
    ] {
        let mut totals = [0; 12];
        let january = NaiveDate::from_ymd_opt(year, 1, 1).unwrap();
        for day in january.iter_days().take_while(|day| day.year() == year) {
            if calendar.is_working_day(day).unwrap() {
                totals[day.month0() as usize] += 1;
            }
        }
        assert_eq!(totals, expected, "{year}");
    }
}

#[test]
fn saturday_transfers_change_both_dates() {
    for (saturday, rest) in [
        ("2016-02-20", "2016-02-22"),
        ("2018-04-28", "2018-04-30"),
        ("2018-06-09", "2018-06-11"),
        ("2018-12-29", "2018-12-31"),
        ("2021-02-20", "2021-02-22"),
        ("2022-03-05", "2022-03-07"),
        ("2024-04-27", "2024-04-29"),
        ("2024-11-02", "2024-04-30"),
        ("2024-12-28", "2024-12-30"),
        ("2025-11-01", "2025-11-03"),
        ("2027-02-20", "2027-02-22"),
    ] {
        assert_eq!(date(saturday).weekday(), Weekday::Sat);
        assert_eq!(FederalCalendar.is_working_day(date(saturday)), Some(true));
        assert_eq!(FederalCalendar.is_working_day(date(rest)), Some(false));
    }
}

#[test]
fn holiday_transfers_and_shortened_days() {
    for day in [
        "2014-03-10",
        "2014-05-02",
        "2014-06-13",
        "2014-11-03",
        "2015-01-09",
        "2015-03-09",
        "2015-05-04",
        "2015-05-11",
        "2016-03-07",
        "2016-05-02",
        "2016-05-03",
        "2016-06-13",
        "2017-02-24",
        "2017-05-08",
        "2017-11-06",
        "2018-03-09",
        "2018-05-02",
        "2018-11-05",
        "2019-05-02",
        "2019-05-03",
        "2019-05-10",
        "2020-02-24",
        "2020-03-09",
        "2020-05-04",
        "2020-05-05",
        "2020-05-11",
        "2021-05-03",
        "2021-05-10",
        "2021-06-14",
        "2021-11-05",
        "2021-12-31",
        "2022-05-02",
        "2022-05-03",
        "2022-05-10",
        "2022-06-13",
        "2023-02-24",
        "2023-05-08",
        "2023-11-06",
        "2024-05-10",
        "2024-12-31",
        "2025-05-02",
        "2025-05-08",
        "2025-06-13",
        "2025-12-31",
        "2026-01-09",
        "2026-03-09",
        "2026-05-11",
        "2026-12-31",
        "2027-05-03",
        "2027-05-10",
        "2027-06-14",
        "2027-11-05",
        "2027-12-31",
    ] {
        assert_eq!(
            FederalCalendar.is_working_day(date(day)),
            Some(false),
            "{day}"
        );
    }
    for day in [
        "2014-02-24",
        "2024-02-22",
        "2025-03-07",
        "2026-11-03",
        "2027-06-11",
    ] {
        assert_eq!(
            FederalCalendar.is_working_day(date(day)),
            Some(true),
            "{day}"
        );
    }
}

#[test]
fn every_new_year_break_and_first_working_day() {
    for (start, first_working) in [
        ("2014-01-01", "2014-01-09"),
        ("2015-01-01", "2015-01-12"),
        ("2016-01-01", "2016-01-11"),
        ("2016-12-31", "2017-01-09"),
        ("2017-12-30", "2018-01-09"),
        ("2018-12-30", "2019-01-09"),
        ("2020-01-01", "2020-01-09"),
        ("2021-01-01", "2021-01-11"),
        ("2021-12-31", "2022-01-10"),
        ("2022-12-31", "2023-01-09"),
        ("2023-12-30", "2024-01-09"),
        ("2024-12-29", "2025-01-09"),
        ("2025-12-31", "2026-01-12"),
        ("2026-12-31", "2027-01-11"),
    ] {
        let first_working = date(first_working);
        for day in date(start)
            .iter_days()
            .take_while(|&day| day < first_working)
        {
            assert_eq!(FederalCalendar.is_working_day(day), Some(false), "{day}");
        }
        assert_eq!(FederalCalendar.is_working_day(first_working), Some(true));
    }
}

#[test]
fn covid_decrees_alone_do_not_roll_deadlines_forward() {
    for (start, end) in [
        ("2020-03-30", "2020-04-30"),
        ("2020-05-06", "2020-05-08"),
        ("2021-05-04", "2021-05-07"),
        ("2021-10-30", "2021-11-07"),
    ] {
        let end = date(end);
        for day in date(start).iter_days().take_while(|&day| day <= end) {
            let expected = !matches!(day.weekday(), Weekday::Sat | Weekday::Sun)
                && day != date("2021-11-04")
                && day != date("2021-11-05");
            assert_eq!(FederalCalendar.is_working_day(day), Some(expected), "{day}");
        }
    }
}

#[test]
fn parade_and_vote_dates_require_a_case_specific_decision() {
    for day in [date("2020-06-24"), date("2020-07-01")] {
        assert_eq!(FederalCalendar.is_working_day(day), None);
        assert_eq!(
            FederalCalendar.is_working_day(day.pred_opt().unwrap()),
            Some(true)
        );
        assert_eq!(
            FederalCalendar.is_working_day(day.succ_opt().unwrap()),
            Some(true)
        );
        let procurement = CalendarOverrides::new(FederalCalendar, "Закупка").with_day(day, false);
        assert_eq!(procurement.is_working_day(day), Some(false));
    }
}

#[test]
fn overrides_and_availability_are_explicit() {
    let monday = date("2025-03-03");
    let saturday = date("2025-03-01");
    let unknown = date("2028-01-01");
    let calendar = CalendarOverrides::new(FederalCalendar, "Регион")
        .with_day(monday, true)
        .with_day(monday, false)
        .with_day(saturday, true)
        .with_day(unknown, false);
    assert_eq!(calendar.name(), "Регион");
    assert_eq!(calendar.is_working_day(monday), Some(false));
    assert_eq!(calendar.is_working_day(saturday), Some(true));
    assert_eq!(calendar.is_working_day(date("2025-03-04")), Some(true));
    assert_eq!(calendar.is_working_day(date("2013-12-31")), None);
    assert_eq!(calendar.is_working_day(unknown), Some(false));
    assert_eq!(FederalCalendar.is_working_day(unknown), None);
}

#[test]
fn simplified_calendars_are_explicit() {
    let saturday = date("2025-11-01");
    assert_eq!(AllDays.is_working_day(saturday), Some(true));
    assert_eq!(Weekdays.is_working_day(saturday), Some(false));
    assert_eq!(Weekdays.is_working_day(date("2025-11-03")), Some(true));
}
