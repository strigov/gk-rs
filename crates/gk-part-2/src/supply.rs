//! Убытки по [ст. 524 ГК РФ](https://www.consultant.ru/document/cons_doc_LAW_9027/cef221129822a7659b17f144e0e9dec54d44e60f/).
//! Расчёт относится к одной сопоставимой партии. Все суммы заданы в копейках.
//! Применимость модели, разумность и доказанность убытков устанавливаются отдельно.

use super::RULES;
use legal_core::{Issue, IssueKind, Provision, Report, Trace};
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display};

const SUPPLY: Provision = Provision::article(524);
const MARKET: Provision = SUPPLY.point(3);
const OTHER: Provision = SUPPLY.point(4);

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Claimant {
    Buyer,
    Seller,
}

/// Текущую цену можно выбрать только при отсутствии замещающей сделки.
/// Сопоставимость оценивается на момент расторжения договора.
#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Valuation {
    /// Сделка с другим лицом взамен расторгнутого договора после его расторжения.
    Replacement {
        unit_kopecks: u64,
        reasonable_time: bool,
        reasonable_price: bool,
    },
    /// Обычная цена в месте договорной передачи. Если цена неизвестна,
    /// движок сохранит причину остановки в отчёте.
    Market {
        unit_kopecks: Option<u64>,
        comparable: bool,
    },
    AlternativeMarket {
        unit_kopecks: Option<u64>,
        comparable: bool,
        local_price_absent: bool,
        reasonable_place: bool,
        /// Поправка к цене в ином месте, со знаком. Например, 200 означает
        /// увеличение цены на 2 рубля за единицу для сопоставления условий.
        transport_adjustment_per_unit_kopecks: i64,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct SupplyLoss {
    /// Договор поставки расторгнут из-за нарушения другой стороны.
    /// Количество относится к одной партии на сопоставимых условиях.
    pub standard_case: bool,
    pub claimant: Claimant,
    pub quantity: u64,
    pub contract_unit_kopecks: u64,
    pub valuation: Valuation,
    /// Самостоятельно подтверждённые убытки по статье 15 без сумм,
    /// уже вошедших в цену или транспортную поправку.
    #[serde(default)]
    pub other_losses_kopecks: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct SupplyResult {
    pub reference_unit_kopecks: u64,
    pub price_loss_kopecks: u64,
    pub other_losses_kopecks: u64,
    pub total_kopecks: u64,
}

impl Display for SupplyResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Ценовая разница — {} коп., иные убытки — {} коп., всего — {} коп.",
            self.price_loss_kopecks, self.other_losses_kopecks, self.total_kopecks
        )
    }
}

fn overflow(p: Provision) -> Issue {
    Issue::new(
        IssueKind::InvalidInput,
        p,
        "supply_overflow",
        "Результат выходит за пределы допустимой суммы в копейках.",
    )
}

fn current_price(price: Option<u64>, comparable: bool) -> Result<u64, Issue> {
    let price = price.ok_or_else(|| Issue::new(IssueKind::MissingFacts, MARKET, "current_price",
        "Неизвестна текущая цена на момент расторжения. Уточните цену или проверьте возможность использования другого места."))?;
    if price == 0 {
        return Err(Issue::new(
            IssueKind::InvalidInput,
            MARKET,
            "current_price_zero",
            "Цена для сравнения должна быть положительной.",
        ));
    }
    if !comparable {
        return Err(Issue::new(
            IssueKind::NeedsAssessment,
            MARKET,
            "comparable_price",
            "Проверьте сопоставимость товара, даты и условий определения текущей цены.",
        ));
    }
    Ok(price)
}

