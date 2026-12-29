//! Возрастная дееспособность при сделке, которую гражданин совершает лично.
//! Проверка охватывает действующую редакцию ГК. Правомерность самой сделки,
//! соблюдение её формы, полномочия представителя и разрешение органа опеки
//! проверяются отдельно. Возраст и статус сообщаются на момент сделки.
use super::{
    RULES,
    catalog::{Answer, Uncertainty},
};
use legal_core::{Issue, IssueKind, Provision, Report, Trace};
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Capacity {
    /// Число полных лет, юридически достигнутых на момент сделки.
    pub age: u8,
    pub status: CapacityStatus,
    pub transaction: Transaction,
    /// По умолчанию проверяется возможность будущей сделки.
    #[serde(default)]
    pub completed: bool,
    #[serde(default)]
    pub consent: Consent,
    /// Распространяется ли судебное ограничение именно на это распоряжение доходом.
    #[serde(default)]
    pub income_restricted: Option<Answer>,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CapacityStatus {
    /// Нет действующих исключений из общего режима по возрасту.
    Ordinary,
    Married,
    Divorced,
    /// Брак признан недействительным, но полной дееспособности лицо не утратило.
    AnnulledRetained,
    /// Наступил указанный судом момент утраты полной дееспособности.
    AnnulledLost,
    /// Уже есть действующее решение органа опеки или суда об эмансипации.
    Emancipated,
    /// Ограничение по статье 30. Для пункта 4 статьи 26 есть отдельное поле.
    Restricted,
    Incapacitated,
    Unknown,
    Disputed,
}

/// Вид сделки устанавливается до расчёта. Если ни одно исключение не подходит,
/// выбирают Other. При спорной квалификации используют Disputed.
#[derive(Debug, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Transaction {
    SmallHousehold,
    /// Бесплатное получение выгоды без нотариального удостоверения и госрегистрации.
    FreeBenefit,
    /// Средства получены от представителя либо с его согласия и тратятся
    /// на указанную цель или предоставлены для свободного распоряжения.
    ProvidedFunds,
    OwnIncome,
    /// Осуществление собственных прав автора на охраняемый результат.
    AuthorRights,
    /// Внесение собственного вклада или распоряжение им в соответствии с законом.
    Deposit,
    OpenBankAccount,
    Other,
    Unknown,
    Disputed,
}

/// Согласие законных представителей на конкретную сделку.
#[derive(Debug, Default, Clone, Copy, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Consent {
    Written,
    /// Последующее письменное одобрение.
    ApprovedLater,
    None,
    #[default]
    Unknown,
    Disputed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CapacityLevel {
    UnderSix,
    SixToThirteen,
    FourteenToSeventeen,
    Full,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum TransactionEffect {
    Independent,
    RepresentativeRequired,
    ConsentRequired,
    WithConsent,
    ApprovedLater,
    Void,
    Voidable,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct CapacityResult {
    pub level: CapacityLevel,
    pub effect: TransactionEffect,
}

impl Display for CapacityResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use TransactionEffect::*;
        f.write_str(match self.effect {
            Independent => "По возрасту сделку можно совершить самостоятельно.",
            RepresentativeRequired => "От имени ребёнка должен действовать законный представитель.",
            ConsentRequired => "Требуется письменное согласие законных представителей.",
            WithConsent => "Необходимое письменное согласие получено.",
            ApprovedLater => {
                "Последующее письменное одобрение устраняет отсутствие согласия по возрасту."
            }
            Void => "Сделка ничтожна. Возможность признания действительной проверяет суд.",
            Voidable => "Сделка оспорима. Признать её недействительной может суд.",
        })
    }
}

fn point(article: u16, paragraph: u8) -> Provision {
    Provision::article(article).point(paragraph)
}

