//! Обмен офертой и ответом. Все моменты должны быть в одной часовой зоне.
use super::RULES;
use crate::chapter11::{optional_time, read_time};
use chrono::NaiveDateTime;
use legal_core::{Issue, IssueKind, Provision, Report};
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display};

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Response {
    Acceptance,
    Counteroffer,
    Rejection,
}

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LateReaction {
    AcceptImmediately,
    NotifyDelayImmediately,
    NoImmediateNotice,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Formation {
    pub standard_case: bool,
    #[serde(deserialize_with = "read_time")]
    pub offer_received: NaiveDateTime,
    #[serde(default, deserialize_with = "optional_time")]
    pub offer_withdrawal_received: Option<NaiveDateTime>,
    /// Первый момент, с которого получение ответа будет просрочено.
    #[serde(deserialize_with = "read_time")]
    pub cutoff_exclusive: NaiveDateTime,
    pub response: Response,
    #[serde(deserialize_with = "read_time")]
    pub sent: NaiveDateTime,
    #[serde(deserialize_with = "read_time")]
    pub received: NaiveDateTime,
    #[serde(default, deserialize_with = "optional_time")]
    pub acceptance_withdrawal_received: Option<NaiveDateTime>,
    pub late_reaction: Option<LateReaction>,
    /// Своевременность отправки для ст. 442 с учётом способа доставки.
    pub dispatched_in_due_time: Option<bool>,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FormationResult {
    OfferWithdrawn,
    AcceptanceWithdrawn,
    NewOffer,
    Rejected,
    Late,
    Concluded,
}

impl Formation {
    pub fn evaluate(&self) -> Report<FormationResult> {
        use FormationResult::*;
        Report::evaluate(RULES, |trace| {
            let a = Provision::article;
            let offer = a(435).point(2);
            if !self.standard_case {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    a(433),
                    "special_formation",
                    "Нужна проверка формы, существенных условий или специальных требований к заключению договора.",
                ));
            }
            if self.sent < self.offer_received
                || self.received < self.sent
                || self.cutoff_exclusive <= self.offer_received
                || self.acceptance_withdrawal_received.is_some_and(|d| {
                    d < self.sent || !matches!(self.response, Response::Acceptance)
                })
                || (self.sent >= self.cutoff_exclusive && self.dispatched_in_due_time == Some(true))
            {
                return Err(Issue::new(
                    IssueKind::InvalidInput,
                    offer,
                    "formation_chronology",
                    "Противоречивые сведения об оферте, отправке, получении или отзыве акцепта.",
                ));
            }
            trace.apply(offer, format!("Оферта доставлена {}.", self.offer_received));
            if let Some(d) = self.offer_withdrawal_received {
                if d <= self.offer_received {
                    trace.apply(offer, format!("Отзыв доставлен {d}, не позже оферты."));
                    return Ok(OfferWithdrawn);
                }
                if d < self.cutoff_exclusive {
                    trace.apply(
                        a(436),
                        format!("Отзыв {d} последовал в период безотзывности оферты."),
                    );
                }
            }
            trace.apply(
                a(438).point(1),
                format!("Ответ отправлен {}, получен {}.", self.sent, self.received),
            );
            match self.response {
                Response::Counteroffer => {
                    trace.apply(a(443), "В ответе изменены условия.");
                    return Ok(NewOffer);
                }
                Response::Rejection => return Ok(Rejected),
                Response::Acceptance => {
                    trace.apply(a(438).point(1), "Согласие полное и безоговорочное.")
                }
            }
            if let Some(d) = self.acceptance_withdrawal_received {
                trace.apply(a(439),format!("Отзыв акцепта доставлен {d}. Учитывается, если доставлен не позднее акцепта."));
                if d <= self.received {
                    return Ok(AcceptanceWithdrawn);
                }
            }
            trace.apply(
                a(440),
                format!(
                    "Акцепт должен быть получен до {} (граница не включается).",
                    self.cutoff_exclusive
                ),
            );
            if self.received >= self.cutoff_exclusive {
                let late = a(442);
                match self.late_reaction {
                    Some(LateReaction::AcceptImmediately) => {
                        trace.apply(
                            late,
                            "Оферент немедленно сообщил, что принимает опоздавший акцепт.",
                        );
                        return Ok(Concluded);
                    }
                    Some(LateReaction::NotifyDelayImmediately) => {
                        trace.apply(late, "Оферент сразу уведомил об опоздании.");
                        return Ok(Late);
                    }
                    Some(LateReaction::NoImmediateNotice) => {
                        trace.apply(late, "Немедленного уведомления об опоздании не было.");
                        if self.sent >= self.cutoff_exclusive
                            || self.dispatched_in_due_time == Some(false)
                        {
                            trace.apply(late, "Ответ отправлен несвоевременно.");
                            return Ok(Late);
                        }
                        if self.dispatched_in_due_time.is_none() {
                            return Err(Issue::new(
                                IssueKind::NeedsAssessment,
                                late,
                                "delivery_time",
                                "Установите, была ли отправка своевременной с учётом способа доставки.",
                            ));
                        }
                        trace.apply(late, "Своевременно отправленный акцепт сохраняет силу.");
                    }
                    None => {
                        return Err(Issue::new(
                            IssueKind::MissingFacts,
                            late,
                            "late_reaction",
                            "Нужно указать реакцию оферента на опоздание.",
                        ));
                    }
                }
            }
            trace.apply(
                a(433).point(1),
                format!("Момент заключения договора — {}.", self.received),
            );
            Ok(Concluded)
        })
    }
}

impl Display for FormationResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::OfferWithdrawn => "Оферта считается неполученной.",
            Self::AcceptanceWithdrawn => "Акцепт считается неполученным.",
            Self::NewOffer => "Отказ от акцепта и новая оферта.",
            Self::Rejected => "Предложение отклонено.",
            Self::Late => "Акцепт опоздал. Заключение договора не установлено.",
            Self::Concluded => "Договор заключён.",
        })
    }
}
