//! Денежное обогащение. Факты доказывания и применимую начальную
//! границу начисления указывает пользователь с учётом обстоятельств дела.
use super::RULES;
use chrono::NaiveDate;
use gk_part_1::part1::money::{Interest, Rate};
use legal_core::{Fact, Issue, IssueKind, Provision, Report};
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display};

#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Transfer {
    /// Денежное обогащение доказано, исключения отсутствуют.
    Ordinary,
    EarlyPerformance {
        agreed_return: bool,
    },
    AfterLimitation,
    Subsistence {
        good_faith: bool,
        counting_error: bool,
    },
    NonexistentDebt {
        knew_or_charity_proven: bool,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FirstDay {
    Knowledge,
    Following,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Enrichment {
    /// Один рублёвый платёж без изменения суммы, применимость главы 60 подтверждена.
    pub standard_case: bool,
    pub transfer: Transfer,
    pub principal_kopecks: u64,
    pub received_on: NaiveDate,
    pub through: NaiveDate,
    #[serde(default)]
    pub known_on: Fact<NaiveDate>,
    pub first_day: Option<FirstDay>,
    #[serde(default)]
    pub rates: Vec<Rate>,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum EnrichmentResult {
    Excluded {
        subpoint: u8,
    },
    Return {
        principal_kopecks: u64,
        days: u64,
        interest_kopecks: u64,
        total_kopecks: u64,
    },
}

impl Enrichment {
    pub fn evaluate(&self) -> Report<EnrichmentResult> {
        let a = Provision::article;
        Report::evaluate(RULES, |trace| {
            if !self.standard_case {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    a(1102),
                    "enrichment_scope",
                    "Нужно установить основания приобретения, применимость главы 60 и специальных правил.",
                ));
            }
            if self.principal_kopecks == 0 || self.through < self.received_on {
                return Err(Issue::new(
                    IssueKind::InvalidInput,
                    a(1102),
                    "enrichment_input",
                    "Нужна положительная сумма и расчётная дата не раньше получения.",
                ));
            }
            let e = a(1109);
            let exception = match self.transfer {
                Transfer::EarlyPerformance {
                    agreed_return: false,
                } => Some((1, "досрочное исполнение без условия о возврате")),
                Transfer::EarlyPerformance {
                    agreed_return: true,
                } => {
                    return Err(Issue::new(
                        IssueKind::NeedsAssessment,
                        e,
                        "early_terms",
                        "Основание и условия возврата предусмотрены самим обязательством. Проверьте договор.",
                    ));
                }
                Transfer::AfterLimitation => {
                    Some((2, "исполнение обязательства после истечения давности"))
                }
                Transfer::Subsistence {
                    good_faith: true,
                    counting_error: false,
                } => Some((
                    3,
                    "средства к существованию получены добросовестно и без счётной ошибки",
                )),
                Transfer::NonexistentDebt {
                    knew_or_charity_proven: true,
                } => Some((
                    4,
                    "доказаны осведомлённость передавшего об отсутствии долга либо благотворительная цель",
                )),
                Transfer::Subsistence { .. } | Transfer::NonexistentDebt { .. } => {
                    return Err(Issue::new(
                        IssueKind::NeedsAssessment,
                        e,
                        "independent_grounds",
                        "Исключение не подтверждено. Само по себе это не доказывает право на взыскание. Проверьте основание возврата и специальные ограничения.",
                    ));
                }
                Transfer::Ordinary => None,
            };
            if let Some((subpoint, why)) = exception {
                trace.apply(e, format!("Подпункт {subpoint} — {why}."));
                return Ok(EnrichmentResult::Excluded { subpoint });
            }
            let principal_kopecks = self.principal_kopecks;
            trace.apply(a(1102).point(1),format!("Основание возврата подтверждено. Получено {} в сумме {principal_kopecks} коп. Исключений статьи 1109 нет.",self.received_on));
            let p = a(1107).point(2);
            let day = match self.known_on {
                Fact::Known(date) if date >= self.received_on && date <= self.through => date,
                Fact::Known(_) => {
                    return Err(Issue::new(
                        IssueKind::InvalidInput,
                        p,
                        "knowledge_date",
                        "Дата осведомлённости должна лежать в расчётном периоде.",
                    ));
                }
                Fact::Unknown => {
                    return Err(Issue::new(
                        IssueKind::MissingFacts,
                        p,
                        "knowledge_unknown",
                        "Нужна дата, когда приобретатель узнал или должен был узнать об отсутствии основания.",
                    ));
                }
                Fact::Disputed => {
                    return Err(Issue::new(
                        IssueKind::NeedsAssessment,
                        p,
                        "knowledge_disputed",
                        "Дата осведомлённости оспаривается.",
                    ));
                }
            };
            trace.apply(p,format!("Приобретатель узнал или должен был узнать о неосновательности {day}. Применяем статью 395."));
            let from = match self.first_day {
                Some(FirstDay::Knowledge) => Some(day),
                Some(FirstDay::Following) => day.succ_opt(),
                None => {
                    return Err(Issue::new(
                        IssueKind::NeedsAssessment,
                        p,
                        "interest_start",
                        "Уточните применимую границу первого дня начисления.",
                    ));
                }
            };
            let (days, interest_kopecks) = if let Some(first) = from.filter(|d| *d <= self.through)
            {
                trace.interpret(
                    p,
                    format!("По заданной границе первый учитываемый день — {first}."),
                );
                let part = trace.include(
                    Interest {
                        standard_case: true,
                        principal_kopecks,
                        from: first,
                        through: self.through,
                        rates: self.rates.clone(),
                    }
                    .evaluate(),
                )?;
                (part.days, part.interest_kopecks)
            } else {
                trace.interpret(p, "Первый учитываемый день следует после расчётной даты.");
                (0, 0)
            };
            let total_kopecks =
                principal_kopecks
                    .checked_add(interest_kopecks)
                    .ok_or_else(|| {
                        Issue::new(
                            IssueKind::InvalidInput,
                            p,
                            "enrichment_overflow",
                            "Общая сумма превышает поддерживаемый диапазон копеек.",
                        )
                    })?;
            trace.apply(p,format!("Основная сумма {principal_kopecks} коп. и проценты {interest_kopecks} коп. за {days} дн."));
            Ok(EnrichmentResult::Return {
                principal_kopecks,
                days,
                interest_kopecks,
                total_kopecks,
            })
        })
    }
}

impl Display for EnrichmentResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Excluded { subpoint } => write!(
                f,
                "Возврат в качестве неосновательного обогащения исключён по подп. {subpoint} ст. 1109."
            ),
            Self::Return { total_kopecks, .. } => {
                write!(f, "С учётом процентов — {total_kopecks} коп.")
            }
        }
    }
}