impl Capacity {
    pub fn evaluate(&self) -> Report<CapacityResult> {
        Report::evaluate(RULES, |trace| {
            let level = self.level(trace)?;
            if !self.completed && self.consent == Consent::ApprovedLater {
                return Err(Issue::new(
                    IssueKind::InvalidInput,
                    point(26, 1),
                    "approval_before_transaction",
                    "Последующее одобрение невозможно до совершения сделки.",
                ));
            }
            let effect = match level {
                CapacityLevel::Full => {
                    if self.age < 18 {
                        trace.apply(point(175, 2), "К полностью дееспособному несовершеннолетнему статья 175 не применяется.");
                        if self.transaction == Transaction::OpenBankAccount {
                            trace.apply(point(26, 5), "Для открытия счёта действует исключение при полной дееспособности.");
                        }
                    }
                    TransactionEffect::Independent
                }
                CapacityLevel::UnderSix | CapacityLevel::SixToThirteen => self.child(trace)?,
                CapacityLevel::FourteenToSeventeen => self.teenager(trace)?,
            };
            Ok(CapacityResult { level, effect })
        })
    }

    fn level(&self, trace: &mut Trace) -> Result<CapacityLevel, Issue> {
        use CapacityStatus::*;
        trace.apply(
            point(21, 1),
            format!(
                "Полных лет на момент сделки — {}. Общая граница полной дееспособности — 18 лет.",
                self.age
            ),
        );
        match self.status {
            Incapacitated | Restricted => {
                let article = if self.status == Incapacitated { 29 } else { 30 };
                return Err(Issue::new(
                    IssueKind::NeedsAssessment, Provision::article(article), "court_capacity",
                    "Есть судебное решение о дееспособности. Требуется проверить специальный режим и содержание решения.",
                ));
            }
            Unknown | Disputed => return Err(Issue::new(
                if self.status == Unknown { IssueKind::MissingFacts } else { IssueKind::NeedsAssessment },
                point(21, 1), "capacity_status", "Установите статус дееспособности на момент сделки.",
            )),
            Emancipated if self.age < 16 => return Err(Issue::new(
                IssueKind::InvalidInput, point(27, 1), "early_emancipation",
                "Для эмансипации требуется достичь 16 лет.",
            )),
            _ if self.age >= 18 => return Ok(CapacityLevel::Full),
            Emancipated => {
                trace.apply(point(27, 1), "Есть решение об эмансипации. Самого факта работы или предпринимательства для полной дееспособности недостаточно.");
                trace.apply(point(27, 2), "Родители, усыновители и попечитель не отвечают по обязательствам эмансипированного.");
                return Ok(CapacityLevel::Full);
            }
            Married | Divorced | AnnulledRetained => {
                trace.apply(point(21, 2), match self.status {
                    Married => "Полная дееспособность возникла с законным вступлением в брак.",
                    Divorced => "Расторжение брака сохраняет полученную в браке полную дееспособность.",
                    _ => "Брак признан недействительным, но к моменту сделки утрата дееспособности по решению суда не наступила.",
                });
                return Ok(CapacityLevel::Full);
            }
            AnnulledLost => trace.apply(point(21, 2), "Брак признан недействительным. К моменту сделки уже наступила определённая судом утрата полной дееспособности."),
            Ordinary => {}
        }
        Ok(match self.age {
            0..=5 => CapacityLevel::UnderSix,
            6..=13 => CapacityLevel::SixToThirteen,
            _ => CapacityLevel::FourteenToSeventeen,
        })
    }

    fn child(&self, trace: &mut Trace) -> Result<TransactionEffect, Issue> {
        trace.apply(point(28, 1), "Ребёнку нет 14 лет. По общему правилу за него действуют родители, усыновители или опекун. Одного согласия недостаточно.");
        if self.age < 6 {
            trace.apply(
                point(28, 2),
                "До шести лет исключения для самостоятельных сделок не действуют.",
            );
        } else if self.transaction.child_exception(trace)? {
            trace.apply(point(172, 3), "К разрешённой самостоятельной сделке малолетнего правило о ничтожности не применяется.");
            trace.apply(point(28, 3), "По сделке отвечают родители, усыновители или опекуны, если не докажут отсутствие своей вины в нарушении обязательства.");
            return Ok(TransactionEffect::Independent);
        }
        if !self.completed {
            return Ok(TransactionEffect::RepresentativeRequired);
        }
        trace.apply(point(172, 1), "Ребёнок совершил сделку лично за пределами разрешённых исключений. Применяются правила пункта 1 статьи 171 о последствиях.");
        trace.apply(point(172, 2), "Если сделка выгодна ребёнку, родители, усыновители или опекун вправе просить суд признать её действительной в его интересах.");
        Ok(TransactionEffect::Void)
    }