impl Valuation {
    fn reference(self, claimant: Claimant, trace: &mut Trace) -> Result<(Provision, u64), Issue> {
        match self {
            Self::Replacement {
                unit_kopecks,
                reasonable_time,
                reasonable_price,
            } => {
                let (p, operation) = match claimant {
                    Claimant::Buyer => {
                        (SUPPLY.point(1), "Покупатель приобрёл замену у другого лица")
                    }
                    Claimant::Seller => (SUPPLY.point(2), "Продавец перепродал товар другому лицу"),
                };
                trace.apply(
                    p,
                    format!("{operation}. Цена за единицу — {unit_kopecks} коп."),
                );
                if !reasonable_time || !reasonable_price {
                    return Err(Issue::new(
                        IssueKind::NeedsAssessment,
                        p,
                        "replacement_reasonableness",
                        "Нужна оценка разумности срока и цены замещения. Наличие сделки исключает автоматический переход к текущей цене.",
                    ));
                }
                Ok((p, unit_kopecks))
            }
            Self::Market {
                unit_kopecks,
                comparable,
            } => {
                trace.apply(MARKET, "Замещающей сделки нет. Используем текущую цену в месте передачи на момент расторжения.");
                Ok((MARKET, current_price(unit_kopecks, comparable)?))
            }
            Self::AlternativeMarket {
                unit_kopecks,
                comparable,
                local_price_absent,
                reasonable_place,
                transport_adjustment_per_unit_kopecks: adjustment,
            } => {
                trace.apply(MARKET, "Замещающей сделки нет. Проверяем возможность использовать цену в другом месте.");
                if !local_price_absent || !reasonable_place {
                    return Err(Issue::new(
                        IssueKind::NeedsAssessment,
                        MARKET,
                        "alternative_place",
                        "Надо подтвердить отсутствие текущей цены в месте передачи и разумность выбора заменяющего места.",
                    ));
                }
                let price = current_price(unit_kopecks, comparable)?;
                let adjusted = price.checked_add_signed(adjustment).ok_or_else(|| {
                    Issue::new(
                        IssueKind::InvalidInput,
                        MARKET,
                        "transport_adjustment",
                        "Транспортная поправка приводит к отрицательной или чрезмерной цене.",
                    )
                })?;
                trace.interpret(MARKET, format!("Цена в другом месте на дату расторжения — {price} коп. за единицу. С указанной поправкой на перевозку {adjustment:+} коп. получаем {adjusted} коп."));
                Ok((MARKET, adjusted))
            }
        }
    }
}

