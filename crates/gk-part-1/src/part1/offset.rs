//! Односторонний зачёт двух однородных денежных требований по ст. 410–412.
//! См. [пп. 10–18 Пленума ВС РФ от 11.06.2020 № 6](https://vsrf.ru/files/29015/#page=5)
//! и [п. 24 Пленума ВС РФ от 21.12.2017 № 54](https://www.vsrf.ru/files/26274/#page=8).
//!
//! Активное требование принадлежит заявителю, пассивное предъявлено к нему.
//! Даты готовности к исполнению и факт истечения давности определяются отдельно.

use std::fmt::{self, Display};

use chrono::NaiveDate;
use legal_core::{Issue, IssueKind, Provision, Report, Trace};
use serde::{Deserialize, Serialize};

use super::RULES;

const GENERAL: Provision = Provision::article(410);
const BAN: Provision = Provision::article(411);
const ASSIGNED: Provision = Provision::article(412);

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Statement {
    /// Включая юридически состоявшуюся доставку по ст. 165.1.
    ReceivedOn(NaiveDate),
    Undelivered,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Relationship {
    /// Стороны были кредитором и должником друг друга с возникновения требований.
    Reciprocal,
    /// Нет встречности, специального основания для зачёта тоже нет.
    Unrelated,
    /// Пассивное требование уступлено. Заявитель имеет требование к цеденту
    /// и заявляет о зачёте новому кредитору после уведомления об уступке.
    Assigned {
        /// Когда возникло основание требования к прежнему кредитору.
        active_basis_on: NaiveDate,
        /// День получения уведомления о состоявшемся переходе права.
        notified_on: NaiveDate,
    },
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Prohibition {
    None,
    LifeOrHealth,
    /// Требование о пожизненном содержании.
    Maintenance,
    Alimony,
    Statutory,
    Contractual,
}

impl Prohibition {
    fn reason(&self) -> Option<&'static str> {
        Some(match self {
            Self::None => return None,
            Self::LifeOrHealth => "требование о возмещении вреда жизни или здоровью",
            Self::Maintenance => "требование о пожизненном содержании",
            Self::Alimony => "требование о взыскании алиментов",
            Self::Statutory => "отдельный запрет закона",
            Self::Contractual => "договорный запрет",
        })
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Due {
    Fixed(NaiveDate),
    OnDemand,
    Unspecified,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ActiveClaim {
    pub amount_kopecks: u64,
    pub arose_on: NaiveDate,
    pub due: Due,
    /// Давность оценена на момент заявления о зачёте с учётом главы 12.
    pub limitation_expired: bool,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct PassiveClaim {
    pub amount_kopecks: u64,
    /// Первый день, когда заявитель вправе исполнить свой долг. Если
    /// допускается досрочное исполнение, берётся первый день такой возможности.
    pub payable_from: NaiveDate,
    pub limitation_expired: bool,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Offset {
    /// Подтверждены два существующих однородных рублёвых требования и их суммы
    /// без конкурирующих платежей, издержек и процентов. Заявление охватывает
    /// весь меньший долг. Нет специальной процедуры, иных изменений сторон,
    /// кроме указанной уступки, и спорных внутридневных границ сроков.
    pub standard_case: bool,
    pub as_of: NaiveDate,
    pub statement: Statement,
    pub relationship: Relationship,
    pub prohibition: Prohibition,
    pub active: ActiveClaim,
    pub passive: PassiveClaim,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum OffsetStatus {
    Applied,
    Undelivered,
    NotReciprocal,
    Prohibited,
    TimeBarred,
    BasisTooLate,
    NotYetDue,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct OffsetResult {
    pub status: OffsetStatus,
    pub effective_on: Option<NaiveDate>,
    pub offset_kopecks: u64,
    pub active_remaining_kopecks: u64,
    pub passive_remaining_kopecks: u64,
}

impl Display for OffsetResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(day) = self.effective_on {
            write!(f, "Зачёт на {} коп. с {day}. ", self.offset_kopecks)?;
        } else {
            write!(f, "Зачёт не состоялся. ")?;
        }
        write!(
            f,
            "Остаток требования заявителя {} коп., его долга {} коп.",
            self.active_remaining_kopecks, self.passive_remaining_kopecks
        )
    }
}

impl Offset {
    pub fn evaluate(&self) -> Report<OffsetResult> {
        Report::evaluate(RULES, |trace| self.calculate(trace))
    }

    fn unchanged(&self, status: OffsetStatus) -> OffsetResult {
        OffsetResult {
            status,
            effective_on: None,
            offset_kopecks: 0,
            active_remaining_kopecks: self.active.amount_kopecks,
            passive_remaining_kopecks: self.passive.amount_kopecks,
        }
    }

    fn calculate(&self, trace: &mut Trace) -> Result<OffsetResult, Issue> {
        use OffsetStatus::*;
        if !self.standard_case {
            return Err(Issue::new(
                IssueKind::NeedsAssessment,
                GENERAL,
                "offset_scope",
                "Проверьте однородность двух рублёвых требований, объём заявления и применимость общего порядка. Несколько долгов, издержки и проценты требуют отдельного распределения по ст. 319 и 319.1.",
            ));
        }
        let active = &self.active;
        let passive = &self.passive;
        if active.amount_kopecks == 0 || passive.amount_kopecks == 0 || active.arose_on > self.as_of
        {
            return Err(Issue::new(
                IssueKind::InvalidInput,
                GENERAL,
                "offset_claims",
                "Нужны два положительных остатка и дата возникновения активного требования не позже даты проверки.",
            ));
        }
        trace.interpret(GENERAL, "Подтверждена однородность двух рублёвых требований. Проверяем зачёт заявителем своего требования против собственного долга.");
        let Statement::ReceivedOn(received) = self.statement else {
            trace.apply(
                GENERAL,
                "Заявление не доставлено. Одной готовности требований для зачёта недостаточно.",
            );
            return Ok(self.unchanged(Undelivered));
        };
        if received > self.as_of {
            return Err(Issue::new(
                IssueKind::InvalidInput,
                GENERAL,
                "offset_future_statement",
                "Доставка заявления указана позднее даты проверки.",
            ));
        }
        if received < active.arose_on {
            return Err(Issue::new(
                IssueKind::NeedsAssessment,
                GENERAL,
                "offset_future_claim",
                "При доставке заявления активного требования ещё не было. Применимость такого заявления требует отдельной оценки.",
            ));
        }
        trace.interpret(GENERAL, format!("Заявление доставлено {received} с учётом ст. 165.1 и п. 14 постановления Пленума ВС РФ № 6 от 11.06.2020."));
        if let Some(reason) = self.prohibition.reason() {
            trace.apply(
                BAN,
                format!("Зачёту препятствует {reason}. Остатки не меняются."),
            );
            return Ok(self.unchanged(Prohibited));
        }
        if active.limitation_expired {
            trace.interpret(BAN, "По требованию заявителя истекла давность. Зачёт не действует даже без возражения адресата по п. 18 постановления Пленума ВС РФ № 6 от 11.06.2020.");
            return Ok(self.unchanged(TimeBarred));
        }
        if passive.limitation_expired {
            trace.interpret(BAN, "Давность истекла лишь по пассивному требованию. По п. 18 постановления Пленума ВС РФ № 6 от 11.06.2020 это не препятствует зачёту.");
        } else {
            trace.apply(
                BAN,
                "Законных и договорных запретов и истечения давности не установлено.",
            );
        }
        let active_from = match active.due {
            Due::Fixed(due) => {
                let first = due.max(active.arose_on);
                trace.apply(GENERAL, format!("Активное требование возникло {}, срок исполнения {due}. Его можно зачесть с {first}.", active.arose_on));
                first
            }
            Due::OnDemand | Due::Unspecified => {
                trace.apply(GENERAL, format!("Срок не указан либо определён востребованием. Ожидать наступления фиксированного срока не требуется. Требование возникло {}.", active.arose_on));
                active.arose_on
            }
        };
        match self.relationship {
            Relationship::Unrelated => {
                trace.apply(
                    GENERAL,
                    "Требования не встречные и специального основания для зачёта нет.",
                );
                return Ok(self.unchanged(NotReciprocal));
            }
            Relationship::Reciprocal => trace.apply(
                GENERAL,
                "Заявитель и адресат одновременно кредиторы и должники друг друга.",
            ),
            Relationship::Assigned {
                active_basis_on,
                notified_on,
            } => {
                if active_basis_on > active.arose_on || notified_on > self.as_of {
                    return Err(Issue::new(
                        IssueKind::InvalidInput,
                        ASSIGNED,
                        "assignment_dates",
                        "Основание не может возникнуть позже самого требования, а уведомление не может быть позже даты проверки.",
                    ));
                }
                if notified_on >= received || active_basis_on == notified_on {
                    return Err(Issue::new(
                        IssueKind::NeedsAssessment,
                        ASSIGNED,
                        "assignment_order",
                        "Нужен порядок событий. Этот расчёт рассматривает доставку заявления новому кредитору после уведомления об уступке и разные даты уведомления и возникновения основания.",
                    ));
                }
                if active_basis_on > notified_on {
                    trace.interpret(ASSIGNED, format!("Основание возникло {active_basis_on}, после уведомления об уступке {notified_on}. Зачёт против нового кредитора исключён."));
                    return Ok(self.unchanged(BasisTooLate));
                }
                if active_from > received {
                    return Err(Issue::new(
                        IssueKind::NeedsAssessment,
                        ASSIGNED,
                        "assignment_early",
                        "Заявление новому кредитору доставлено до наступления срока активного требования. Проверьте возможность нового заявления после наступления срока по п. 24 постановления Пленума ВС РФ от 21.12.2017 № 54.",
                    ));
                }
                trace.interpret(ASSIGNED, format!("Основание требования к прежнему кредитору существовало {active_basis_on}, до уведомления {notified_on}. На дату заявления срок уже позволяет зачёт по п. 24 постановления Пленума ВС РФ от 21.12.2017 № 54."));
            }
        }
        let day = active_from.max(passive.payable_from);
        trace.interpret(GENERAL, format!("Свой долг можно было бы исполнить с {}, включая допустимое досрочное исполнение. Более поздняя из дат готовности двух требований — {day} по пп. 13 и 15 постановления Пленума ВС РФ от 11.06.2020 № 6.", passive.payable_from));
        if day > self.as_of {
            trace.apply(
                GENERAL,
                format!(
                    "На {} срок ещё не наступил. Зачёт пока не изменил суммы долгов.",
                    self.as_of
                ),
            );
            return Ok(self.unchanged(NotYetDue));
        }
        let amount = active.amount_kopecks.min(passive.amount_kopecks);
        let result = OffsetResult {
            status: Applied,
            effective_on: Some(day),
            offset_kopecks: amount,
            active_remaining_kopecks: active.amount_kopecks - amount,
            passive_remaining_kopecks: passive.amount_kopecks - amount,
        };
        trace.apply(GENERAL, format!("С {day} погашается меньшая сумма {amount} коп. Требование заявителя {} − {amount} = {} коп. Его долг {} − {amount} = {} коп.",
            active.amount_kopecks, result.active_remaining_kopecks,
            passive.amount_kopecks, result.passive_remaining_kopecks));
        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use legal_core::Outcome;

    fn day(n: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2025, 3, n).unwrap()
    }

    fn input() -> Offset {
        Offset {
            standard_case: true,
            as_of: day(22),
            statement: Statement::ReceivedOn(day(19)),
            relationship: Relationship::Reciprocal,
            prohibition: Prohibition::None,
            active: ActiveClaim {
                amount_kopecks: 300,
                arose_on: day(2),
                due: Due::Fixed(day(14)),
                limitation_expired: false,
            },
            passive: PassiveClaim {
                amount_kopecks: 250,
                payable_from: day(10),
                limitation_expired: false,
            },
        }
    }

    fn result(input: &Offset) -> OffsetResult {
        match input.evaluate().outcome {
            Outcome::Resolved(result) => result,
            Outcome::Unresolved(issue) => panic!("Неожиданная остановка расчёта {issue:?}"),
        }
    }

    fn issue(input: &Offset) -> Issue {
        match input.evaluate().outcome {
            Outcome::Unresolved(issue) => issue,
            Outcome::Resolved(result) => panic!("Неожиданный зачёт {result:?}"),
        }
    }

    #[test]
    fn effective_before_notice_on_later_eligible_day() {
        let input = input();
        assert_eq!(
            result(&input),
            OffsetResult {
                status: OffsetStatus::Applied,
                effective_on: Some(day(14)),
                offset_kopecks: 250,
                active_remaining_kopecks: 50,
                passive_remaining_kopecks: 0
            }
        );
        assert!(input.evaluate().to_string().contains("300 − 250 = 50"));
    }

    #[test]
    fn delivery_is_required_even_if_both_dates_have_passed() {
        let mut request = input();
        request.statement = Statement::Undelivered;
        assert_eq!(
            result(&request),
            OffsetResult {
                status: OffsetStatus::Undelivered,
                effective_on: None,
                offset_kopecks: 0,
                active_remaining_kopecks: 300,
                passive_remaining_kopecks: 250
            }
        );
    }

    #[test]
    fn early_notice_takes_effect_only_after_both_dates() {
        let mut request = input();
        request.statement = Statement::ReceivedOn(day(5));
        request.passive.payable_from = day(21);
        request.as_of = day(20);
        assert_eq!(result(&request).status, OffsetStatus::NotYetDue);
        request.as_of = day(21);
        assert_eq!(result(&request).effective_on, Some(day(21)));
        request.active.due = Due::Fixed(day(22));
        assert_eq!(result(&request).status, OffsetStatus::NotYetDue);
        request.as_of = day(22);
        assert_eq!(result(&request).effective_on, Some(day(22)));
    }

    #[test]
    fn no_fixed_date_and_large_amounts() {
        let mut request = input();
        request.active.amount_kopecks = 1;
        request.passive.amount_kopecks = u64::MAX;
        for due in [Due::OnDemand, Due::Unspecified] {
            request.active.due = due;
            let report = result(&request);
            assert_eq!(report.effective_on, Some(day(10)));
            assert_eq!(report.active_remaining_kopecks, 0);
            assert_eq!(report.passive_remaining_kopecks, u64::MAX - 1);
        }
    }

    #[test]
    fn active_and_passive_limitation_have_different_effects() {
        let mut request = input();
        request.passive.limitation_expired = true;
        assert_eq!(result(&request).status, OffsetStatus::Applied);
        request.active.limitation_expired = true;
        assert_eq!(result(&request).status, OffsetStatus::TimeBarred);
        assert_eq!(result(&request).offset_kopecks, 0);
    }

    #[test]
    fn no_reciprocity_and_each_statutory_or_contractual_ban() {
        let mut request = input();
        request.relationship = Relationship::Unrelated;
        assert_eq!(result(&request).status, OffsetStatus::NotReciprocal);
        request.relationship = Relationship::Reciprocal;
        for prohibition in [
            Prohibition::LifeOrHealth,
            Prohibition::Maintenance,
            Prohibition::Alimony,
            Prohibition::Statutory,
            Prohibition::Contractual,
        ] {
            request.prohibition = prohibition;
            assert_eq!(result(&request).status, OffsetStatus::Prohibited);
            assert_eq!(result(&request).passive_remaining_kopecks, 250);
        }
    }

    #[test]
    fn earlier_basis_can_mature_after_assignment_notification() {
        let mut request = input();
        request.relationship = Relationship::Assigned {
            active_basis_on: day(1),
            notified_on: day(7),
        };
        assert_eq!(result(&request).effective_on, Some(day(14)));
        request.statement = Statement::ReceivedOn(day(12));
        assert_eq!(issue(&request).code, "assignment_early");
    }

    #[test]
    fn assignment_uses_basis_date_not_just_claim_date() {
        let mut request = input();
        request.active.arose_on = day(9);
        request.relationship = Relationship::Assigned {
            active_basis_on: day(8),
            notified_on: day(7),
        };
        assert_eq!(result(&request).status, OffsetStatus::BasisTooLate);
        request.relationship = Relationship::Assigned {
            active_basis_on: day(7),
            notified_on: day(7),
        };
        assert_eq!(issue(&request).kind, IssueKind::NeedsAssessment);
        request.relationship = Relationship::Assigned {
            active_basis_on: day(6),
            notified_on: day(7),
        };
        assert_eq!(result(&request).status, OffsetStatus::Applied);
    }

    #[test]
    fn validates_dates_and_ordinary_case() {
        let mut request = input();
        request.standard_case = false;
        assert_eq!(issue(&request).kind, IssueKind::NeedsAssessment);
        request.standard_case = true;
        request.statement = Statement::ReceivedOn(day(26));
        assert_eq!(issue(&request).code, "offset_future_statement");
        request.statement = Statement::ReceivedOn(day(1));
        assert_eq!(issue(&request).code, "offset_future_claim");
        request.active.amount_kopecks = 0;
        assert_eq!(issue(&request).code, "offset_claims");
    }

    #[test]
    fn assignment_json_checks_nested_fields() {
        let mut data = serde_json::to_value(input()).unwrap();
        data["relationship"] = serde_json::json!({"assigned": {
            "active_basis_on": "2025-03-01", "notified_on": "2025-03-05"
        }});
        assert_eq!(data["statement"]["received_on"], "2025-03-19");
        assert_eq!(data["active"]["due"]["fixed"], "2025-03-14");
        assert!(serde_json::from_value::<Offset>(data.clone()).is_ok());
        data["relationship"]["assigned"]["unknown"] = true.into();
        assert!(serde_json::from_value::<Offset>(data).is_err());
    }
}