    fn teenager(&self, trace: &mut Trace) -> Result<TransactionEffect, Issue> {
        use Transaction::*;
        let independent = match self.transaction {
            OwnIncome => {
                trace.apply(point(26, 2), "Для самостоятельного распоряжения заработком, стипендией или иным доходом проверяем судебное ограничение.");
                match self.income_restricted {
                    Some(Answer::Established(false)) => {
                        trace.apply(
                            point(26, 4),
                            "Судебное ограничение на это распоряжение доходом не распространяется.",
                        );
                        true
                    }
                    None | Some(Answer::Uncertain(Uncertainty::Unknown)) => {
                        return Err(Issue::new(
                            IssueKind::MissingFacts,
                            point(26, 4),
                            "income_order",
                            "Укажите, ограничил ли суд самостоятельное распоряжение этим доходом.",
                        ));
                    }
                    _ => {
                        return Err(Issue::new(
                            IssueKind::NeedsAssessment,
                            point(26, 4),
                            "income_order",
                            "Нужно проверить содержание и пределы судебного ограничения распоряжения доходом.",
                        ));
                    }
                }
            }
            AuthorRights => {
                trace.apply(point(26, 2), "С 14 лет можно самостоятельно осуществлять права автора собственного охраняемого результата.");
                true
            }
            Deposit => {
                trace.apply(point(26, 2), "С 14 лет разрешены внесение вкладов и распоряжение ими в соответствии с законом. Открытие банковского счёта проверяется отдельно.");
                true
            }
            OpenBankAccount => {
                trace.apply(point(26, 5), "Для открытия банковского счёта в возрасте 14–17 лет без полной дееспособности требуется согласие законных представителей.");
                false
            }
            _ => {
                trace.apply(point(26, 2), "С 14 до 18 лет сохраняется возможность самостоятельно совершать сделки из пункта 2 статьи 28.");
                self.transaction.child_exception(trace)?
            }
        };
        let effect = if independent {
            TransactionEffect::Independent
        } else {
            self.with_consent(trace)?
        };
        if self.completed && effect != TransactionEffect::Voidable {
            trace.apply(
                point(26, 3),
                "За такую сделку подросток несёт имущественную ответственность самостоятельно.",
            );
        }
        Ok(effect)
    }

    fn with_consent(&self, trace: &mut Trace) -> Result<TransactionEffect, Issue> {
        let p = point(26, 1);
        trace.apply(p, "Сделка не входит в перечень самостоятельных. Проверяем письменное согласие родителей, усыновителей или попечителя.");
        match self.consent {
            Consent::Written => {
                trace.apply(p, "Есть письменное согласие на конкретную сделку.");
                Ok(TransactionEffect::WithConsent)
            }
            Consent::ApprovedLater if self.transaction == Transaction::OpenBankAccount => {
                Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    point(26, 5),
                    "bank_approval",
                    "Выдано только последующее одобрение. Нужно отдельно оценить соблюдение требования о согласии при открытии счёта.",
                ))
            }
            Consent::ApprovedLater => {
                trace.apply(
                    p,
                    "Представители письменно одобрили уже совершённую сделку.",
                );
                Ok(TransactionEffect::ApprovedLater)
            }
            _ if !self.completed => Ok(TransactionEffect::ConsentRequired),
            Consent::None => {
                trace.apply(point(175, 1), "Обязательного согласия и последующего одобрения нет. Оспорить сделку в суде могут родители, усыновители или попечитель.");
                Ok(TransactionEffect::Voidable)
            }
            Consent::Unknown | Consent::Disputed => Err(Issue::new(
                if self.consent == Consent::Unknown {
                    IssueKind::MissingFacts
                } else {
                    IssueKind::NeedsAssessment
                },
                p,
                "consent",
                "Установите наличие письменного согласия или последующего одобрения.",
            )),
        }
    }
}