impl SupplyLoss {
    pub fn evaluate(&self) -> Report<SupplyResult> {
        Report::evaluate(RULES, |trace| {
            if !self.standard_case {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    SUPPLY,
                    "supply_scope",
                    "Нужно подтвердить расторжение поставки из-за нарушения контрагента и сопоставимость объёма партии.",
                ));
            }
            if self.quantity == 0 || self.contract_unit_kopecks == 0 {
                return Err(Issue::new(
                    IssueKind::InvalidInput,
                    SUPPLY,
                    "supply_input",
                    "Количество и договорная цена за единицу должны быть положительными.",
                ));
            }
            let contract = self.contract_unit_kopecks;
            trace.apply(SUPPLY, format!("Поставка расторгнута из-за нарушения контрагента. Количество — {} ед. Договорная цена — {contract} коп. за единицу.",self.quantity));
            let (p, reference) = self.valuation.reference(self.claimant, trace)?;
            if reference == 0 {
                return Err(Issue::new(
                    IssueKind::InvalidInput,
                    p,
                    "reference_price",
                    "Для сопоставления требуется положительная цена за единицу.",
                ));
            }
            let (party, high, low) = match self.claimant {
                Claimant::Buyer => ("покупателя", reference, contract),
                Claimant::Seller => ("продавца", contract, reference),
            };
            let unit_loss = high.saturating_sub(low);
            trace.apply(p, format!("Для {party} учитывается только неблагоприятная разница. Максимум из нуля и ({high} − {low}) равен {unit_loss} коп. за единицу."));
            let price_loss = unit_loss
                .checked_mul(self.quantity)
                .ok_or_else(|| overflow(p))?;
            trace.apply(
                p,
                format!(
                    "Ценовые убытки составляют {unit_loss} × {} = {price_loss} коп.",
                    self.quantity
                ),
            );
            let other = self.other_losses_kopecks;
            trace.apply(OTHER, format!("Отдельно заявлены подтверждённые убытки по статье 15 без повторного учёта ценовой разницы и перевозки — {other} коп."));
            let total = price_loss
                .checked_add(other)
                .ok_or_else(|| overflow(OTHER))?;
            trace.apply(
                OTHER,
                format!("Итого {price_loss} + {other} = {total} коп."),
            );
            Ok(SupplyResult {
                reference_unit_kopecks: reference,
                price_loss_kopecks: price_loss,
                other_losses_kopecks: other,
                total_kopecks: total,
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use legal_core::Outcome;

    fn request(claimant: Claimant, unit_kopecks: u64) -> SupplyLoss {
        SupplyLoss {
            standard_case: true,
            claimant,
            quantity: 5,
            contract_unit_kopecks: 10_000,
            valuation: Valuation::Replacement {
                unit_kopecks,
                reasonable_price: true,
                reasonable_time: true,
            },
            other_losses_kopecks: 1_000,
        }
    }

    fn calculate(s: &SupplyLoss) -> SupplyResult {
        let report = s.evaluate();
        let Outcome::Resolved(value) = report.outcome else {
            panic!("{report}")
        };
        value
    }
    fn issue(s: &SupplyLoss) -> Issue {
        let report = s.evaluate();
        let Outcome::Unresolved(error) = report.outcome else {
            panic!("{report}")
        };
        error
    }

    #[test]
    fn replacement_changes_direction_by_party() {
        for (party, price, point, loss) in [
            (Claimant::Buyer, 12_500, 1, 12_500),
            (Claimant::Seller, 7_000, 2, 15_000),
            (Claimant::Buyer, 9_000, 1, 0),
            (Claimant::Seller, 11_000, 2, 0),
            (Claimant::Seller, 10_000, 2, 0),
        ] {
            let s = request(party, price);
            let result = calculate(&s);
            assert_eq!(result.price_loss_kopecks, loss);
            assert_eq!(result.total_kopecks, loss + 1_000);
            assert!(
                s.evaluate()
                    .steps
                    .iter()
                    .any(|step| step.provision == SUPPLY.point(point))
            );
            assert_eq!(s.evaluate().steps.last().unwrap().provision, OTHER);
        }
    }

    #[test]
    fn market_needs_known_and_comparable_price() {
        let mut s = request(Claimant::Seller, 12_000);
        s.valuation = Valuation::Market {
            unit_kopecks: None,
            comparable: true,
        };
        assert_eq!(issue(&s).kind, IssueKind::MissingFacts);
        s.valuation = Valuation::Market {
            unit_kopecks: Some(9_000),
            comparable: false,
        };
        assert_eq!(issue(&s).kind, IssueKind::NeedsAssessment);
        s.valuation = Valuation::Market {
            unit_kopecks: Some(9_000),
            comparable: true,
        };
        assert_eq!(calculate(&s).total_kopecks, 6_000);
    }

    fn alternative(
        price: u64,
        adjustment: i64,
        local_price_absent: bool,
        reasonable_place: bool,
    ) -> Valuation {
        Valuation::AlternativeMarket {
            unit_kopecks: Some(price),
            comparable: true,
            local_price_absent,
            reasonable_place,
            transport_adjustment_per_unit_kopecks: adjustment,
        }
    }

    #[test]
    fn transport_adjusts_reference_once_in_either_direction() {
        let mut s = request(Claimant::Seller, 12_000);
        s.valuation = alternative(9_300, -300, true, true);
        let result = calculate(&s);
        assert_eq!(result.reference_unit_kopecks, 9_000);
        assert_eq!(result.total_kopecks, 6_000);
        s.valuation = alternative(9_300, 200, true, true);
        assert_eq!(calculate(&s).total_kopecks, 3_500);
        for value in [
            alternative(9_300, 0, false, true),
            alternative(9_300, 0, true, false),
        ] {
            s.valuation = value;
            assert_eq!(issue(&s).kind, IssueKind::NeedsAssessment);
        }
    }

    #[test]
    fn risk_factors_are_not_assumed_away() {
        let mut s = request(Claimant::Buyer, 13_000);
        s.standard_case = false;
        assert_eq!(issue(&s).code, "supply_scope");
        s.standard_case = true;
        for (reasonable_time, reasonable_price) in [(false, true), (true, false)] {
            s.valuation = Valuation::Replacement {
                unit_kopecks: 13_000,
                reasonable_time,
                reasonable_price,
            };
            let error = issue(&s);
            assert_eq!(error.kind, IssueKind::NeedsAssessment);
            assert_eq!(error.provision, SUPPLY.point(1));
        }
    }

    #[test]
    fn quantity_unit_price_and_totals_are_checked() {
        let mut s = request(Claimant::Buyer, 0);
        assert_eq!(issue(&s).code, "reference_price");
        s.quantity = 0;
        assert_eq!(issue(&s).code, "supply_input");
        s.quantity = 1;
        for value in [
            alternative(100, -101, true, true),
            alternative(u64::MAX, 1, true, true),
        ] {
            s.valuation = value;
            assert_eq!(issue(&s).code, "transport_adjustment");
        }
        s = request(Claimant::Buyer, u64::MAX);
        assert_eq!(issue(&s).provision, SUPPLY.point(1));
        s.quantity = 1;
        s.other_losses_kopecks = 10_000;
        assert_eq!(calculate(&s).total_kopecks, u64::MAX);
        s.other_losses_kopecks += 1;
        assert_eq!(issue(&s).provision, OTHER);
    }

    #[test]
    fn json_does_not_mix_price_sources() {
        let mut data = serde_json::to_value(request(Claimant::Buyer, 12_500)).unwrap();
        data.as_object_mut().unwrap().remove("other_losses_kopecks");
        let s: SupplyLoss = serde_json::from_value(data.clone()).unwrap();
        assert_eq!(calculate(&s).total_kopecks, 12_500);
        data["valuation"]["comparable"] = true.into();
        assert!(serde_json::from_value::<SupplyLoss>(data).is_err());
    }
}
