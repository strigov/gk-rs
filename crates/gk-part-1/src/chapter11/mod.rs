//! Глава 11 ГК РФ. Исчисление сроков (ст. 190–194).
//!
//! Расчёт не использует системное время. В отчёт попадают и промежуточные
//! даты, и выводы, для которых пришлось выбрать толкование.
//!
//! ```
//! use gk_part_1::chapter11::{Request, Source, Term};
//! use legal_core::Outcome;
//!
//! let request = Request::new(Source::Law, Term::Date { date: "2025-03-02".parse()? });
//! let report = request.evaluate();
//! let Outcome::Resolved(deadline) = report.outcome else { panic!("{report}") };
//! assert_eq!(deadline.last_day.to_string(), "2025-03-03");
//! # Ok::<(), chrono::ParseError>(())
//! ```

mod action;
mod model;
mod period;

pub use model::*;

use chrono::{NaiveDate, NaiveDateTime, NaiveTime, Timelike};
use legal_core::{Fact, Issue, IssueKind, Provision, Report, RuleSet, Trace};
use legal_time::{AllDays, FederalCalendar, Weekdays, WorkCalendar};

pub const RULES: RuleSet = RuleSet {
    title: "ГК РФ, часть первая, гл. 11 (№ 51-ФЗ)",
    edition: "ред. от 10.06.2026, с изм. от 22.10.2026",
    source: "https://www.consultant.ru/document/cons_doc_LAW_5142/3ef9371734d1d29dcbeb14020ae4642be4172846/",
    version: env!("CARGO_PKG_VERSION"),
};

const ART_190: Provision = Provision::article(190);
const ART_191: Provision = Provision::article(191);
const ART_192: Provision = Provision::article(192);
const ART_193: Provision = Provision::article(193);
const ART_194: Provision = Provision::article(194);

/// Последний день до переноса. Только часовой срок может закончиться внутри дня.
struct Nominal {
    start: Option<NaiveDateTime>,
    day: NaiveDate,
    time: Option<NaiveTime>,
}

impl Calendar {
    pub(crate) fn provider(self) -> &'static dyn WorkCalendar {
        match self {
            Calendar::Federal => &FederalCalendar,
            Calendar::Weekdays => &Weekdays,
            Calendar::AllDays => &AllDays,
        }
    }
}

impl Period {
    /// Номинальная дата до проверки рабочего дня. Нужна также для гл. 12,
    /// где между отсчётом периода и переносом могут возникнуть новые события.
    pub(crate) fn nominal_day(
        self,
        anchor: NaiveDate,
        trace: &mut Trace,
    ) -> Result<NaiveDate, Issue> {
        Ok(self.compute(anchor, trace)?.day)
    }
}

impl Request {
    pub fn evaluate(&self) -> Report<Deadline> {
        self.evaluate_with(self.calendar.provider())
    }

    /// Календарь из аргумента заменяет выбор в поле calendar.
    pub fn evaluate_with(&self, calendar: &dyn WorkCalendar) -> Report<Deadline> {
        Report::evaluate(RULES, |trace| {
            trace.apply(ART_190, format!("{}.", self.source));
            let nominal = self.term.nominal(trace)?;
            let last_day = self.rollover.adjust(nominal.day, calendar, trace)?;
            self.action.finish(nominal, last_day, trace)
        })
    }
}

impl Term {
    fn nominal(&self, trace: &mut Trace) -> Result<Nominal, Issue> {
        let day = match self {
            Self::Date { date } => {
                trace.apply(
                    ART_190,
                    format!("Задана календарная дата {date}. Отсчёт периода не требуется."),
                );
                *date
            }
            Self::Event { event, inevitable } => {
                trace.apply(
                    ART_190,
                    format!(
                        "Срок определён событием «{}». Проверяем его неизбежность.",
                        event.name
                    ),
                );
                match inevitable {
                    Fact::Known(true) => {
                        trace.apply(ART_190, "Неизбежность наступления события установлена.")
                    }
                    Fact::Known(false) => {
                        return Err(Issue::new(
                            IssueKind::NotApplicable,
                            ART_190,
                            "contingent_event",
                            "Событие может не наступить. Оно не определяет самостоятельный срок по ст. 190. Требуется отдельная квалификация условия.",
                        ));
                    }
                    Fact::Unknown | Fact::Disputed => {
                        return Err(Issue::new(
                            IssueKind::NeedsAssessment,
                            ART_190,
                            "inevitability",
                            "Нужно установить, должно ли событие неизбежно наступить.",
                        ));
                    }
                }
                event.date(ART_190, trace)?
            }
            Self::Period { from, period } => {
                trace.apply(ART_190, "Срок задан периодом времени.");
                let anchor = match from {
                    Anchor::Date { date } => *date,
                    Anchor::Event { event } => event.date(ART_191, trace)?,
                };
                return period.compute(anchor, trace);
            }
        };
        Ok(Nominal {
            start: None,
            day,
            time: None,
        })
    }
}

