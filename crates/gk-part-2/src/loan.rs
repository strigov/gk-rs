//! Обычный рублёвый заём с единовременным возвратом неизменного основного долга.
//! Суммы начислений за весь период считаются до вычета любых уже внесённых платежей.
//! Дата возврата и допустимость досрочного исполнения устанавливаются отдельно.

use super::RULES;
use chrono::{Datelike, NaiveDate as Date};
use gk_part_1::{
    chapter11::{Action, Anchor, Calendar, Deadline, Period, Request, Source, Term},
    part1::money::{Interest, Rate},
};
use legal_core::{Issue, IssueKind, Provision, Report, Trace};
use serde::{Deserialize, Serialize};
use std::{
    fmt::{self, Display},
    num::NonZeroU32,
};

const INTEREST: Provision = Provision::article(809);
const RETURN: Provision = Provision::article(810);
const DELAY: Provision = Provision::article(811).point(1);

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Due {
    /// Последний день возврата по договору, до применения ст. 193.
    Fixed(Date),
    /// Дата предъявления требования по займу с тридцатидневным сроком возврата.
    DemandedOn(Date),
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Terms {
    /// Беспроцентность установлена по договору или закону.
    InterestFree,
    /// Годовая договорная ставка. Одна сотая процента соответствует одному пункту.
    FixedBasisPoints(NonZeroU32),
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Loan {
    /// Подтверждены применимость общих правил, законность ставки и срока,
    /// допустимость возврата в указанную дату и общий режим ст. 395 при просрочке.
    pub standard_case: bool,
    pub principal_kopecks: u64,
    pub issued_on: Date,
    pub due: Due,
    pub terms: Terms,
    pub returned_on: Date,
    #[serde(default)]
    pub calendar: Calendar,
    /// Интервалы ключевой ставки на все дни просрочки, включая день возврата.
    #[serde(default)]
    pub rates: Vec<Rate>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct LoanResult {
    pub nominal_due_on: Date,
    pub due_on: Date,
    pub use_days: u64,
    pub overdue_days: u64,
    pub use_interest_kopecks: u64,
    pub overdue_interest_kopecks: u64,
    pub total_kopecks: u64,
}

impl Display for LoanResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Срок возврата — {}. За пользование займом в течение {} дн. начислено {} коп., за просрочку {} дн. — {} коп. Основной долг с начислениями до вычета платежей — {} коп.",
            self.due_on,
            self.use_days,
            self.use_interest_kopecks,
            self.overdue_days,
            self.overdue_interest_kopecks,
            self.total_kopecks
        )
    }
}

impl Loan {
    pub fn evaluate(&self) -> Report<LoanResult> {
        Report::evaluate(RULES, |trace| self.calculate(trace))
    }

    fn deadline(&self, trace: &mut Trace) -> Result<Deadline, Issue> {
        let (anchor, source, term) = match self.due {
            Due::Fixed(date) => {
                trace.apply(
                    RETURN.point(1),
                    format!("Срок возврата по договору — {date}."),
                );
                (date, Source::Transaction, Term::Date { date })
            }
            Due::DemandedOn(date) => {
                trace.apply(
                    RETURN.point(1),
                    format!("Требование предъявлено {date}. Действует срок возврата 30 дней."),
                );
                (
                    date,
                    Source::Law,
                    Term::Period {
                        from: Anchor::Date { date },
                        period: Period::Days {
                            count: NonZeroU32::new(30).unwrap(),
                        },
                    },
                )
            }
        };
        if anchor < self.issued_on || matches!(self.due,Due::DemandedOn(d) if d>self.returned_on) {
            return Err(Issue::new(
                IssueKind::InvalidInput,
                RETURN.point(1),
                "loan_dates",
                "Срок не может предшествовать выдаче. Требование должно попасть в период займа.",
            ));
        }
        let mut request = Request::new(source, term);
        request.action = Action::DateOnly {};
        request.calendar = self.calendar;
        trace.include(request.evaluate())
    }

