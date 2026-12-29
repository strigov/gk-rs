//! Исковая давность, ст. 195–208. Один запрос относится к одному требованию.
//!
//! ```
//! use gk_part_1::chapter12::{Request, Start, Status};
//! use legal_core::Outcome;
//!
//! let case = Request::new("2026-03-03".parse()?, Start::Fixed { due_on: "2023-03-02".parse()? });
//! let report = case.evaluate();
//! let Outcome::Resolved(answer) = report.outcome else { panic!("{report}") };
//! assert_eq!(answer.status, Status::Expired);
//! # Ok::<(), chrono::ParseError>(())
//! ```
mod effects;
mod model;
mod timeline;

pub use model::*;

use crate::chapter11::{Period, Rollover};
use chrono::{Months, NaiveDate as Date};
use legal_core::{Fact, Issue, IssueKind, Provision, Report, RuleSet, Trace};
use legal_time::WorkCalendar;
use std::num::NonZeroU32;

pub const RULES: RuleSet = RuleSet {
    title: "ГК РФ, часть первая, гл. 12 (№ 51-ФЗ)",
    edition: crate::chapter11::RULES.edition,
    source: "https://www.consultant.ru/document/cons_doc_LAW_5142/fd17bb3646b48877d28f1a445a17f12818031c9d/",
    version: env!("CARGO_PKG_VERSION"),
};

const fn art(n: u16) -> Provision {
    Provision::article(n)
}

fn invalid(rule: Provision, code: &'static str, message: impl Into<String>) -> Issue {
    Issue::new(IssueKind::InvalidInput, rule, code, message)
}

fn assess(rule: Provision, code: &'static str, message: impl Into<String>) -> Issue {
    Issue::new(IssueKind::NeedsAssessment, rule, code, message)
}

fn range(rule: Provision) -> Issue {
    invalid(
        rule,
        "date_out_of_range",
        "Дата вне поддерживаемого диапазона.",
    )
}

fn known<T: Copy>(
    fact: &Fact<T>,
    rule: Provision,
    code: &'static str,
    message: &str,
) -> Result<T, Issue> {
    match fact {
        Fact::Known(value) => Ok(*value),
        Fact::Unknown => Err(Issue::new(IssueKind::MissingFacts, rule, code, message)),
        Fact::Disputed => Err(assess(
            rule,
            code,
            format!("Обстоятельство оспаривается. {message}"),
        )),
    }
}

fn check_period(period: Period, rule: Provision) -> Result<(), Issue> {
    if matches!(period, Period::Hours { .. } | Period::Quarters { .. }) {
        return Err(assess(
            rule,
            "special_units",
            "Расчёт давности ведётся по датам. Для часов и календарных кварталов нужно отдельно установить порядок исчисления.",
        ));
    }
    Ok(())
}

struct Origin {
    anchor: Option<Date>,
    ceiling: Option<Date>,
    demand: bool,
}

impl Start {
    fn resolve(&self, cap: Cap, as_of: Date, trace: &mut Trace) -> Result<Origin, Issue> {
        let rule = art(200);
        let demand = matches!(self, Self::Demand { .. } | Self::AwaitingDemand { .. });
        let (anchor, base) = match *self {
            Self::Knowledge {
                violation_on,
                ref violation_known,
                ref defendant_known,
            } => {
                let point = rule.point(1);
                trace.apply(point, format!("Право нарушено {violation_on}. Проверяем осведомлённость о нарушении и надлежащем ответчике."));
                let violation = known(
                    violation_known,
                    point,
                    "violation_known",
                    "Нужна дата, когда истец узнал или должен был узнать о нарушении.",
                )?;
                let defendant = known(
                    defendant_known,
                    point,
                    "defendant_known",
                    "Нужна дата, когда истец узнал или должен был узнать о надлежащем ответчике.",
                )?;
                if violation < violation_on || violation.max(defendant) > as_of {
                    return Err(invalid(
                        point,
                        "knowledge_dates",
                        "Знание о нарушении не может предшествовать нарушению. Обе даты знания должны быть установлены на день оценки.",
                    ));
                }
                let later = violation.max(defendant);
                trace.apply(point, format!("О нарушении известно с {violation}, об ответчике — с {defendant}. Оба условия выполнены {later}."));
                (Some(later), violation_on)
            }
            Self::Fixed { due_on } => {
                trace.apply(
                    rule.point(2),
                    format!("Последний день исполнения — {due_on}. Считаем со следующего дня."),
                );
                (Some(due_on), due_on.succ_opt().ok_or_else(|| range(rule))?)
            }
            Self::Recourse { performed_on } => {
                if performed_on > as_of {
                    return Err(invalid(
                        rule.point(3),
                        "future_performance",
                        "Основное обязательство ещё не исполнено на дату оценки.",
                    ));
                }
                trace.apply(rule.point(3), format!("Основное обязательство исполнено {performed_on}. Эта дата определяет начало отсчёта по регрессу."));
                (Some(performed_on), performed_on)
            }
            Self::Demand {
                incurred_on,
                demanded_on,
                grace_until,
            } => {
                if demanded_on < incurred_on
                    || demanded_on > as_of
                    || grace_until.is_some_and(|d| d < demanded_on)
                {
                    return Err(invalid(
                        rule.point(2),
                        "demand_dates",
                        "Проверьте даты возникновения обязательства, предъявления требования и окончания срока исполнения.",
                    ));
                }
                let from = grace_until.unwrap_or(demanded_on);
                trace.apply(rule.point(2), format!("Обязательство возникло {incurred_on}, требование предъявлено {demanded_on}. С учётом времени на исполнение опорная дата — {from}."));
                (Some(from), incurred_on)
            }
            Self::AwaitingDemand { incurred_on } => {
                if incurred_on > as_of {
                    return Err(invalid(
                        rule.point(2),
                        "future_obligation",
                        "Дата возникновения обязательства позже даты оценки.",
                    ));
                }
                trace.apply(rule.point(2), format!("Обязательство возникло {incurred_on}. Требование ещё не предъявлено, проверяем десятилетний предел."));
                (None, incurred_on)
            }
        };
        let ceiling_rule = if demand {
            rule.point(2)
        } else {
            art(196).point(2)
        };
        if base < Date::from_ymd_opt(2013, 9, 1).unwrap() {
            return Err(assess(
                ceiling_rule,
                "transitional_law",
                "Для отношений до 01.09.2013 проверьте переходные правила по п. 27 постановления Пленума ВС РФ № 43.",
            ));
        }
        let ceiling = match cap {
            Cap::Standard => {
                let end = base
                    .checked_add_months(Months::new(120))
                    .ok_or_else(|| range(ceiling_rule))?;
                trace.apply(
                    ceiling_rule,
                    format!("Объективный предел до переноса — {base} + 10 лет = {end}."),
                );
                Some(end)
            }
            _ if demand => {
                return Err(assess(
                    ceiling_rule,
                    "demand_exception",
                    "Исключение из п. 2 ст. 196 требует отдельной проверки для предела по обязательству до востребования.",
                ));
            }
            _ => {
                let law = if cap == Cap::CounterTerrorism {
                    "№ 35-ФЗ"
                } else {
                    "№ 327-ФЗ"
                };
                trace.apply(ceiling_rule, format!("По заданной квалификации действует исключение по закону {law}. Общий десятилетний предел не применяем."));
                None
            }
        };
        Ok(Origin {
            anchor,
            ceiling,
            demand,
        })
    }
}

