//! Денежные обязательства без специальных условий. Все суммы в копейках.
//! Фактические границы просрочки и историю ставок устанавливает вызывающая сторона.

use std::fmt::{self, Display};

use chrono::{Datelike, NaiveDate};
use legal_core::{Issue, IssueKind, Provision, Report, Trace};
use serde::{Deserialize, Serialize};

use super::RULES;

const ART_319: Provision = Provision::article(319);
const ART_395: Provision = Provision::article(395);
const RATE_RULE: Provision = ART_395.point(1);

/// Оба дня входят в период действия ставки. 100 базисных пунктов = 1 % годовых.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Rate {
    pub from: NaiveDate,
    pub through: NaiveDate,
    pub basis_points: u32,
}

/// Один неизменный основной долг. При частичной оплате база расчёта меняется,
/// поэтому такой сценарий требует отдельной оценки.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Interest {
    /// Подтверждены применимость ст. 395, общий размер и период начисления.
    pub standard_case: bool,
    pub principal_kopecks: u64,
    /// Первый день просрочки, а не последний день надлежащего исполнения.
    pub from: NaiveDate,
    /// Последний расчётный день включительно, в том числе день уплаты.
    pub through: NaiveDate,
    /// В хронологическом порядке, без пересечений. Допускается более широкий
    /// диапазон ставок, но все дни расчётного периода должны быть покрыты.
    pub rates: Vec<Rate>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct InterestResult {
    pub days: u64,
    pub interest_kopecks: u64,
}

impl Display for InterestResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Проценты за {} дн. составляют {} коп.",
            self.days, self.interest_kopecks
        )
    }
}

// Общий знаменатель для двух вариантов продолжительности года.
// Числитель каждого отрезка собирается без промежуточного округления.
const DENOMINATOR: u128 = 10_000 * 365 * 366;

fn overflow() -> Issue {
    Issue::new(
        IssueKind::InvalidInput,
        RATE_RULE,
        "interest_overflow",
        "Сумма процентов в копейках выходит за пределы поддерживаемого диапазона.",
    )
}

fn missing_rate(day: NaiveDate) -> Issue {
    Issue::new(
        IssueKind::MissingFacts,
        RATE_RULE,
        "missing_rate",
        format!("Не задана ключевая ставка на {day}."),
    )
}

