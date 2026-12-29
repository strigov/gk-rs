//! Рабочие дни для проверки последнего дня срока по ст. 193 ГК РФ.
//!
//! [FederalCalendar] учитывает федеральные праздники по
//! [ст. 112 ТК РФ](https://www.consultant.ru/document/cons_doc_LAW_34683/98ef2900507766e70ff29c0b9d8e2353ea80a1cf/)
//! и переносы при пятидневке с выходными в субботу и воскресенье.
//! Данные на 01.01.2014–31.12.2027 сверены с производственными календарями
//! и указанными в них постановлениями Правительства РФ.
//!
//! - [2014, от 28.05.2013 № 444](https://www.consultant.ru/law/ref/calendar/proizvodstvennye/2014/)
//! - [2015, от 27.08.2014 № 860](https://www.consultant.ru/law/ref/calendar/proizvodstvennye/2015/)
//! - [2016, от 24.09.2015 № 1017](https://www.consultant.ru/law/ref/calendar/proizvodstvennye/2016/)
//! - [2017, от 04.08.2016 № 756](https://www.consultant.ru/law/ref/calendar/proizvodstvennye/2017/)
//! - [2018, от 14.10.2017 № 1250](https://www.consultant.ru/law/ref/calendar/proizvodstvennye/2018/)
//! - [2019, от 01.10.2018 № 1163](https://www.consultant.ru/law/ref/calendar/proizvodstvennye/2019/)
//! - [2020, от 10.07.2019 № 875](https://www.consultant.ru/law/ref/calendar/proizvodstvennye/2020b/)
//! - [2021, от 10.10.2020 № 1648](https://www.consultant.ru/law/ref/calendar/proizvodstvennye/2021/)
//! - [2022, от 16.09.2021 № 1564](https://www.consultant.ru/law/ref/calendar/proizvodstvennye/2022/)
//! - [2023, от 29.08.2022 № 1505](https://www.consultant.ru/law/ref/calendar/proizvodstvennye/2023/)
//! - [2024, от 10.08.2023 № 1314](https://www.consultant.ru/law/ref/calendar/proizvodstvennye/2024b/)
//! - [2025, от 04.10.2024 № 1335](https://www.consultant.ru/law/ref/calendar/proizvodstvennye/2025/)
//! - [2026, от 24.09.2025 № 1466](https://www.consultant.ru/law/ref/calendar/proizvodstvennye/2026/)
//! - [2027, от 17.09.2026 № 1187](https://www.consultant.ru/law/ref/calendar/proizvodstvennye/2027/)
//!
//! # Особые дни 2020 и 2021 годов
//!
//! В будни, объявленные нерабочими из-за COVID-19, календарь возвращает
//! `Some(true)`. Само объявление такого дня не переносит окончание срока
//! исполнения обязательства или исковой давности. Обычные выходные,
//! праздники и переносы сохраняются. См. разъяснения Президиума ВС РФ в
//! [вопросе 5 Обзора № 1 от 21.04.2020](https://www.consultant.ru/document/cons_doc_LAW_350813/5653d326b0e929acb302fa162a12a95157740e19/),
//! [вопросе 1 Обзора № 2 от 30.04.2020](https://www.vsrf.ru/files/28881/)
//! и ответах от [28.04.2021](https://www.consultant.ru/document/cons_doc_LAW_383108/)
//! и [26.10.2021](https://www.consultant.ru/document/cons_doc_LAW_360897/).
//!
//! Для 24.06.2020 (парад) и 01.07.2020 (голосование) возвращается `None`.
//! Эти дни имели отдельные основания. В [примечании к расчёту по ст. 395 ГК РФ](https://calc.consultant.ru/395gk)
//! их не относят к выходным или праздникам по ст. 111–112 ТК РФ. Для ряда
//! сроков закупок [Минфин разъяснил перенос по ст. 193](https://www.consultant.ru/document/cons_doc_LAW_355406/).
//! Применимое к делу правило для этих дат и региональные исключения можно
//! задать через [CalendarOverrides]. Часы окончания операций в организации
//! по ст. 194 задаются отдельно.

#![forbid(unsafe_code)]

use chrono::{Datelike, NaiveDate, Weekday};
use std::collections::BTreeMap;

/// Календарь, применимый к конкретному обязательству.
pub trait WorkCalendar {
    /// Возвращает `None`, если статус дня неизвестен.
    fn is_working_day(&self, date: NaiveDate) -> Option<bool>;

    /// Название для пояснения расчёта.
    fn name(&self) -> &str;
}

/// Федеральная пятидневка РФ для ст. 193 в 2014–2027 годах.
/// Вне этих лет, 24 июня и 1 июля 2020 года возвращает `None`.
#[derive(Debug, Clone, Copy, Default)]
pub struct FederalCalendar;