    fn calculate(&self, trace: &mut Trace) -> Result<LoanResult, Issue> {
        if !self.standard_case {
            return Err(Issue::new(
                IssueKind::NeedsAssessment,
                RETURN.point(1),
                "loan_scope",
                "Уточните условия займа, законность возврата, порядок начисления процентов и наличие специальных правил.",
            ));
        }
        if self.principal_kopecks == 0 || self.returned_on < self.issued_on {
            return Err(Issue::new(
                IssueKind::InvalidInput,
                Provision::article(807).point(1),
                "loan_input",
                "Нужны положительная сумма займа и возврат не раньше выдачи.",
            ));
        }
        let sum = self.principal_kopecks;
        trace.apply(
            Provision::article(807).point(1),
            format!(
                "Выдано {sum} коп. {}. До возврата основной долг не менялся.",
                self.issued_on
            ),
        );
        let deadline = self.deadline(trace)?;
        let due_on = deadline.last_day;
        trace.apply(
            RETURN.point(3),
            format!(
                "Установленная дата фактического возврата — {}.",
                self.returned_on
            ),
        );
        if self.returned_on < due_on {
            trace.interpret(
                RETURN.point(2),
                "Допустимость досрочного возврата подтверждена во входных данных.",
            );
        }
        let use_days = (self.returned_on - self.issued_on).num_days() as u64;
        let use_interest_kopecks = match self.terms {
            Terms::InterestFree => {
                trace.apply(
                    INTEREST.point(1),
                    "Беспроцентность займа установлена. За пользование начислено 0 коп.",
                );
                0
            }
            Terms::FixedBasisPoints(rate) => {
                if use_days == 0 {
                    return Err(Issue::new(
                        IssueKind::NeedsAssessment,
                        INTEREST.point(3),
                        "loan_same_day",
                        "При возврате в день выдачи уточните договорный порядок учёта неполного дня.",
                    ));
                }
                let first = self
                    .issued_on
                    .succ_opt()
                    .expect("дата возврата позже выдачи");
                trace.interpret(
                    Provision::article(191),
                    format!("Принят отсчёт со следующего дня после выдачи, с {first}."),
                );
                let last_point = if self.returned_on < due_on { 6 } else { 3 };
                trace.apply(
                    INTEREST.point(last_point),
                    format!(
                        "День возврата {} включён. Всего {use_days} дн.",
                        self.returned_on
                    ),
                );
                simple_interest(sum, first, self.returned_on, rate, trace)?
            }
        };
        let (overdue_days, overdue_interest_kopecks) = if self.returned_on > due_on {
            let first = due_on.succ_opt().expect("возврат позже срока");
            trace.apply(DELAY,"За просрочку начисляются отдельные проценты по статье 395 на основной долг без процентов за пользование.");
            trace.interpret(DELAY,format!("Последний день надлежащего исполнения — {due_on}. Первый день просрочки — {first}."));
            let delay = trace.include(
                Interest {
                    standard_case: true,
                    principal_kopecks: sum,
                    from: first,
                    through: self.returned_on,
                    rates: self.rates.clone(),
                }
                .evaluate(),
            )?;
            (delay.days, delay.interest_kopecks)
        } else {
            trace.apply(
                DELAY,
                "Просрочки нет. Проценты по статье 395 не начисляются.",
            );
            (0, 0)
        };
        let total_kopecks = sum
            .checked_add(use_interest_kopecks)
            .and_then(|v| v.checked_add(overdue_interest_kopecks))
            .ok_or_else(overflow)?;
        trace.apply(DELAY, format!("Сумма с начислениями до вычета платежей равна {sum} + {use_interest_kopecks} + {overdue_interest_kopecks} = {total_kopecks} коп."));
        Ok(LoanResult {
            nominal_due_on: deadline.nominal_last_day,
            due_on,
            use_days,
            overdue_days,
            use_interest_kopecks,
            overdue_interest_kopecks,
            total_kopecks,
        })
    }
}

fn overflow() -> Issue {
    Issue::new(
        IssueKind::InvalidInput,
        INTEREST,
        "loan_overflow",
        "Сумма займа с начислениями не помещается в поддерживаемый диапазон копеек.",
    )
}