impl Request {
    pub fn evaluate(&self) -> Report<Assessment> {
        self.evaluate_with(self.calendar.provider())
    }

    pub fn evaluate_with(&self, calendar: &dyn WorkCalendar) -> Report<Assessment> {
        Report::evaluate(RULES, |trace| {
            trace.apply(
                art(195),
                format!("Проверяем срок защиты одного требования на {}.", self.as_of),
            );
            let mut answer = Assessment::new(self.as_of);
            if self.claim.classify(&mut answer, trace)? {
                if !self.events.is_empty() {
                    return Err(assess(
                        art(195),
                        "events_without_clock",
                        "Для этой квалификации самостоятельный расчёт не требуется. Проверьте принадлежность событий требованию.",
                    ));
                }
                if answer.status == Status::Expired {
                    self.consequences(&mut answer, false, trace)?;
                }
                return Ok(answer);
            }
            let period = self.period(trace)?;
            let origin = self
                .start
                .as_ref()
                .ok_or_else(|| {
                    Issue::new(
                        IssueKind::MissingFacts,
                        art(200),
                        "start",
                        "Нужно установить основание и дату начала срока.",
                    )
                })?
                .resolve(self.cap, self.as_of, trace)?;
            let objective_expired = self.timeline(origin, period, calendar, &mut answer, trace)?;
            self.consequences(&mut answer, objective_expired, trace)?;
            Ok(answer)
        })
    }

    fn period(&self, trace: &mut Trace) -> Result<Period, Issue> {
        if self.agreed_period.is_some() {
            trace.apply(art(198), "Согласованное сторонами изменение давности не учитываем. Применяем установленный законом порядок.");
        }
        if let Some(special) = &self.special {
            if special.law.trim().is_empty() {
                return Err(Issue::new(
                    IssueKind::MissingFacts,
                    art(197).point(1),
                    "special_law",
                    "Укажите закон и норму, установившую специальный срок.",
                ));
            }
            check_period(special.period, art(197).point(1))?;
            trace.apply(
                art(197).point(1),
                format!("Специальный срок задан по норме «{}».", special.law),
            );
            trace.apply(art(197).point(2), "Применяем общие правила, поскольку для расчёта выбран стандартный порядок течения специального срока.");
            Ok(special.period)
        } else {
            trace.apply(art(196).point(1), "Общий срок исковой давности — три года.");
            Ok(Period::Years {
                count: NonZeroU32::new(3).unwrap(),
            })
        }
    }
}

fn last_day(day: Date, calendar: &dyn WorkCalendar, trace: &mut Trace) -> Result<Date, Issue> {
    Rollover::NextWorkingDay.adjust(day, calendar, trace)
}

// Сравниваем установленную продолжительность с полугодом до всех переносов
// и приостановлений. В ст. 202 и 205 у короткого срока учитываются все дни.
fn is_short(period: Period, first: Date) -> Result<bool, Issue> {
    let anchor = first.pred_opt().ok_or_else(|| range(art(202)))?;
    let half = anchor
        .checked_add_months(Months::new(6))
        .ok_or_else(|| range(art(202)))?;
    Ok(period.nominal_day(anchor, &mut Trace::default())? <= half)
}

fn final_window(start: Date, end: Date) -> Result<Date, Issue> {
    let six_months_ago = end
        .checked_sub_months(Months::new(6))
        .ok_or_else(|| range(art(202)))?;
    Ok(start.max(six_months_ago.succ_opt().ok_or_else(|| range(art(202)))?))
}