impl Interest {
    pub fn evaluate(&self) -> Report<InterestResult> {
        Report::evaluate(RULES, |trace| {
            if !self.standard_case {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    RATE_RULE,
                    "interest_scope",
                    "Нужно подтвердить обычный случай ст. 395. Проверьте основание начисления, неустойку, специальные правила, ставку, период и неизменность долга.",
                ));
            }
            if self.from > self.through || self.principal_kopecks == 0 {
                return Err(Issue::new(
                    IssueKind::InvalidInput,
                    RATE_RULE,
                    "interest_input",
                    "Укажите положительную сумму долга и период, в котором первый день не позже последнего.",
                ));
            }
            if (self.from.year(), self.from.month()) < (2016, 8) {
                return Err(Issue::new(
                    IssueKind::NotApplicable,
                    RATE_RULE,
                    "interest_edition",
                    "Расчёт по ключевой ставке охватывает только дни начиная с 1 августа 2016 года.",
                ));
            }

            trace.apply(RATE_RULE, format!(
                "Подтверждён общий порядок. На долг {} коп. начисляем простые проценты по переданным ставкам Банка России.",
                self.principal_kopecks));
            let days = (self.through - self.from).num_days() as u64 + 1;
            trace.apply(ART_395.point(3), format!(
                "С {} по {} включительно проходит {days} календ. дн. День уплаты входит в период.",
                self.from, self.through));

            let weight = self.rate_weight(trace)?;
            let numerator = u128::from(self.principal_kopecks)
                .checked_mul(weight)
                .ok_or_else(overflow)?;
            let rounded = numerator
                .checked_add(DENOMINATOR / 2)
                .ok_or_else(overflow)?
                / DENOMINATOR;
            let interest_kopecks = u64::try_from(rounded).map_err(|_| overflow())?;
            trace.interpret(RATE_RULE, format!(
                "Сумма без промежуточных округлений равна {numerator}/{DENOMINATOR} коп. Округляем итог до копейки, половину вверх. Получаем {interest_kopecks} коп."));
            Ok(InterestResult {
                days,
                interest_kopecks,
            })
        })
    }

    fn rate_weight(&self, trace: &mut Trace) -> Result<u128, Issue> {
        let mut next = Some(self.from);
        let mut previous_end = None;
        let mut weight = 0_u128;
        for rate in &self.rates {
            if rate.from > rate.through || previous_end.is_some_and(|last| last >= rate.from) {
                return Err(Issue::new(
                    IssueKind::InvalidInput,
                    RATE_RULE,
                    "rate_order",
                    format!(
                        "Проверьте границы интервала {}–{}. Ставки задаются по возрастанию дат, без пересечений.",
                        rate.from, rate.through
                    ),
                ));
            }
            previous_end = Some(rate.through);
            let mut first = rate.from.max(self.from);
            let last = rate.through.min(self.through);
            if first > last {
                continue;
            }
            if let Some(day) = next
                && day < first
            {
                return Err(missing_rate(day));
            }
            loop {
                // Каждый год имеет собственный знаменатель даже при неизменной ставке.
                let year_end = NaiveDate::from_ymd_opt(first.year(), 12, 31)
                    .expect("31 декабря есть в каждом представимом году");
                let end = last.min(year_end);
                let days = (end - first).num_days() as u128 + 1;
                let per_year = u128::from(year_end.ordinal());
                let points = rate.basis_points;
                // Единственное слагаемое ограничено u32::MAX × 366 × 366.
                let term = u128::from(points) * days * (DENOMINATOR / (10_000 * per_year));
                weight = weight.checked_add(term).ok_or_else(overflow)?;
                trace.interpret(RATE_RULE, format!(
                    "{first}–{end}, {days} дн. при ставке {points} б.п. годовых. Начисление в копейках равно {} × {points} × {days} / (10 000 × {per_year}).",
                    self.principal_kopecks));
                if end == last {
                    break;
                }
                first = end
                    .succ_opt()
                    .expect("до конца интервала есть следующий день");
            }
            next = last.succ_opt();
        }
        if let Some(day) = next
            && day <= self.through
        {
            return Err(missing_rate(day));
        }
        Ok(weight)
    }
}

/// Распределение одного платежа по одному обязательству. Несколько долгов
/// требуют предварительно определить назначение платежа по ст. 319.1.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Allocation {
    /// Подтверждено отсутствие специальной или согласованной очерёдности.
    pub standard_case: bool,
    pub payment_kopecks: u64,
    /// Издержки кредитора по получению исполнения.
    pub costs_kopecks: u64,
    /// Плата за пользование деньгами, без неустойки и процентов по ст. 395.
    pub interest_kopecks: u64,
    pub principal_kopecks: u64,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct AllocationResult {
    pub to_costs_kopecks: u64,
    pub to_interest_kopecks: u64,
    pub to_principal_kopecks: u64,
    /// Средства за пределами трёх указанных требований.
    pub remainder_kopecks: u64,
}

impl Display for AllocationResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Погашено издержек на {} коп., процентов на {} коп., основного долга на {} коп. Нераспределённый остаток {} коп.",
            self.to_costs_kopecks,
            self.to_interest_kopecks,
            self.to_principal_kopecks,
            self.remainder_kopecks
        )
    }
}