/// Простая годовая ставка с разделением по календарным годам.
/// Два неполных года и целые промежуточные годы имеют общий знаменатель.
fn simple_interest(
    sum: u64,
    first: Date,
    last: Date,
    rate: NonZeroU32,
    trace: &mut Trace,
) -> Result<u64, Issue> {
    const YEAR: u128 = 365 * 366;
    const DENOMINATOR: u128 = 10_000 * YEAR;
    let points = rate.get();
    let mut segment = |start: Date, end: Date| {
        let days = (end - start).num_days() + 1;
        let annual_days = if start.leap_year() { 366_u128 } else { 365 };
        trace.interpret(INTEREST.point(2),format!("{start}–{end}. Простые проценты равны {sum} × {points} × {days} / (10 000 × {annual_days}) коп."));
        days as u128 * (YEAR / annual_days)
    };
    let weight = if first.year() == last.year() {
        segment(first, last)
    } else {
        let first_end = Date::from_ymd_opt(first.year(), 12, 31).unwrap();
        let last_start = Date::from_ymd_opt(last.year(), 1, 1).unwrap();
        let partial = segment(first, first_end) + segment(last_start, last);
        let whole = last.year() - first.year() - 1;
        if whole > 0 {
            trace.interpret(INTEREST.point(2),format!("За {whole} полных промежуточных лет начисляется {sum} × {points} × {whole} / 10 000 коп."));
        }
        partial + (whole as u128) * YEAR
    };
    let numerator = u128::from(sum) * u128::from(points);
    let rounded = numerator
        .checked_mul(weight)
        .and_then(|n| n.checked_add(DENOMINATOR / 2))
        .ok_or_else(overflow)?
        / DENOMINATOR;
    let result = u64::try_from(rounded).map_err(|_| overflow())?;
    trace.interpret(INTEREST.point(2),format!("Сумма процентов за пользование округлена один раз до копейки, половина вверх. Получено {result} коп."));
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;
    use legal_core::Outcome;

    fn date(v: &str) -> Date {
        v.parse().unwrap()
    }

    fn sample() -> Loan {
        serde_json::from_str(
            r#"{
            "standard_case":true,
            "principal_kopecks":10000000,
            "issued_on":"2024-01-31",
            "due":{"demanded_on":"2024-02-01"},
            "terms":{"fixed_basis_points":1200},
            "returned_on":"2024-03-06",
            "rates":[{"from":"2024-03-05","through":"2024-03-06","basis_points":1600}]
        }"#,
        )
        .unwrap()
    }

    fn calculate(q: &Loan) -> LoanResult {
        match q.evaluate().outcome {
            Outcome::Resolved(r) => r,
            Outcome::Unresolved(e) => panic!("{e:?}"),
        }
    }

    fn error(q: &Loan) -> Issue {
        let Outcome::Unresolved(e) = q.evaluate().outcome else {
            panic!("ожидалась остановка")
        };
        e
    }

    #[test]
    fn demand_uses_full_thirty_days_and_rolls_over_before_adding_delay() {
        let q = sample();
        let r = calculate(&q);
        assert_eq!(
            r,
            LoanResult {
                nominal_due_on: date("2024-03-02"),
                due_on: date("2024-03-04"),
                use_days: 35,
                overdue_days: 2,
                use_interest_kopecks: 114_754,
                overdue_interest_kopecks: 8_743,
                total_kopecks: 10_123_497,
            }
        );
        let report = q.evaluate();
        for n in [191, 193, 395, 809, 810, 811] {
            assert!(report.steps.iter().any(|s| s.provision.article == n));
        }
    }

    #[test]
    fn fixed_due_date_late_payment_on_interest_free_loan() {
        let mut q = sample();
        q.terms = Terms::InterestFree;
        q.due = Due::Fixed(date("2024-03-04"));
        let r = calculate(&q);
        assert_eq!(r.use_interest_kopecks, 0);
        assert_eq!(r.overdue_interest_kopecks, 8743);
        assert_eq!(r.total_kopecks, 10_008_743);
    }

    #[test]
    fn no_late_payment_when_returned_on_last_day() {
        let mut q = sample();
        q.rates.clear();
        q.returned_on = date("2024-03-04");
        let r = calculate(&q);
        assert_eq!(r.overdue_days, 0);
        assert_eq!(r.use_days, 33);
        assert_eq!(r.overdue_interest_kopecks, 0);
        assert_eq!(r.use_interest_kopecks, 108_197);
    }

    #[test]
    fn early_payment_counts_only_actual_days() {
        let mut q = sample();
        q.returned_on = date("2024-02-01");
        let r = calculate(&q);
        assert_eq!(r.use_days, 1);
        assert_eq!(r.use_interest_kopecks, 3279);
        assert!(
            q.evaluate()
                .steps
                .iter()
                .any(|s| s.provision == INTEREST.point(6))
        );
    }

    #[test]
    fn whole_intermediate_year_and_partial_years_before_rounding() {
        let mut q = sample();
        q.calendar = Calendar::AllDays;
        q.issued_on = date("2022-12-30");
        q.returned_on = date("2024-01-01");
        q.due = Due::Fixed(q.returned_on);
        q.terms = Terms::FixedBasisPoints(NonZeroU32::new(10_000).unwrap());
        q.principal_kopecks = 365 * 366;
        let r = calculate(&q);
        assert_eq!(r.use_interest_kopecks, 366 + 365 * 366 + 365);
        assert_eq!(r.use_days, 367);
    }

    #[test]
    fn partial_kopecks_are_not_rounded_per_year() {
        let mut q = sample();
        q.calendar = Calendar::AllDays;
        q.issued_on = date("2023-12-30");
        q.returned_on = date("2024-01-01");
        q.due = Due::Fixed(q.returned_on);
        q.principal_kopecks = 1_000;
        assert_eq!(calculate(&q).use_interest_kopecks, 1);
    }

    #[test]
    fn incomplete_rate_schedule_preserves_explanation() {
        let mut q = sample();
        q.rates[0].through = q.rates[0].from;
        assert_eq!(error(&q).code, "missing_rate");
        assert!(q.evaluate().steps.iter().any(|s| s.provision == DELAY));
    }

    #[test]
    fn reject_invalid_dates_nonstandard_loan_and_unresolved_partial_day() {
        let mut q = sample();
        q.standard_case = false;
        assert_eq!(error(&q).kind, IssueKind::NeedsAssessment);
        q.standard_case = true;
        q.returned_on = q.issued_on;
        assert_eq!(error(&q).code, "loan_dates");
        q.due = Due::Fixed(q.issued_on);
        assert_eq!(error(&q).code, "loan_same_day");
        q.terms = Terms::InterestFree;
        assert_eq!(calculate(&q).total_kopecks, q.principal_kopecks);
        q.principal_kopecks = 0;
        assert_eq!(error(&q).code, "loan_input");
    }

    #[test]
    fn checked_sum_does_not_wrap() {
        let mut q = sample();
        q.principal_kopecks = u64::MAX;
        assert_eq!(error(&q).code, "loan_overflow");
    }
}