impl Event {
    fn date(&self, rule: Provision, trace: &mut Trace) -> Result<NaiveDate, Issue> {
        if self.name.trim().is_empty() {
            return Err(Issue::new(
                IssueKind::InvalidInput,
                rule,
                "event_name",
                "Укажите событие.",
            ));
        }
        let name = &self.name;
        match self.occurred_on {
            Fact::Known(date) => {
                trace.apply(rule, format!("Событие «{name}» наступило {date}."));
                Ok(date)
            }
            Fact::Unknown => Err(Issue::new(
                IssueKind::MissingFacts,
                rule,
                "event_date",
                format!("Нужна дата наступления события «{name}»."),
            )),
            Fact::Disputed => Err(Issue::new(
                IssueKind::NeedsAssessment,
                rule,
                "disputed_date",
                format!("Дата события «{name}» оспаривается. Нужно оценить доказательства."),
            )),
        }
    }
}

impl Rollover {
    pub(crate) fn adjust(
        &self,
        day: NaiveDate,
        calendar: &dyn WorkCalendar,
        trace: &mut Trace,
    ) -> Result<NaiveDate, Issue> {
        if let Self::Fixed(reason) = self {
            if reason.trim().is_empty() {
                return Err(Issue::new(
                    IssueKind::MissingFacts,
                    ART_193,
                    "fixed_reason",
                    "Укажите основание для исполнения строго в установленный день.",
                ));
            }
            trace.interpret(
                ART_193,
                format!("Сохраняем {day} без переноса по указанному основанию «{reason}»."),
            );
            return Ok(day);
        }

        trace.apply(
            ART_193,
            format!(
                "Проверяем последний день {day} по календарю «{}».",
                calendar.name()
            ),
        );
        let mut candidate = day;
        // Предохранитель для внешнего календаря, который может не иметь рабочих дней.
        for _ in 0..=366 {
            match calendar.is_working_day(candidate) {
                Some(true) => {
                    let explanation = if day == candidate {
                        format!("{day} — рабочий день. Переноса нет.")
                    } else {
                        let skipped = (candidate - day).num_days();
                        format!(
                            "Нерабочих дней подряд с {day} — {skipped}. Первый следующий рабочий день — {candidate}."
                        )
                    };
                    trace.apply(ART_193, explanation);
                    return Ok(candidate);
                }
                Some(false) => candidate = tomorrow(candidate, ART_193)?,
                None => {
                    return Err(Issue::new(
                        IssueKind::MissingFacts,
                        ART_193,
                        "calendar_day",
                        format!(
                            "У календаря «{}» нет данных за {candidate}. Для переноса нужен статус этого дня.",
                            calendar.name()
                        ),
                    ));
                }
            }
        }
        Err(Issue::new(
            IssueKind::MissingFacts,
            ART_193,
            "calendar_limit",
            format!(
                "Календарь не содержит рабочего дня в течение 367 дней с {day}. Проверьте его данные."
            ),
        ))
    }
}

fn tomorrow(date: NaiveDate, rule: Provision) -> Result<NaiveDate, Issue> {
    date.succ_opt().ok_or_else(|| out_of_range(rule))
}

// Chrono допускает секунду 60. В локальной шкале без часового пояса
// её нельзя проверить и корректно прибавить к ней часы.
fn validate_time(time: NaiveTime, rule: Provision) -> Result<(), Issue> {
    if time.nanosecond() >= 1_000_000_000 {
        return Err(Issue::new(
            IssueKind::InvalidInput,
            rule,
            "leap_second",
            format!("Значение {time} содержит дополнительную секунду. Нужны секунды от 00 до 59."),
        ));
    }
    Ok(())
}

fn out_of_range(rule: Provision) -> Issue {
    Issue::new(
        IssueKind::InvalidInput,
        rule,
        "date_out_of_range",
        "Результат выходит за пределы поддерживаемого диапазона дат.",
    )
}