impl WorkCalendar for FederalCalendar {
    fn is_working_day(&self, date: NaiveDate) -> Option<bool> {
        let day = (date.month(), date.day());
        // Включены переносы по постановлениям и автоматические переносы
        // при совпадении праздника с выходным по ч. 2 ст. 112 ТК РФ.
        let (working_saturdays, extra_days_off): (&[_], &[_]) = match date.year() {
            // В 2014 году выходной с 24 февраля перенесён на 3 ноября.
            2014 => (&[], &[(3, 10), (5, 2), (6, 13), (11, 3)]),
            2015 => (&[], &[(1, 9), (3, 9), (5, 4), (5, 11)]),
            2016 => (&[(2, 20)], &[(2, 22), (3, 7), (5, 2), (5, 3), (6, 13)]),
            2017 | 2023 => (&[], &[(2, 24), (5, 8), (11, 6)]),
            2018 => (
                &[(4, 28), (6, 9), (12, 29)],
                &[(3, 9), (4, 30), (5, 2), (6, 11), (11, 5), (12, 31)],
            ),
            2019 => (&[], &[(5, 2), (5, 3), (5, 10)]),
            2020 if matches!(day, (6, 24) | (7, 1)) => return None,
            2020 => (&[], &[(2, 24), (3, 9), (5, 4), (5, 5), (5, 11)]),
            2021 | 2027 => (
                &[(2, 20)],
                &[(2, 22), (5, 3), (5, 10), (6, 14), (11, 5), (12, 31)],
            ),
            2022 => (&[(3, 5)], &[(3, 7), (5, 2), (5, 3), (5, 10), (6, 13)]),
            2024 => (
                &[(4, 27), (11, 2), (12, 28)],
                &[(4, 29), (4, 30), (5, 10), (12, 30), (12, 31)],
            ),
            2025 => (&[(11, 1)], &[(5, 2), (5, 8), (6, 13), (11, 3), (12, 31)]),
            2026 => (&[], &[(1, 9), (3, 9), (5, 11), (12, 31)]),
            _ => return None,
        };

        let holiday = matches!(
            day,
            (1, 1..=8) | (2, 23) | (3, 8) | (5, 1 | 9) | (6, 12) | (11, 4)
        );
        if holiday || extra_days_off.contains(&day) {
            return Some(false);
        }
        Some(working_saturdays.contains(&day) || is_weekday(date))
    }

    fn name(&self) -> &str {
        "РФ, федеральная пятидневка для ст. 193, 2014–2027"
    }
}

fn is_weekday(date: NaiveDate) -> bool {
    !matches!(date.weekday(), Weekday::Sat | Weekday::Sun)
}

/// Упрощённый календарь для тестов без праздников и переносов.
#[derive(Debug, Clone, Copy, Default)]
pub struct Weekdays;

impl WorkCalendar for Weekdays {
    fn is_working_day(&self, date: NaiveDate) -> Option<bool> {
        Some(is_weekday(date))
    }

    fn name(&self) -> &str {
        "Пн–Пт без учёта праздников и переносов"
    }
}

/// Каждый календарный день считается рабочим.
#[derive(Debug, Clone, Copy, Default)]
pub struct AllDays;

impl WorkCalendar for AllDays {
    fn is_working_day(&self, _: NaiveDate) -> Option<bool> {
        Some(true)
    }

    fn name(&self) -> &str {
        "Все дни рабочие"
    }
}

/// Календарь с явно установленным статусом отдельных дней.
///
/// ```
/// use chrono::NaiveDate;
/// use legal_time::{CalendarOverrides, FederalCalendar, WorkCalendar};
///
/// let date = NaiveDate::from_ymd_opt(2025, 3, 3).unwrap();
/// let local = CalendarOverrides::new(FederalCalendar, "Региональный календарь")
///     .with_day(date, false);
/// assert_eq!(local.is_working_day(date), Some(false));
/// ```
#[derive(Debug, Clone)]
pub struct CalendarOverrides<C> {
    base: C,
    name: String,
    overrides: BTreeMap<NaiveDate, bool>,
}

impl<C: WorkCalendar> CalendarOverrides<C> {
    pub fn new(base: C, name: impl Into<String>) -> Self {
        Self {
            base,
            name: name.into(),
            overrides: BTreeMap::new(),
        }
    }

    /// При повторном указании даты действует последнее значение.
    #[must_use]
    pub fn with_day(mut self, date: NaiveDate, working: bool) -> Self {
        self.overrides.insert(date, working);
        self
    }
}

impl<C: WorkCalendar> WorkCalendar for CalendarOverrides<C> {
    fn is_working_day(&self, date: NaiveDate) -> Option<bool> {
        self.overrides
            .get(&date)
            .copied()
            .or_else(|| self.base.is_working_day(date))
    }

    fn name(&self) -> &str {
        &self.name
    }
}