impl Transaction {
    fn child_exception(self, trace: &mut Trace) -> Result<bool, Issue> {
        let p = point(28, 2);
        let reason = match self {
            Self::SmallHousehold => "Сделка квалифицирована как мелкая бытовая.",
            Self::FreeBenefit => {
                "Выгода получена безвозмездно, нотариальная форма и государственная регистрация не нужны."
            }
            Self::ProvidedFunds => {
                "Средства предоставлены представителем или с его согласия. Пределы распоряжения соблюдены."
            }
            Self::Disputed | Self::Unknown => {
                return Err(Issue::new(
                    if self == Self::Unknown {
                        IssueKind::MissingFacts
                    } else {
                        IssueKind::NeedsAssessment
                    },
                    p,
                    "transaction_type",
                    "Установите вид сделки для проверки исключений.",
                ));
            }
            _ => {
                trace.apply(
                    p,
                    "Заявленный вид сделки не относится к разрешённым для возраста 6–13 лет.",
                );
                return Ok(false);
            }
        };
        trace.apply(p, reason);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use TransactionEffect::*;
    use legal_core::Outcome;

    fn case(age: u8, transaction: Transaction) -> Capacity {
        Capacity {
            age,
            status: CapacityStatus::Ordinary,
            transaction,
            completed: true,
            consent: Consent::None,
            income_restricted: None,
        }
    }

    fn outcome(q: &Capacity) -> CapacityResult {
        let report = q.evaluate();
        let Outcome::Resolved(result) = report.outcome else {
            panic!("{report}")
        };
        result
    }

    fn issue(q: &Capacity, kind: IssueKind) {
        let report = q.evaluate();
        let Outcome::Unresolved(ref issue) = report.outcome else {
            panic!("{report}")
        };
        assert_eq!(issue.kind, kind);
        assert!(!report.steps.is_empty());
    }

    #[test]
    fn ordinary_transaction_across_age_boundaries() {
        use CapacityLevel::*;
        for (age, level, effect) in [
            (0, UnderSix, Void),
            (5, UnderSix, Void),
            (6, SixToThirteen, Void),
            (13, SixToThirteen, Void),
            (14, FourteenToSeventeen, Voidable),
            (17, FourteenToSeventeen, Voidable),
            (18, Full, Independent),
        ] {
            assert_eq!(
                outcome(&case(age, Transaction::Other)),
                CapacityResult { level, effect }
            );
        }
    }

    #[test]
    fn article_28_exceptions_start_at_six_and_continue_after_fourteen() {
        for transaction in [
            Transaction::SmallHousehold,
            Transaction::FreeBenefit,
            Transaction::ProvidedFunds,
        ] {
            assert_eq!(outcome(&case(5, transaction)).effect, Void);
            for age in [6, 13, 14, 17] {
                let q = case(age, transaction);
                assert_eq!(outcome(&q).effect, Independent);
                let report = q.evaluate();
                let provision = if age < 14 {
                    point(172, 3)
                } else {
                    point(26, 2)
                };
                assert!(report.steps.iter().any(|s| s.provision == provision));
            }
        }
    }

    #[test]
    fn consent_does_not_replace_acting_for_a_child() {
        let mut q = case(13, Transaction::Other);
        q.consent = Consent::Written;
        q.completed = false;
        assert_eq!(outcome(&q).effect, RepresentativeRequired);
        q.completed = true;
        assert_eq!(outcome(&q).effect, Void);
        assert!(
            q.evaluate()
                .steps
                .iter()
                .any(|s| s.provision == point(172, 2))
        );
    }

    #[test]
    fn status_changes_do_not_follow_from_age_or_employment_alone() {
        let mut q = case(16, Transaction::OpenBankAccount);
        for status in [
            CapacityStatus::Married,
            CapacityStatus::Divorced,
            CapacityStatus::AnnulledRetained,
            CapacityStatus::Emancipated,
        ] {
            q.status = status;
            assert_eq!(outcome(&q).effect, Independent);
            assert!(
                q.evaluate()
                    .steps
                    .iter()
                    .any(|s| s.provision == point(175, 2))
            );
        }
        q.age = 15;
        issue(&q, IssueKind::InvalidInput);
        q.status = CapacityStatus::AnnulledLost;
        assert_eq!(outcome(&q).effect, Voidable);
        q.status = CapacityStatus::Ordinary;
        assert_eq!(outcome(&q).effect, Voidable);
    }

    #[test]
    fn deposit_and_bank_account_are_distinct() {
        assert_eq!(outcome(&case(13, Transaction::Deposit)).effect, Void);
        assert_eq!(outcome(&case(14, Transaction::Deposit)).effect, Independent);
        let mut q = case(14, Transaction::OpenBankAccount);
        assert_eq!(outcome(&q).effect, Voidable);
        q.consent = Consent::Written;
        assert_eq!(outcome(&q).effect, WithConsent);
        q.consent = Consent::ApprovedLater;
        issue(&q, IssueKind::NeedsAssessment);
        q.transaction = Transaction::Other;
        assert_eq!(outcome(&q).effect, ApprovedLater);
        q.completed = false;
        issue(&q, IssueKind::InvalidInput);
    }

    #[test]
    fn disputed_and_missing_facts_only_block_when_relevant() {
        let mut q = case(17, Transaction::Other);
        q.consent = Consent::Unknown;
        issue(&q, IssueKind::MissingFacts);
        q.consent = Consent::Disputed;
        issue(&q, IssueKind::NeedsAssessment);
        q.transaction = Transaction::AuthorRights;
        assert_eq!(outcome(&q).effect, Independent);
        q.transaction = Transaction::Disputed;
        issue(&q, IssueKind::NeedsAssessment);
        q.transaction = Transaction::Unknown;
        issue(&q, IssueKind::MissingFacts);
        q.age = 18;
        assert_eq!(outcome(&q).effect, Independent);
        for status in [
            CapacityStatus::Restricted,
            CapacityStatus::Incapacitated,
            CapacityStatus::Disputed,
        ] {
            q.status = status;
            issue(&q, IssueKind::NeedsAssessment);
        }
        q.status = CapacityStatus::Unknown;
        issue(&q, IssueKind::MissingFacts);
    }

    #[test]
    fn a_court_order_about_income_requires_its_actual_terms() {
        let mut q = case(14, Transaction::OwnIncome);
        issue(&q, IssueKind::MissingFacts);
        q.income_restricted = Some(Answer::Established(true));
        issue(&q, IssueKind::NeedsAssessment);
        q.income_restricted = Some(Answer::Established(false));
        assert_eq!(outcome(&q).effect, Independent);
        q.income_restricted = Some(Answer::Uncertain(Uncertainty::Disputed));
        issue(&q, IssueKind::NeedsAssessment);
    }

    #[test]
    fn planning_does_not_presuppose_an_already_invalid_transaction() {
        let q: Capacity = serde_json::from_str(
            r#"{"age":17,"status":"ordinary","transaction":"open_bank_account"}"#,
        )
        .unwrap();
        assert_eq!(outcome(&q).effect, ConsentRequired);
        assert_eq!(
            serde_json::to_value(outcome(&q)).unwrap()["effect"],
            "consent_required"
        );
        assert!(
            serde_json::from_str::<Capacity>(
                r#"{"age":17,"status":"ordinary","transaction":"other","consnt":"written"}"#
            )
            .is_err()
        );
    }
}
