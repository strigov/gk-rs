//! Полный возврат обычного рублёвого вклада гражданина с фиксированными ставками.
//! [Статья 837](https://www.consultant.ru/document/cons_doc_LAW_9027/e3f1132036918763f681d1ecf09de85c3f15b13f/)
//! определяет условия возврата. Дни начисления и судьбу невостребованных
//! процентов определяет [статья 839](https://www.consultant.ru/document/cons_doc_LAW_9027/7934df97251a4b9247cc7ccbb3b50653d69a2160/).
//! Договор, полномочия банка и соблюдение формы предполагаются проверенными.
//! Сумма к возврату показана до налогообложения.

use super::RULES;
use chrono::{Datelike, NaiveDate};
use legal_core::{Issue, IssueKind, Provision, Report, Trace};
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display};

const DEPOSIT: Provision = Provision::article(834).point(1);
const KIND: Provision = Provision::article(837);
const RATE: Provision = Provision::article(838).point(1);
const DAYS: Provision = Provision::article(839).point(1);
const PAY: Provision = Provision::article(839).point(2);
const DENOMINATOR: u128 = 10_000 * 365 * 366;

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Terms {
    Demand {
        basis_points: u32,
    },
    Fixed {
        /// Последний день вклада по согласованной ставке включительно.
        maturity: NaiveDate,
        basis_points: u32,
        demand_basis_points: Option<u32>,
        /// Отдельная договорная ставка при досрочном возврате.
        early_basis_points: Option<u32>,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Capitalization {
    /// Договор предусматривает единственную выплату при полном возврате.
    AtReturn,
    /// Вкладчик оставлял проценты на вкладе по окончании каждого квартала.
    Quarterly,
    /// Даты последнего дня начисления на старую сумму, без даты возврата.
    Dates { on: Vec<NaiveDate> },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Deposit {
    pub standard_case: bool,
    pub principal_kopecks: u64,
    pub received_on: NaiveDate,
    pub returned_on: NaiveDate,
    pub terms: Terms,
    pub capitalization: Capitalization,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct DepositResult {
    pub days: u64,
    pub interest_kopecks: u64,
    pub return_kopecks: u64,
}

impl Display for DepositResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "За {} дн. начислено {} коп. процентов. К возврату вместе со вкладом {} коп.",
            self.days, self.interest_kopecks, self.return_kopecks
        )
    }
}

fn overflow() -> Issue {
    Issue::new(
        IssueKind::InvalidInput,
        PAY,
        "deposit_overflow",
        "Сумма к возврату выходит за поддерживаемый диапазон копеек.",
    )
}

/// Непрерывный отрезок с одной ставкой включает указанный последний день.
struct Rates {
    first: u32,
    change: Option<(NaiveDate, u32)>,
}

impl Deposit {
    fn rates(&self, trace: &mut Trace) -> Result<Rates, Issue> {
        let fixed = |first| {
            Ok(Rates {
                first,
                change: None,
            })
        };
        match self.terms {
            Terms::Demand { basis_points } => {
                trace.apply(
                    KIND.point(1),
                    "Вклад до востребования. В расчётном периоде ставка не менялась.",
                );
                fixed(basis_points)
            }
            Terms::Fixed {
                maturity,
                basis_points,
                demand_basis_points,
                early_basis_points,
            } => {
                if maturity <= self.received_on {
                    return Err(Issue::new(
                        IssueKind::InvalidInput,
                        KIND.point(1),
                        "deposit_maturity",
                        "Дата окончания срочного вклада должна быть позже поступления денег.",
                    ));
                }
                trace.apply(RATE,format!("Срочный вклад до {maturity} включительно. Договорная ставка — {basis_points} сотых процента годовых."));
                let demand_rate = |provision| {
                    demand_basis_points.ok_or_else(|| {
                        Issue::new(
                            IssueKind::MissingFacts,
                            provision,
                            "deposit_demand_rate",
                            "Нужна действующая ставка по вкладу до востребования.",
                        )
                    })
                };
                if self.returned_on < maturity {
                    if let Some(rate) = early_basis_points {
                        trace.apply(KIND.point(5),"При досрочном возврате ставка за весь фактический срок установлена договором отдельно.");
                        fixed(rate)
                    } else {
                        trace.apply(KIND.point(5),"При досрочном возврате без особой ставки пересчитываем весь срок по ставке до востребования.");
                        fixed(demand_rate(KIND.point(5))?)
                    }
                } else if self.returned_on > maturity {
                    trace.apply(KIND.point(6),format!("В срок вклад не востребован. После {maturity} применяется ставка до востребования."));
                    Ok(Rates {
                        first: basis_points,
                        change: Some((maturity, demand_rate(KIND.point(6))?)),
                    })
                } else {
                    fixed(basis_points)
                }
            }
        }
    }

    pub fn evaluate(&self) -> Report<DepositResult> {
        Report::evaluate(RULES, |trace| {
            if !self.standard_case {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    DEPOSIT,
                    "deposit_scope",
                    "Проверьте условия вклада гражданина. Сертификаты, изменения ставок, пополнения, частичные выплаты, просрочка банка и особая пролонгация требуют отдельного расчёта.",
                ));
            }
            if self.principal_kopecks == 0 || self.received_on > self.returned_on {
                return Err(Issue::new(
                    IssueKind::InvalidInput,
                    DEPOSIT,
                    "deposit_input",
                    "Нужна положительная сумма вклада и дата возврата не ранее поступления.",
                ));
            }
            let mut balance = self.principal_kopecks;
            trace.apply(
                DEPOSIT,
                format!(
                    "Банк принял {balance} коп. {}. Возврат всей суммы {}.",
                    self.received_on, self.returned_on
                ),
            );
            let mut rates = self.rates(trace)?;
            let days = (self.returned_on - self.received_on).num_days() as u64;
            trace.apply(
                DAYS,
                format!(
                    "День поступления исключён, день возврата включён. Разность дат — {days} дн."
                ),
            );
            let mut schedule = &[][..];
            match &self.capitalization {
                Capitalization::AtReturn=>trace.apply(PAY,"По договору проценты до возврата не прибавляются к вкладу."),
                Capitalization::Quarterly=>trace.interpret(PAY,"Невостребованные проценты прибавляем в конце каждого календарного квартала, включая первый неполный. Новая база действует со следующего дня."),
                Capitalization::Dates{on}=>{
                    if on.first().is_none_or(|d|*d<=self.received_on) || on.last().is_some_and(|d|*d>=self.returned_on) || on.windows(2).any(|pair|pair[0]>=pair[1]){
                        return Err(Issue::new(IssueKind::InvalidInput,PAY,"deposit_schedule","Укажите даты капитализации по возрастанию строго между поступлением и возвратом либо выберите at_return."));
                    }
                    trace.apply(PAY,"Капитализация выполняется в указанные договорные даты. Новая база действует со следующего дня.");
                    schedule=on.as_slice();
                }
            }
            trace.interpret(RATE,"Годовая ставка задана в сотых долях процента. В знаменателе фактическое число дней в году. Округляем до копейки при капитализации и окончательной выплате, половину вверх.");
            let mut last = self.received_on;
            let mut pending = 0_u128;
            while last < self.returned_on {
                // Строгое неравенство гарантирует существование следующего дня.
                let first = last.succ_opt().expect("день до возврата");
                let year = first.year();
                let year_end = NaiveDate::from_ymd_opt(year, 12, 31).expect("31 декабря");
                let mut end = year_end.min(self.returned_on);
                if let Some((until, rate)) = rates.change {
                    if first > until {
                        rates.first = rate;
                        rates.change = None;
                    } else {
                        end = end.min(until);
                    }
                }
                let cap_day = if matches!(self.capitalization, Capitalization::Quarterly) {
                    let month = first.month().div_ceil(3) * 3;
                    let day = if matches!(month, 3 | 12) { 31 } else { 30 };
                    NaiveDate::from_ymd_opt(year, month, day)
                } else {
                    schedule.first().copied()
                };
                if let Some(cap) = cap_day {
                    end = end.min(cap);
                }
                let count = (end - last).num_days() as u128;
                let per_year = u128::from(year_end.ordinal());
                let points = rates.first;
                // Одна часть ограничена u64::MAX × u32::MAX × 366 × 366.
                let term = u128::from(balance)
                    * u128::from(points)
                    * count
                    * (DENOMINATOR / (10_000 * per_year));
                pending = pending.checked_add(term).ok_or_else(overflow)?;
                trace.apply(DAYS,format!("{first} – {end} включительно. {balance} × {points} × {count} / (10 000 × {per_year}) = {term}/{DENOMINATOR} коп."));
                if Some(end) == cap_day || end == self.returned_on {
                    let amount =
                        pending.checked_add(DENOMINATOR / 2).ok_or_else(overflow)? / DENOMINATOR;
                    let rounded = u64::try_from(amount).map_err(|_| overflow())?;
                    balance = balance.checked_add(rounded).ok_or_else(overflow)?;
                    let event = if end == self.returned_on {
                        "Окончательный расчёт"
                    } else {
                        "Капитализация"
                    };
                    trace.apply(PAY,format!("{event} {end}. Округляем {pending}/{DENOMINATOR} до {rounded} коп. Сумма с процентами — {balance} коп."));
                    if !schedule.is_empty() {
                        schedule = &schedule[1..];
                    }
                    pending = 0;
                }
                last = end;
            }
            Ok(DepositResult {
                days,
                interest_kopecks: balance - self.principal_kopecks,
                return_kopecks: balance,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use legal_core::Outcome;
    fn d(s: &str) -> NaiveDate {
        s.parse().unwrap()
    }
    fn fixed(demand_basis_points: Option<u32>, early_basis_points: Option<u32>) -> Terms {
        Terms::Fixed {
            maturity: d("2025-01-11"),
            basis_points: 1200,
            demand_basis_points,
            early_basis_points,
        }
    }
    fn input(end: &str) -> Deposit {
        Deposit {
            standard_case: true,
            principal_kopecks: 3_650_000,
            received_on: d("2025-01-01"),
            returned_on: d(end),
            terms: fixed(Some(100), None),
            capitalization: Capitalization::AtReturn,
        }
    }
    fn result(q: &Deposit) -> DepositResult {
        let report = q.evaluate();
        match report.outcome {
            Outcome::Resolved(answer) => answer,
            Outcome::Unresolved(error) => panic!("{error:?}"),
        }
    }
    fn issue(q: &Deposit, code: &str) {
        let Outcome::Unresolved(error) = q.evaluate().outcome else {
            panic!("ожидался отказ")
        };
        assert_eq!(error.code, code)
    }

    #[test]
    fn maturity_included_and_renewal_separate() {
        let mut q = input("2025-01-11");
        q.terms = fixed(None, None);
        assert_eq!(result(&q).interest_kopecks, 12_000);
        q.returned_on = d("2025-01-16");
        issue(&q, "deposit_demand_rate");
        q.terms = fixed(Some(100), Some(200));
        // 10 дней по 1200 коп., затем 5 дней по 100 коп.
        assert_eq!(
            result(&q),
            DepositResult {
                days: 15,
                interest_kopecks: 12_500,
                return_kopecks: 3_662_500
            }
        );
        assert!(
            q.evaluate()
                .steps
                .iter()
                .any(|s| s.provision == KIND.point(6))
        );
    }

    #[test]
    fn early_redemption_reprices_whole_term() {
        let mut q = input("2025-01-06");
        assert_eq!(result(&q).interest_kopecks, 500);
        q.terms = fixed(None, Some(250));
        assert_eq!(result(&q).interest_kopecks, 1_250);
        q.terms = fixed(None, Some(0));
        assert_eq!(result(&q).interest_kopecks, 0);
        q.terms = fixed(None, None);
        issue(&q, "deposit_demand_rate");
    }

    #[test]
    fn quarter_boundaries_and_leap_year() {
        let q:Deposit=serde_json::from_str(r#"{
            "standard_case":true,"principal_kopecks":10000000,
            "received_on":"2024-01-15","returned_on":"2024-07-15",
            "terms":{"kind":"fixed","maturity":"2024-07-15","basis_points":1200,"demand_basis_points":100},
            "capitalization":{"kind":"quarterly"}
        }"#).unwrap();
        // 76, 91 и 15 дней. Капитализация 249180 и 305795 коп., последняя выплата 51910.
        assert_eq!(
            result(&q),
            DepositResult {
                days: 182,
                interest_kopecks: 606_885,
                return_kopecks: 10_606_885
            }
        );
        let steps = q.evaluate().steps;
        assert_eq!(
            steps
                .iter()
                .filter(|s| s.explanation.starts_with("Капитализация "))
                .count(),
            2
        );
        let q = Deposit {
            capitalization: Capitalization::AtReturn,
            ..q
        };
        assert_eq!(result(&q).interest_kopecks, 596_721);
    }

    #[test]
    fn contractual_capitalization_date_and_compounding() {
        let mut q = input("2025-01-11");
        q.terms = Terms::Demand {
            basis_points: 10_000,
        };
        q.capitalization = Capitalization::Dates {
            on: vec![d("2025-01-06")],
        };
        assert_eq!(result(&q).interest_kopecks, 100_685);
        for on in [
            vec![],
            vec![q.returned_on],
            vec![q.received_on],
            vec![d("2025-01-05"); 2],
            vec![d("2025-01-06"), d("2025-01-05")],
        ] {
            q.capitalization = Capitalization::Dates { on };
            issue(&q, "deposit_schedule");
        }
    }

    #[test]
    fn do_not_round_at_year_or_rate_boundary() {
        let mut q = input("2025-01-01");
        q.received_on = d("2024-12-30");
        q.terms = Terms::Fixed {
            maturity: d("2024-12-31"),
            basis_points: 100,
            demand_basis_points: Some(90),
            early_basis_points: None,
        };
        q.principal_kopecks = 14_600;
        // Сумма двух начислений менее половины копейки каждое.
        assert_eq!(result(&q).interest_kopecks, 1);
        q.capitalization = Capitalization::Quarterly;
        assert_eq!(result(&q).interest_kopecks, 0);
        let mut half = input("2025-01-02");
        half.principal_kopecks = 18_250;
        assert_eq!(result(&half).interest_kopecks, 1);
    }

    #[test]
    fn no_day_before_or_after_return_is_counted() {
        let mut q = input("2025-01-01");
        assert_eq!(
            result(&q),
            DepositResult {
                days: 0,
                interest_kopecks: 0,
                return_kopecks: 3_650_000
            }
        );
        q.terms = Terms::Demand { basis_points: 100 };
        q.capitalization = Capitalization::Quarterly;
        q.returned_on = NaiveDate::MAX;
        q.received_on = NaiveDate::MAX.pred_opt().unwrap();
        assert_eq!(result(&q).days, 1);
    }

    #[test]
    fn unsuitable_input_and_overflow() {
        let mut q = input("2025-01-11");
        q.standard_case = false;
        issue(&q, "deposit_scope");
        q.standard_case = true;
        q.principal_kopecks = u64::MAX;
        issue(&q, "deposit_overflow");
        q.received_on = q.returned_on;
        issue(&q, "deposit_maturity");
        q.returned_on = d("2024-12-30");
        issue(&q, "deposit_input");
        q.returned_on = d("2025-02-01");
        q.principal_kopecks = 0;
        issue(&q, "deposit_input");
    }
}
