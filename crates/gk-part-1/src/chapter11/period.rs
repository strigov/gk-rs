use chrono::{Datelike, Days, Months, NaiveDate, NaiveTime, TimeDelta};
use legal_core::{Issue, IssueKind, Provision, Trace};

use super::{
    ART_190, ART_191, ART_192, HourStart, Nominal, PartialQuarter, Period, out_of_range, tomorrow,
};

impl Period {
    pub(super) fn compute(self, anchor: NaiveDate, trace: &mut Trace) -> Result<Nominal, Issue> {
        if let Self::Hours { count, start } = self {
            return hours(anchor, count.get(), start, trace);
        }
        let first = tomorrow(anchor, ART_191)?;
        trace.apply(
            ART_191,
            format!(
                "День {anchor} в период не входит. По общему правилу отсчёт начинается {first}."
            ),
        );

        // Первый день уже входит в срок. Сдвигаем опорную дату, а не первый день.
        let day = match self {
            Self::Days { count } => days(anchor, count.get().into(), ART_191, trace)?,
            Self::Weeks { count } => {
                let rule = ART_192.point(4);
                let total = u64::from(count.get()) * 7;
                let end = days(anchor, total, rule, trace)?;
                trace.apply(rule, format!("За {count} нед. прошло {total} дней. День недели совпадает с днём недели {anchor}."));
                end
            }
            Self::HalfMonth {} => {
                let rule = ART_192.point(3);
                trace.apply(rule, "Полмесяца составляет 15 дней.");
                days(anchor, 15, rule, trace)?
            }
            Self::Months { count } => months(anchor, count.get(), trace)?,
            Self::HalfYear {} => {
                trace.apply(ART_192.point(1), "Полгода считаем как шесть месяцев.");
                months(anchor, 6, trace)?
            }
            Self::Years { count } => {
                let rule = ART_192.point(1);
                let offset = count
                    .get()
                    .checked_mul(12)
                    .ok_or_else(|| out_of_range(rule))?;
                let end = shift_months(anchor, offset, rule)?;
                if end.day() == anchor.day() {
                    trace.apply(rule, format!("{anchor} + {count} г. = {end}. В последнем году сохраняем месяц и число."));
                } else {
                    trace.interpret(rule, format!("{anchor} + {count} г. В {} году нет 29 февраля. По аналогии с п. 3 ст. 192 берём последний день февраля — {end}.", end.year()));
                }
                end
            }
            Self::Quarters { count, partial } => {
                return quarters(first, count.get(), partial, trace);
            }
            Self::Hours { .. } => unreachable!("часы обработаны до расчёта календарных периодов"),
        };
        Ok(Nominal {
            start: Some(first.and_time(NaiveTime::MIN)),
            day,
            time: None,
        })
    }
}

fn days(
    anchor: NaiveDate,
    count: u64,
    rule: Provision,
    trace: &mut Trace,
) -> Result<NaiveDate, Issue> {
    let end = anchor
        .checked_add_days(Days::new(count))
        .ok_or_else(|| out_of_range(rule))?;
    trace.apply(
        rule,
        format!("{anchor} + {count} календ. дн. = {end}. Выходные внутри периода учитываются."),
    );
    Ok(end)
}

fn shift_months(date: NaiveDate, count: u32, rule: Provision) -> Result<NaiveDate, Issue> {
    date.checked_add_months(Months::new(count))
        .ok_or_else(|| out_of_range(rule))
}

fn months(anchor: NaiveDate, count: u32, trace: &mut Trace) -> Result<NaiveDate, Issue> {
    let rule = ART_192.point(3);
    // Сдвиг выполняем один раз, иначе 31 января + 2 месяца превратится в 28 марта.
    let end = shift_months(anchor, count, rule)?;
    let why = if anchor.day() == end.day() {
        "Число исходной даты сохраняется.".to_owned()
    } else {
        format!(
            "В месяце {} нет числа {}. Берём последний день месяца.",
            end.format("%Y-%m"),
            anchor.day()
        )
    };
    trace.apply(rule, format!("{anchor} + {count} мес. = {end}. {why}"));
    Ok(end)
}

fn quarters(
    first: NaiveDate,
    count: u32,
    partial: Option<PartialQuarter>,
    trace: &mut Trace,
) -> Result<Nominal, Issue> {
    let rule = ART_192.point(2);
    let index = first.month0() / 3;
    let mut base = NaiveDate::from_ymd_opt(first.year(), index * 3 + 1, 1)
        .ok_or_else(|| out_of_range(rule))?;
    trace.apply(
        rule,
        format!(
            "Кварталы считаются с начала года по три месяца. Квартал № {} начинается {base}.",
            index + 1
        ),
    );
    let mut start = first;
    if first != base {
        match partial {
            None => {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    rule,
                    "partial_quarter",
                    format!(
                        "{first} находится внутри квартала. Уточните, включать ли неполный квартал или считать со следующего полного."
                    ),
                ));
            }
            Some(PartialQuarter::Include) => {
                trace.interpret(rule, format!("По заданному условию часть квартала с {first} засчитывается за первый квартал."));
            }
            Some(PartialQuarter::NextFull) => {
                base = shift_months(base, 3, rule)?;
                start = base;
                trace.interpret(
                    rule,
                    format!("По заданному условию считаем полные кварталы начиная с {base}."),
                );
            }
        }
    }
    let offset = count.checked_mul(3).ok_or_else(|| out_of_range(rule))?;
    let next = shift_months(base, offset, rule)?;
    let day = next.pred_opt().ok_or_else(|| out_of_range(rule))?;
    trace.apply(rule, format!("После {count} кв. следующий квартал начинается {next}. Последний день расчётного квартала — {day}."));
    Ok(Nominal {
        start: Some(start.and_time(NaiveTime::MIN)),
        day,
        time: None,
    })
}

fn hours(
    anchor: NaiveDate,
    count: u32,
    start: Option<HourStart>,
    trace: &mut Trace,
) -> Result<Nominal, Issue> {
    let start = match start {
        Some(HourStart::NextDay) => {
            let first = tomorrow(anchor, ART_191)?.and_time(NaiveTime::MIN);
            trace.interpret(
                ART_191,
                format!("Для часов выбрано начало следующего дня после {anchor} — {first}."),
            );
            first
        }
        Some(HourStart::At(time)) => {
            super::validate_time(time, ART_191)?;
            let first = anchor.and_time(time);
            trace.interpret(
                ART_191,
                format!("По заданному условию часы считаются с точного момента {first}."),
            );
            first
        }
        None => {
            return Err(Issue::new(
                IssueKind::NeedsAssessment,
                ART_191,
                "hour_start",
                format!(
                    "Для {count} ч. от {anchor} выберите отсчёт с начала следующего дня или укажите точное время начала."
                ),
            ));
        }
    };
    let end = start
        .checked_add_signed(TimeDelta::hours(count.into()))
        .ok_or_else(|| out_of_range(ART_190))?;
    trace.apply(ART_190, format!("{start} + {count} ч. = {end}."));
    // 00:00 уже относится к следующему дню. Ст. 193 проверяет последний день самого срока.
    let (day, time) = if end.time() == NaiveTime::MIN {
        let day = end.date().pred_opt().ok_or_else(|| out_of_range(ART_190))?;
        trace.interpret(ART_190, format!("Полночь {end} — это 24:00 дня {day}."));
        (day, None)
    } else {
        (end.date(), Some(end.time()))
    };
    Ok(Nominal {
        start: Some(start),
        day,
        time,
    })
}
