//! Утраченный заработок по ст. 1085–1086 и индексация уже назначенной
//! выплаты по ст. 1091. Расчёт не устанавливает степень нетрудоспособности.
use super::RULES;
use legal_core::{Issue, IssueKind, Provision, Report};
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display};

const PAY: Provision = Provision::article(1086);
const INDEX: Provision = Provision::article(1091);

/// Источник базы. Применимость соответствующего режима и состав доходов
/// устанавливаются до расчёта. Каждая сумма относится к полному месяцу.
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Earnings {
    Employment {
        months_kopecks: Vec<u64>,
    },
    Unemployed {
        chosen_kopecks: u64,
        federal_minimum_kopecks: u64,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct LostEarnings {
    pub standard_case: bool,
    pub earnings: Earnings,
    /// 10000 соответствует полной утрате, 2500 — четверти.
    pub loss_basis_points: u16,
    /// Допустимые расходы за тот же месяц. Подтверждены связь с повреждением
    /// здоровья, нуждаемость и отсутствие права получить помощь бесплатно
    /// либо применимость исключения, в частности по постановлению КС РФ № 4-П.
    #[serde(default)]
    pub necessary_costs_kopecks: u64,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Compensation {
    pub lost_kopecks: u64,
    pub necessary_costs_kopecks: u64,
    pub total_kopecks: u64,
}

fn overflow(p: Provision) -> Issue {
    Issue::new(
        IssueKind::InvalidInput,
        p,
        "amount_overflow",
        "Сумма выходит за пределы представления в копейках.",
    )
}

fn rounded(n: u128, d: u128, p: Provision) -> Result<u64, Issue> {
    // Делим до округления, в том числе для отношения двух предельных сумм.
    u64::try_from(n / d + u128::from(n % d >= d.div_ceil(2))).map_err(|_| overflow(p))
}

impl LostEarnings {
    pub fn evaluate(&self) -> Report<Compensation> {
        Report::evaluate(RULES, |trace| {
            if !self.standard_case {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    PAY,
                    "earnings_scope",
                    "Проверьте базу, неполные месяцы, устойчивое изменение доходов, статус потерпевшего и основания корректировки.",
                ));
            }
            if self.loss_basis_points > 10_000 {
                return Err(Issue::new(
                    IssueKind::InvalidInput,
                    PAY.point(1),
                    "loss_fraction",
                    "Степень утраты не может превышать 100 %.",
                ));
            }
            let (sum, months) = match &self.earnings {
                Earnings::Employment { months_kopecks } => {
                    if !(1..=12).contains(&months_kopecks.len()) {
                        return Err(Issue::new(
                            IssueKind::InvalidInput,
                            PAY.point(3),
                            "earnings_months",
                            "Нужны суммы за 12 полных месяцев или все полные месяцы при меньшем стаже.",
                        ));
                    }
                    let sum = months_kopecks.iter().copied().map(u128::from).sum::<u128>();
                    let n = months_kopecks.len() as u128;
                    trace.apply(
                        PAY.point(2),
                        format!(
                            "Начисления до удержаний без разовых выплат, коп. {months_kopecks:?}."
                        ),
                    );
                    trace.apply(
                        PAY.point(3),
                        format!(
                            "Всего {sum} коп. за {n} мес. Среднее до округления — {sum}/{n} коп."
                        ),
                    );
                    (sum, n)
                }
                Earnings::Unemployed {
                    chosen_kopecks,
                    federal_minimum_kopecks,
                } => {
                    if *federal_minimum_kopecks == 0 {
                        return Err(Issue::new(
                            IssueKind::InvalidInput,
                            PAY.point(4),
                            "federal_minimum",
                            "Нужен положительный прожиточный минимум трудоспособного населения РФ.",
                        ));
                    }
                    let base = (*chosen_kopecks).max(*federal_minimum_kopecks);
                    trace.apply(PAY.point(4),format!("Выбранная база — {chosen_kopecks} коп. Нижний предел — {federal_minimum_kopecks} коп. Берём {base} коп."));
                    (u128::from(base), 1)
                }
            };
            let bp = self.loss_basis_points;
            let lost = rounded(sum * u128::from(bp), months * 10_000, PAY.point(1))?;
            trace.apply(
                PAY.point(1),
                format!("Утраченный заработок равен ({sum} × {bp}) / ({months} × 10 000) коп."),
            );
            trace.interpret(
                PAY.point(1),
                format!("Округляем один раз до копейки, половину вверх. Получаем {lost} коп."),
            );
            let costs = self.necessary_costs_kopecks;
            let total = lost.checked_add(costs).ok_or_else(|| overflow(PAY))?;
            trace.apply(Provision::article(1085).point(1),format!("К утрате {lost} коп. прибавляем {costs} коп. расходов за месяц. Основание возмещения и нуждаемость проверены при вводе."));
            trace.apply(Provision::article(1085).point(2),"Пенсии и заработок после повреждения здоровья из суммы утраченного заработка не вычитаем.");
            Ok(Compensation {
                lost_kopecks: lost,
                necessary_costs_kopecks: costs,
                total_kopecks: total,
            })
        })
    }
}

impl Display for Compensation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Расчёт возмещения за один месяц — {} коп., из них утраченный заработок {} коп.",
            self.total_kopecks, self.lost_kopecks
        )
    }
}

/// Один шаг роста регионального прожиточного минимума на душу населения.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct HarmIndex {
    pub standard_case: bool,
    pub payment_kopecks: u64,
    pub previous_minimum_kopecks: u64,
    pub current_minimum_kopecks: u64,
}
#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Indexed {
    pub payment_kopecks: u64,
}

impl HarmIndex {
    pub fn evaluate(&self) -> Report<Indexed> {
        Report::evaluate(RULES, |trace| {
            let old = self.previous_minimum_kopecks;
            let new = self.current_minimum_kopecks;
            let amount = self.payment_kopecks;
            if !self.standard_case {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    INDEX,
                    "index_scope",
                    "Проверьте применимость региональных показателей на душу населения и базу индексации.",
                ));
            }
            if old == 0 || new == 0 || amount == 0 {
                return Err(Issue::new(
                    IssueKind::InvalidInput,
                    INDEX,
                    "index_zeros",
                    "Выплата и оба показателя должны быть положительными.",
                ));
            }
            if new <= old {
                trace.apply(INDEX,format!("Прожиточный минимум изменился с {old} до {new} коп. Роста нет, сохраняем {amount} коп."));
                return Ok(Indexed {
                    payment_kopecks: amount,
                });
            }
            trace.apply(INDEX,format!("Умножаем текущую выплату {amount} коп. на отношение региональных показателей {new}/{old}."));
            let payment_kopecks =
                rounded(u128::from(amount) * u128::from(new), u128::from(old), INDEX)?;
            trace.interpret(INDEX, "Итог округлён до копейки, половина вверх.");
            Ok(Indexed { payment_kopecks })
        })
    }
}
impl Display for Indexed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Размер выплаты после индексации — {} коп.",
            self.payment_kopecks
        )
    }
}