impl Allocation {
    pub fn evaluate(&self) -> Report<AllocationResult> {
        Report::evaluate(RULES, |trace| {
            if !self.standard_case {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    ART_319,
                    "allocation_scope",
                    "Нужно подтвердить, что платёж относится к одному долгу и закон или договор не меняют очерёдность.",
                ));
            }
            trace.interpret(ART_319,
                "Применяем общий порядок. Проценты здесь означают плату за пользование деньгами. Санкции, включая проценты по ст. 395, в эту очередь не входят.");
            let mut remainder_kopecks = self.payment_kopecks;
            // Не складываем требования. Их общая сумма может превышать u64.
            let mut repay = |label: &str, due: u64| {
                let available = remainder_kopecks;
                let paid = available.min(due);
                remainder_kopecks -= paid;
                trace.apply(ART_319, format!(
                    "{label} составляют {due} коп. Из {available} коп. направляем {paid} коп. Остаётся {remainder_kopecks} коп."));
                paid
            };
            Ok(AllocationResult {
                to_costs_kopecks: repay("Издержки по получению исполнения", self.costs_kopecks),
                to_interest_kopecks: repay(
                    "Проценты за пользование деньгами",
                    self.interest_kopecks,
                ),
                to_principal_kopecks: repay(
                    "Требования по основному долгу",
                    self.principal_kopecks,
                ),
                remainder_kopecks,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use legal_core::Outcome;

    fn rate(from: &str, through: &str, basis_points: u32) -> Rate {
        Rate {
            from: from.parse().unwrap(),
            through: through.parse().unwrap(),
            basis_points,
        }
    }

    fn interest(principal: u64, rates: Vec<Rate>) -> Interest {
        Interest {
            standard_case: true,
            principal_kopecks: principal,
            from: rates[0].from,
            through: rates.last().unwrap().through,
            rates,
        }
    }

    fn assert_issue<T: std::fmt::Debug>(report: Report<T>, code: &str) {
        let Outcome::Unresolved(issue) = report.outcome else {
            panic!("Ожидалась ошибка {code}, получено {:?}", report.outcome)
        };
        assert_eq!(issue.code, code);
    }

    #[test]
    fn splits_at_year_and_rate_changes_and_counts_last_day() {
        let report = interest(
            1_335_900_000,
            vec![
                rate("2023-12-31", "2024-01-01", 1000),
                rate("2024-01-02", "2024-01-03", 2000),
            ],
        )
        .evaluate();
        // 366 000 + 365 000 + 2 × 730 000.
        assert_eq!(
            report.outcome,
            Outcome::Resolved(InterestResult {
                days: 4,
                interest_kopecks: 2_191_000
            })
        );
        assert!(
            report
                .steps
                .iter()
                .any(|s| s.explanation.contains("10 000 × 365"))
        );
        assert!(
            report
                .steps
                .iter()
                .any(|s| s.explanation.contains("10 000 × 366"))
        );
        assert!(report.to_string().contains("2191000 коп."));
    }

    #[test]
    fn clips_supplied_rate_to_a_single_leap_day() {
        let mut input = interest(3_660_000, vec![rate("2024-01-01", "2024-05-01", 1600)]);
        input.from = "2024-02-29".parse().unwrap();
        input.through = input.from;
        assert_eq!(
            input.evaluate().outcome,
            Outcome::Resolved(InterestResult {
                days: 1,
                interest_kopecks: 1600
            })
        );
    }

    #[test]
    fn rounds_half_up_only_after_adding_all_periods() {
        let day = "2025-01-01";
        for (points, expected) in [(1824, 0), (1825, 1), (1826, 1)] {
            let input = interest(1000, vec![rate(day, day, points)]);
            assert_eq!(
                input.evaluate().outcome,
                Outcome::Resolved(InterestResult {
                    days: 1,
                    interest_kopecks: expected
                })
            );
        }
        let input = interest(
            1000,
            vec![rate(day, day, 1000), rate("2025-01-02", "2025-01-02", 1000)],
        );
        assert_eq!(
            input.evaluate().outcome,
            Outcome::Resolved(InterestResult {
                days: 2,
                interest_kopecks: 1
            })
        );
    }

    #[test]
    fn rejects_missing_rates_at_each_boundary_and_inside() {
        let mut input = interest(1, vec![rate("2024-02-27", "2024-03-02", 1000)]);
        for rates in [
            vec![],
            vec![rate("2024-02-28", "2024-03-02", 1000)],
            vec![rate("2024-02-27", "2024-03-01", 1000)],
            vec![
                rate("2024-02-27", "2024-02-28", 1000),
                rate("2024-03-01", "2024-03-02", 900),
            ],
        ] {
            input.rates = rates;
            assert_issue(input.evaluate(), "missing_rate");
        }
    }

    #[test]
    fn rejects_overlap_reversal_and_unordered_rates() {
        let mut input = interest(1, vec![rate("2025-01-01", "2025-01-03", 1)]);
        for rates in [
            vec![
                rate("2025-01-01", "2025-01-02", 1),
                rate("2025-01-02", "2025-01-03", 2),
            ],
            vec![rate("2025-01-03", "2025-01-01", 1)],
            vec![
                rate("2025-01-01", "2025-01-03", 1),
                rate("2024-12-31", "2024-12-31", 1),
            ],
        ] {
            input.rates = rates;
            assert_issue(input.evaluate(), "rate_order");
        }
    }

    #[test]
    fn validates_dates_scope_and_principal() {
        let mut input = interest(1, vec![rate("2016-08-01", "2016-08-01", 1000)]);
        assert!(input.evaluate().is_resolved());
        input.standard_case = false;
        assert_issue(input.evaluate(), "interest_scope");
        input.standard_case = true;
        input.from = "2016-07-31".parse().unwrap();
        assert_issue(input.evaluate(), "interest_edition");
        input.from = "2016-08-02".parse().unwrap();
        assert_issue(input.evaluate(), "interest_input");
        input.from = input.through;
        input.principal_kopecks = 0;
        assert_issue(input.evaluate(), "interest_input");
    }

    #[test]
    fn exact_at_u64_boundary_and_reports_overflow() {
        let mut input = interest(u64::MAX, vec![rate("2024-01-01", "2024-12-31", 10_000)]);
        assert_eq!(
            input.evaluate().outcome,
            Outcome::Resolved(InterestResult {
                days: 366,
                interest_kopecks: u64::MAX
            })
        );
        input.rates[0].basis_points += 1;
        assert_issue(input.evaluate(), "interest_overflow");
    }

    #[test]
    fn allocates_in_order_including_overpayment() {
        for (payment, costs, interest, principal, remainder) in [
            (7, 7, 0, 0, 0),
            (40, 10, 30, 0, 0),
            (200, 10, 100, 90, 0),
            (1110, 10, 100, 1000, 0),
            (1200, 10, 100, 1000, 90),
        ] {
            let report = Allocation {
                standard_case: true,
                payment_kopecks: payment,
                costs_kopecks: 10,
                interest_kopecks: 100,
                principal_kopecks: 1000,
            }
            .evaluate();
            assert_eq!(
                report.outcome,
                Outcome::Resolved(AllocationResult {
                    to_costs_kopecks: costs,
                    to_interest_kopecks: interest,
                    to_principal_kopecks: principal,
                    remainder_kopecks: remainder
                })
            );
            assert_eq!(report.steps.len(), 4);
        }
    }

    #[test]
    fn allocation_does_not_sum_all_demands_or_assume_applicability() {
        let mut input = Allocation {
            standard_case: false,
            payment_kopecks: u64::MAX,
            costs_kopecks: 1,
            interest_kopecks: u64::MAX,
            principal_kopecks: u64::MAX,
        };
        assert_issue(input.evaluate(), "allocation_scope");
        input.standard_case = true;
        assert_eq!(
            input.evaluate().outcome,
            Outcome::Resolved(AllocationResult {
                to_costs_kopecks: 1,
                to_interest_kopecks: u64::MAX - 1,
                to_principal_kopecks: 0,
                remainder_kopecks: 0,
            })
        );
    }

    #[test]
    fn strict_json_requires_confirmation_and_rejects_extra_rate_fields() {
        let input = interest(100, vec![rate("2020-01-01", "2020-01-01", 100)]);
        let mut data = serde_json::to_value(input).unwrap();
        assert!(serde_json::from_value::<Interest>(data.clone()).is_ok());
        data["rates"][0]["percent"] = 1.into();
        assert!(serde_json::from_value::<Interest>(data.clone()).is_err());
        data["rates"][0].as_object_mut().unwrap().remove("percent");
        data.as_object_mut().unwrap().remove("standard_case");
        assert!(serde_json::from_value::<Interest>(data).is_err());
    }
}
