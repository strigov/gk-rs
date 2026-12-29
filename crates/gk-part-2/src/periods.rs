//! Расчёт границы одного периода без квалификации последствий его пропуска.
use super::RULES;
use chrono::NaiveDate;
use gk_part_1::{
    chapter11::{Action, Anchor, Calendar, Period, Request, Source, Term},
    part1::working::working_day,
};
use legal_core::{Issue, IssueKind, Provision, Report};
use serde::{Deserialize, Serialize};
use std::{
    fmt::{self, Display},
    num::{NonZeroU8, NonZeroU32},
};

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    SupplyTerms,
    PublicSupplyDraft,
    ReplaceBuyer,
    LoanDemand,
    AccountBalance,
    LetterOfCredit,
    ChequeNotice,
    HiddenShortage,
    ExtraStorage,
    CommissionProperty,
    Winnings,
}

enum Unit {
    Calendar(u32),
    Working(u8),
}
impl Basis {
    fn rule(self) -> (Provision, Unit, &'static str) {
        use Unit::{Calendar as Days, Working};
        let a = Provision::article;
        match self {
            Self::SupplyTerms => (
                a(507).point(1),
                Days(30),
                "Согласование условий поставки или письменный отказ. Получение предложения об урегулировании",
            ),
            Self::PublicSupplyDraft => (
                a(529).point(2),
                Days(30),
                "Направление проекта договора поставки для публичных нужд. Получение поставщиком извещения о прикреплении",
            ),
            Self::ReplaceBuyer => (
                a(530).point(2),
                Days(30),
                "Действия заказчика при отказе покупателя. Получение уведомления от поставщика",
            ),
            Self::LoanDemand => (
                a(810).point(1),
                Days(30),
                "Возврат займа до востребования. Предъявление требования заимодавцем",
            ),
            Self::AccountBalance => (
                a(859).point(5),
                Days(7),
                "Выдача или перечисление остатка при расторжении договора счёта. Получение письменного заявления",
            ),
            Self::LetterOfCredit => (
                a(871).point(2),
                Working(5),
                "Предельный срок проверки документов по аккредитиву. Получение документов банком",
            ),
            Self::ChequeNotice => (
                a(884),
                Working(2),
                "Уведомление чекодержателем о неплатеже. Протест или равнозначный акт",
            ),
            Self::HiddenShortage => (
                a(911).point(2),
                Days(3),
                "Скрытая недостача при возврате со склада без совместной проверки. Получение товара",
            ),
            Self::ExtraStorage => (
                a(923).point(3),
                Days(30),
                "Дополнительное хранение невостребованной вещи в транспортной организации. Окончание основного срока",
            ),
            Self::CommissionProperty => (
                a(1004).point(2),
                Days(15),
                "Распоряжение имуществом комитента. Получение отказа комиссионера",
            ),
            Self::Winnings => (
                a(1063).point(4),
                Days(10),
                "Выдача выигрыша при отсутствии иного срока. Определение результатов",
            ),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct ContractPeriod {
    pub standard_case: bool,
    pub basis: Basis,
    pub anchor: NaiveDate,
    #[serde(default)]
    pub calendar: Calendar,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct Boundary {
    pub last_day: NaiveDate,
}

impl ContractPeriod {
    pub fn evaluate(&self) -> Report<Boundary> {
        Report::evaluate(RULES, |trace| {
            let (p, unit, reason) = self.basis.rule();
            if !self.standard_case {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    p,
                    "period_scope",
                    "Проверьте исходное событие, специальный срок и календарь.",
                ));
            }
            trace.apply(p, format!("{reason} — {}.", self.anchor));
            let last_day = match unit {
                Unit::Calendar(n) => {
                    trace.apply(p, format!("Продолжительность в календарных днях — {n}."));
                    let mut req = Request::new(
                        Source::Law,
                        Term::Period {
                            from: Anchor::Date { date: self.anchor },
                            period: Period::Days {
                                count: NonZeroU32::new(n).expect("положительный срок"),
                            },
                        },
                    );
                    req.calendar = self.calendar;
                    req.action = Action::DateOnly {};
                    trace.include(req.evaluate())?.last_day
                }
                Unit::Working(n) => {
                    trace.apply(p, format!("Продолжительность в рабочих днях — {n}."));
                    working_day(
                        self.anchor,
                        NonZeroU8::new(n).expect("положительный срок"),
                        self.calendar,
                        p,
                        trace,
                    )?
                }
            };
            Ok(Boundary { last_day })
        })
    }
}

impl Display for Boundary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Последний день периода — {} включительно.",
            self.last_day
        )
    }
}
