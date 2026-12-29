//! Сроки уведомлений и заявлений, установленные в рабочих днях.

use super::RULES;
use crate::chapter11::Calendar;
use chrono::NaiveDate;
use legal_core::{Issue, IssueKind, Provision, Report, Trace};
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display};

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    /// [П. 1 ст. 60](https://www.consultant.ru/document/cons_doc_LAW_5142/aab20beee392e12d8566e0fbe969e2f06a2f1dac/).
    Reorganization,
    /// [П. 1 ст. 62](https://www.consultant.ru/document/cons_doc_LAW_5142/ff2f7d4cc1a782f822f41bd8d7fa3c8864e90b6f/).
    Liquidation,
    /// [Абз. 2 п. 4 ст. 339.1](https://www.consultant.ru/document/cons_doc_LAW_5142/3569fcadd040dd5b1461eb60a355e3936fb66f13/).
    Pledge,
    /// [Абз. 3 п. 1 ст. 123.20-8](https://www.consultant.ru/document/cons_doc_LAW_5142/d44159be5efb224ed7434299688da84bf1d0c384/).
    InheritanceFund,
}

impl Basis {
    fn rule(self) -> (Provision, &'static str) {
        match self {
            Self::Reorganization => (
                Provision::article(60).point(1),
                "Письменное уведомление регистрирующего органа о начале реорганизации. Дата принятия решения",
            ),
            Self::Liquidation => (
                Provision::article(62).point(1),
                "Письменное сообщение регистрирующему органу о ликвидации. Дата принятия решения",
            ),
            Self::Pledge => (
                Provision::numbered("339.1", "4").expect("п. 4 ст. 339.1"),
                "Уведомление об изменении залога или исключении сведений о нём при наличии записи в реестре уведомлений. Дата, когда залогодержатель узнал или должен был узнать об изменении или прекращении залога",
            ),
            Self::InheritanceFund => (
                Provision::numbered("123.20-8", "1").expect("п. 1 ст. 123.20-8"),
                "Направление нотариусом заявления о регистрации наследственного фонда. Годичный предел самой регистрации проверяется отдельно. Дата открытия наследственного дела",
            ),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct WorkingNotice {
    pub basis: Basis,
    /// Дата юридически значимого события, установленная по соответствующей норме.
    pub anchor: NaiveDate,
    #[serde(default)]
    pub calendar: Calendar,
    /// Обязанность возникла, применим общий порядок выбранной нормы и календарь.
    pub standard_case: bool,
}

#[derive(Debug, Serialize)]
pub struct WorkingResult {
    pub last_day: NaiveDate,
}

impl Display for WorkingResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Последний день для направления документа — {}.",
            self.last_day
        )
    }
}

impl WorkingNotice {
    pub fn evaluate(&self) -> Report<WorkingResult> {
        Report::evaluate(RULES, |trace| {
            let (rule, action) = self.basis.rule();
            if !self.standard_case {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    rule,
                    "special_period",
                    "Нужно проверить обязанность заявителя, применимый календарь и специальные правила.",
                ));
            }
            trace.apply(
                rule,
                format!(
                    "{action} — {}. На направление документа отведено три рабочих дня.",
                    self.anchor
                ),
            );
            let last_day = working_day(
                self.anchor,
                std::num::NonZeroU8::new(3).unwrap(),
                self.calendar,
                rule,
                trace,
            )?;
            Ok(WorkingResult { last_day })
        })
    }
}

/// Отсчёт от следующего дня. Используется для коротких сроков в рабочих
/// днях, включая банковские расчёты второй части.
pub fn working_day(
    anchor: NaiveDate,
    count: std::num::NonZeroU8,
    calendar: Calendar,
    rule: Provision,
    trace: &mut Trace,
) -> Result<NaiveDate, Issue> {
    let calendar = calendar.provider();
    let mut day = anchor;
    trace.apply(
        Provision::article(191),
        format!(
            "День события не включаем. Со следующего дня проверяем даты по календарю «{}».",
            calendar.name()
        ),
    );
    let mut counted = 0;
    while counted < count.get() {
        day = day.succ_opt().ok_or_else(|| {
            Issue::new(
                IssueKind::InvalidInput,
                rule,
                "date_out_of_range",
                "Расчёт выходит за пределы поддерживаемого диапазона дат.",
            )
        })?;
        match calendar.is_working_day(day) {
            Some(true) => {
                counted += 1;
                trace.apply(
                    rule,
                    format!("{day} — рабочий день № {counted} из {}.", count),
                );
            }
            Some(false) => trace.apply(rule, format!("{day} — нерабочий день, пропускаем.")),
            None => {
                return Err(Issue::new(
                    IssueKind::MissingFacts,
                    rule,
                    "calendar_day",
                    format!(
                        "Для продолжения расчёта нужен статус дня {day} по календарю «{}».",
                        calendar.name()
                    ),
                ));
            }
        }
    }
    Ok(day)
}

#[cfg(test)]
mod tests {
    use super::*;
    use legal_core::Outcome;

    fn notice(basis: Basis, anchor: &str) -> WorkingNotice {
        WorkingNotice {
            basis,
            anchor: anchor.parse().unwrap(),
            calendar: Calendar::Federal,
            standard_case: true,
        }
    }

    #[test]
    fn cites_each_basis_and_counts_working_saturday() {
        for (basis, article, point) in [
            (Basis::Reorganization, "60", "1"),
            (Basis::Liquidation, "62", "1"),
            (Basis::Pledge, "339.1", "4"),
            (Basis::InheritanceFund, "123.20-8", "1"),
        ] {
            let report = notice(basis, "2025-10-31").evaluate();
            assert_eq!(
                Some(report.steps[0].provision),
                Provision::numbered(article, point)
            );
            assert_eq!(report.steps[1].provision, Provision::article(191));
            // 1 ноября рабочая суббота, 2–4 ноября пропускаются.
            assert!(report.steps[2].explanation.contains("2025-11-01"));
            let Outcome::Resolved(result) = report.outcome else {
                panic!("{report}")
            };
            assert_eq!(result.last_day.to_string(), "2025-11-06");
        }
    }

    #[test]
    fn counts_only_working_days_across_new_year() {
        let request: WorkingNotice = serde_json::from_str(
            r#"{"basis":"reorganization","anchor":"2025-12-29","standard_case":true}"#,
        )
        .unwrap();
        let Outcome::Resolved(result) = request.evaluate().outcome else {
            panic!()
        };
        assert_eq!(result.last_day.to_string(), "2026-01-13");
    }

    #[test]
    fn stops_on_first_unknown_day_even_inside_period() {
        for (anchor, missing) in [("2027-12-29", "2028-01-01"), ("2020-06-22", "2020-06-24")] {
            let report = notice(Basis::Pledge, anchor).evaluate();
            let Outcome::Unresolved(issue) = report.outcome else {
                panic!("{report}")
            };
            assert_eq!(issue.kind, IssueKind::MissingFacts);
            assert!(issue.message.contains(missing));
        }
    }

    #[test]
    fn refuses_special_cases_and_date_overflow() {
        let mut request = notice(Basis::Liquidation, "2026-01-12");
        request.standard_case = false;
        let Outcome::Unresolved(issue) = request.evaluate().outcome else {
            panic!()
        };
        assert_eq!(issue.kind, IssueKind::NeedsAssessment);
        request.standard_case = true;
        request.anchor = NaiveDate::MAX;
        let Outcome::Unresolved(issue) = request.evaluate().outcome else {
            panic!()
        };
        assert_eq!(issue.kind, IssueKind::InvalidInput);
    }
}
