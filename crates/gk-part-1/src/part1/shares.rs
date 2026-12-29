//! Распределение одной денежной суммы между собственниками с неизменными
//! долями. Расходы ограничены платежами, содержанием и сохранением общего
//! имущества. Расчёт не определяет размер увеличения доли из-за улучшений.

use super::RULES;
use legal_core::{Issue, IssueKind, Provision, Report, Trace};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fmt::{self, Display},
};

const OWNERSHIP: Provision = Provision::article(245).point(1);

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ShareKind {
    Income,
    Expense,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Fraction {
    pub numerator: u64,
    pub denominator: u64,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Owner {
    /// Уникальное в этом расчёте обозначение собственника.
    pub name: String,
    /// Указывают все установленные доли сразу. Если доли не определены
    /// законом и соглашением всех участников, поле опускают у каждого.
    pub share: Option<Fraction>,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Shares {
    pub kind: ShareKind,
    /// Подтверждены долевая собственность, актуальность долей или основания
    /// для их равенства и применимость общего порядка распределения.
    pub standard_case: bool,
    pub total_kopecks: u64,
    pub owners: Vec<Owner>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct OwnerAmount {
    pub name: String,
    pub share: Fraction,
    pub amount_kopecks: u64,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct SharesResult {
    pub total_kopecks: u64,
    pub amounts: Vec<OwnerAmount>,
}

impl Display for SharesResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for part in &self.amounts {
            writeln!(
                f,
                "{} ({}/{}) — {} коп.",
                part.name, part.share.numerator, part.share.denominator, part.amount_kopecks
            )?;
        }
        write!(f, "Итого {} коп.", self.total_kopecks)
    }
}

fn invalid(code: &'static str, message: &str) -> Issue {
    Issue::new(IssueKind::InvalidInput, OWNERSHIP, code, message)
}

fn gcd(mut a: u128, mut b: u128) -> u128 {
    while b != 0 {
        (a, b) = (b, a % b);
    }
    a
}

fn wrong_sum() -> Issue {
    invalid(
        "share_sum",
        "Сумма долей всех собственников должна быть равна единице.",
    )
}

/// Вычитаем доли из единицы с сокращением после каждого шага. Промежуточные
/// произведения числителей не больше общего знаменателя проверяемых дробей.
fn verify_sum(shares: &[Fraction]) -> Result<(), Issue> {
    let (mut n, mut d) = (1_u128, 1_u128);
    for share in shares {
        let (p, q) = (u128::from(share.numerator), u128::from(share.denominator));
        let factor = q / gcd(d, q);
        let common = d.checked_mul(factor).ok_or_else(|| {
            invalid(
                "share_precision",
                "Промежуточный общий знаменатель долей превышает диапазон u128.",
            )
        })?;
        let rest = (n * factor)
            .checked_sub(p * (common / q))
            .ok_or_else(wrong_sum)?;
        let divisor = gcd(rest, common);
        n = rest / divisor;
        d = common / divisor;
    }
    if n != 0 {
        return Err(wrong_sum());
    }
    Ok(())
}

impl Shares {
    pub fn evaluate(&self) -> Report<SharesResult> {
        Report::evaluate(RULES, |trace| {
            let (article, reason) = match self.kind {
                ShareKind::Income => (
                    248,
                    "Иной порядок соглашением не предусмотрен. Доходы от использования общего имущества распределяем соразмерно долям.",
                ),
                ShareKind::Expense => (
                    249,
                    "Обязательные платежи и расходы на содержание и сохранение общего имущества распределяем соразмерно долям.",
                ),
            };
            let p = Provision::article(article);
            if !self.standard_case {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    p,
                    "shares_scope",
                    "Проверьте вид собственности, состав платежа, специальные нормы, соглашения участников и возможное изменение долей вследствие вкладов или улучшений.",
                ));
            }
            let shares = self.resolve_shares(trace)?;
            trace.apply(p, reason);
            Ok(self.distribute(&shares, p, trace))
        })
    }

    fn resolve_shares(&self, trace: &mut Trace) -> Result<Vec<Fraction>, Issue> {
        let count = self.owners.len();
        if count < 2 {
            return Err(invalid(
                "owner_count",
                "Для долевой собственности нужны минимум два участника.",
            ));
        }
        let mut names = BTreeSet::new();
        let mut shares = Vec::with_capacity(count);
        for owner in &self.owners {
            let name = owner.name.trim();
            if name.is_empty() || !names.insert(name) {
                return Err(invalid(
                    "owner_name",
                    "У каждого собственника должно быть уникальное непустое обозначение.",
                ));
            }
            if let Some(Fraction {
                numerator,
                denominator,
            }) = owner.share
            {
                if numerator == 0 || numerator >= denominator {
                    return Err(invalid(
                        "owner_share",
                        "Доля каждого собственника должна быть строго между нулём и единицей.",
                    ));
                }
                let divisor = gcd(numerator.into(), denominator.into()) as u64;
                shares.push(Fraction {
                    numerator: numerator / divisor,
                    denominator: denominator / divisor,
                });
            }
        }
        if shares.is_empty() {
            trace.apply(OWNERSHIP, format!("Доли нельзя определить по закону, соглашение всех участников их не установило. Для {count} участников доля каждого равна 1/{count}."));
            return Ok(vec![
                Fraction {
                    numerator: 1,
                    denominator: count as u64
                };
                count
            ]);
        }
        if shares.len() != count {
            return Err(Issue::new(
                IssueKind::MissingFacts,
                OWNERSHIP,
                "partial_shares",
                "Указана только часть долей. Нужны доли каждого собственника.",
            ));
        }
        verify_sum(&shares)?;
        trace.apply(OWNERSHIP, format!("Указаны доли всех {count} участников. Их точная сумма равна единице, предположение о равенстве долей не требуется."));
        Ok(shares)
    }

    fn distribute(&self, shares: &[Fraction], p: Provision, trace: &mut Trace) -> SharesResult {
        let mut amounts = Vec::with_capacity(shares.len());
        let mut remainders = Vec::new();
        let mut left = self.total_kopecks;
        for (index, (owner, &share)) in self.owners.iter().zip(shares).enumerate() {
            let Fraction {
                numerator,
                denominator,
            } = share;
            // Произведение двух u64 помещается в u128, частное не превышает
            // исходную сумму. Сумма целых частей ограничена этой же суммой.
            let product = u128::from(self.total_kopecks) * u128::from(numerator);
            let whole = (product / u128::from(denominator)) as u64;
            let remainder = product % u128::from(denominator);
            left -= whole;
            let name = owner.name.trim().to_owned();
            trace.apply(p, format!("{name} — {} × {numerator}/{denominator} = {whole} + {remainder}/{denominator} коп.", self.total_kopecks));
            if remainder != 0 {
                remainders.push((index, remainder, u128::from(denominator)));
            }
            amounts.push(OwnerAmount {
                name,
                share,
                amount_kopecks: whole,
            });
        }
        if left != 0 {
            // Остатки и знаменатели не больше u64::MAX. Сравниваем дроби
            // перекрёстным умножением. Равные остатки разрешает позиция в списке.
            remainders
                .sort_unstable_by(|&(i, a, b), &(j, c, d)| (c * b).cmp(&(a * d)).then(i.cmp(&j)));
            let mut recipients = Vec::new();
            for (index, _, _) in remainders.into_iter().take(left as usize) {
                amounts[index].amount_kopecks += 1;
                recipients.push(amounts[index].name.clone());
            }
            trace.interpret(p, format!("Для сохранения общей суммы оставшиеся {left} коп. распределяем по одной в порядке убывания дробных частей. При равенстве приоритет у более ранней записи. Это расчётное допущение. На копейку вверх округлены суммы для следующих участников — {}.", recipients.join(", ")));
        }
        SharesResult {
            total_kopecks: self.total_kopecks,
            amounts,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use legal_core::{Outcome, StepKind};

    fn sample(total_kopecks: u64, fractions: &[(u64, u64)]) -> Shares {
        Shares {
            kind: ShareKind::Expense,
            standard_case: true,
            total_kopecks,
            owners: fractions
                .iter()
                .enumerate()
                .map(|(i, &(numerator, denominator))| Owner {
                    name: format!("Собственник {i}"),
                    share: Some(Fraction {
                        numerator,
                        denominator,
                    }),
                })
                .collect(),
        }
    }

    fn amounts(q: &Shares) -> Vec<u64> {
        let r = q.evaluate();
        let Outcome::Resolved(result) = r.outcome else {
            panic!("{r}")
        };
        let values: Vec<_> = result
            .amounts
            .iter()
            .map(|part| part.amount_kopecks)
            .collect();
        assert_eq!(values.iter().sum::<u64>(), q.total_kopecks);
        values
    }

    fn problem(q: &Shares, code: &str) {
        let r = q.evaluate();
        let Outcome::Unresolved(ref issue) = r.outcome else {
            panic!("{r}")
        };
        assert_eq!(issue.code, code);
    }

    #[test]
    fn equal_shares_use_stable_order_and_report_rounding() {
        let q: Shares = serde_json::from_str(
            r#"{"kind":"income","standard_case":true,"total_kopecks":101,"owners":[{"name":"Я"},{"name":"Б"},{"name":"А"}]}"#
        ).unwrap();
        assert_eq!(amounts(&q), [34, 34, 33]);
        let steps = q.evaluate().steps;
        assert_eq!(steps[0].provision, OWNERSHIP);
        assert_eq!(steps.last().unwrap().kind, StepKind::Interpretation);
        assert_eq!(steps.last().unwrap().provision, Provision::article(248));
    }

    #[test]
    fn largest_fraction_is_not_largest_raw_remainder() {
        // 5 коп. × (1/2, 1/3, 1/6) дают остатки (1/2, 2/3, 5/6).
        let mut q = sample(5, &[(2, 4), (1, 3), (1, 6)]);
        assert_eq!(amounts(&q), [2, 2, 1]);
        q.total_kopecks = 4;
        assert_eq!(amounts(&q), [2, 1, 1]);
        q.total_kopecks = 6;
        assert_eq!(amounts(&q), [3, 2, 1]);
        let r = q.evaluate();
        assert!(r.steps.iter().all(|s| s.kind == StepKind::Application));
        assert_eq!(r.steps.last().unwrap().provision, Provision::article(249));
        // 1/2 > 2/5, хотя остаток 1 меньше 2.
        assert_eq!(amounts(&sample(1, &[(2, 5), (1, 2), (1, 10)])), [0, 1, 0]);
    }

    #[test]
    fn zero_and_maximum_amounts_do_not_lose_kopecks() {
        let max = u64::MAX;
        assert_eq!(amounts(&sample(0, &[(1, 3), (2, 3)])), [0, 0]);
        assert_eq!(
            amounts(&sample(max, &[(max - 1, max), (1, max)])),
            [max - 1, 1]
        );
        assert_eq!(
            amounts(&sample(max, &[(1, 2), (1, 2)])),
            [max / 2 + 1, max / 2]
        );
    }

    #[test]
    fn incomplete_or_special_cases_never_default_to_equal_shares() {
        let mut q = sample(500, &[(1, 4), (3, 4)]);
        q.owners[0].share = None;
        problem(&q, "partial_shares");
        q.owners[1].share = None;
        q.standard_case = false;
        problem(&q, "shares_scope");
        q.kind = ShareKind::Income;
        problem(&q, "shares_scope");
    }

    #[test]
    fn bad_fractions_and_duplicate_owners_are_rejected() {
        for fractions in [[(1, 3), (1, 3)], [(2, 3), (2, 3)]] {
            problem(&sample(1, &fractions), "share_sum");
        }
        for bad in [(0, 1), (1, 0), (1, 1), (2, 1)] {
            problem(&sample(1, &[bad, (1, 3)]), "owner_share");
        }
        problem(&sample(1, &[(1, 1)]), "owner_count");
        let mut q = sample(1, &[(1, 2), (1, 2)]);
        q.owners[1].name = "  Собственник 0".into();
        problem(&q, "owner_name");
    }

    #[test]
    fn common_denominator_overflow_is_reported() {
        let n = u64::MAX;
        problem(
            &sample(1, &[(1, n), (1, n - 1), (1, n - 2)]),
            "share_precision",
        );
    }
}
