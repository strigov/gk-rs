//! Специальные периоды, исчисляемые по общим правилам главы 11.
use super::RULES;
use crate::chapter11::{Action, Anchor, Calendar, Deadline, Period, Request, Source, Term};
use crate::chapter12;
use chrono::NaiveDate;
use legal_core::{Fact, Issue, IssueKind, Provision, Report};
use serde::{Deserialize, Serialize};
use std::{
    fmt::{self, Display},
    num::NonZeroU32,
};

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Basis {
    PartnershipConversion,
    CooperativeBalance,
    RestoreRecords,
    StrayAnimal,
    ImmovableShare,
    MovableShare,
    OnDemand,
    PledgePurchase,
    PledgeRetention,
    GuaranteeReview,
    Preliminary,
    CompelContract,
    OptionAcceptance,
    MandatoryOffer,
    DisagreementReply,
    ContractDispute,
    ChangeProposal,
}

const YEAR: Period = Period::Years {
    count: NonZeroU32::MIN,
};

fn days(n: u32) -> Period {
    Period::Days {
        count: NonZeroU32::new(n).expect("положительное число дней в законе"),
    }
}

impl Basis {
    fn rule(self) -> (Provision, Period, &'static str) {
        let a = Provision::article;
        match self {
            Self::PartnershipConversion => (
                a(81),
                Period::HalfYear {},
                "Преобразование полного товарищества в хозяйственное общество. Шесть месяцев с момента, когда остался единственный участник",
            ),
            Self::CooperativeBalance => (
                Provision::numbered("106.3", "2").expect("п. 2 ст. 106.3"),
                YEAR,
                "Внесение остатка пая. Год с регистрации производственного кооператива",
            ),
            Self::RestoreRecords => (
                a(148).point(4),
                Period::Months {
                    count: NonZeroU32::MIN,
                },
                "Восстановление записей о владельцах именных документарных бумаг. Месяц с истечения срока предъявления бумаг",
            ),
            Self::StrayAnimal => (
                a(230).point(1),
                days(3),
                "Заявление о безнадзорном домашнем животном, собственник или его местонахождение неизвестны. Три дня с задержания животного",
            ),
            Self::PledgePurchase => (
                Provision::numbered("350.2", "4").expect("п. 4 ст. 350.2"),
                days(10),
                "Покупка залогодержателем движимой вещи по соглашению с залогодателем. Десять дней с объявления торгов несостоявшимися",
            ),
            Self::PledgeRetention => (
                Provision::numbered("350.2", "5").expect("п. 5 ст. 350.2"),
                Period::Months {
                    count: NonZeroU32::MIN,
                },
                "Заявление об оставлении движимой вещи за собой. Месяц с объявления повторных торгов несостоявшимися",
            ),
            Self::GuaranteeReview => (
                a(375).point(2),
                days(5),
                "Рассмотрение требования гарантом. Пять дней со следующего дня после получения полного комплекта",
            ),
            Self::ImmovableShare => (
                a(250).point(2),
                Period::Months {
                    count: NonZeroU32::MIN,
                },
                "Выкуп доли в недвижимости. Месяц с извещения сособственника",
            ),
            Self::MovableShare => (
                a(250).point(2),
                days(10),
                "Выкуп доли в движимом имуществе. Десять дней с извещения сособственника",
            ),
            Self::OnDemand => (
                a(314).point(2),
                days(7),
                "Исполнение по востребованию. Семь дней с предъявления требования",
            ),
            Self::Preliminary => (
                a(429).point(4),
                YEAR,
                "Заключение основного договора. Год с заключения предварительного",
            ),
            Self::CompelContract => (
                a(429).point(5),
                Period::HalfYear {},
                "Требование о понуждении. Шесть месяцев с неисполнения обязанности заключить основной договор",
            ),
            Self::OptionAcceptance => (
                Provision::numbered("429.2", "2").expect("п. 2 ст. 429.2"),
                YEAR,
                "Акцепт безотзывной оферты. Год с начала предоставленного срока",
            ),
            Self::MandatoryOffer => (
                a(445).point(1),
                days(30),
                "Ответ обязанного адресата. Тридцать дней с получения оферты",
            ),
            Self::DisagreementReply => (
                a(445).point(2),
                days(30),
                "Ответ обязанного оферента. Тридцать дней с получения протокола разногласий",
            ),
            Self::ContractDispute => (
                a(446).point(2),
                Period::HalfYear {},
                "Передача спора в суд. Шесть месяцев с возникновения разногласий",
            ),
            Self::ChangeProposal => (
                a(452).point(2),
                days(30),
                "Ожидание ответа. Тридцать дней с получения предложения изменить или расторгнуть договор",
            ),
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct StatutoryPeriod {
    pub basis: Basis,
    pub standard_case: bool,
    pub anchor: NaiveDate,
    #[serde(default)]
    pub calendar: Calendar,
    #[serde(default)]
    pub action: Action,
}

impl StatutoryPeriod {
    pub fn evaluate(&self) -> Report<Deadline> {
        Report::evaluate(RULES, |trace| {
            let (p, period, why) = self.basis.rule();
            if !self.standard_case {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    p,
                    "special_period",
                    "Проверьте условия применения общего срока и наличие специальных правил.",
                ));
            }
            trace.apply(p, format!("{why}. Исходная дата — {}.", self.anchor));
            let mut calculation = Request::new(
                Source::Law,
                Term::Period {
                    from: Anchor::Date { date: self.anchor },
                    period,
                },
            );
            calculation.calendar = self.calendar;
            calculation.action = self.action;
            trace.include(calculation.evaluate())
        })
    }
}

/// Общая давность требования, срок исполнения которого определяется ст. 314.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct DemandClaim {
    pub standard_case: bool,
    pub incurred_on: NaiveDate,
    pub demanded_on: NaiveDate,
    pub as_of: NaiveDate,
    #[serde(default)]
    pub calendar: Calendar,
    #[serde(default)]
    pub events: Vec<chapter12::Event>,
    #[serde(default)]
    pub motion: chapter12::Motion,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct DemandAssessment {
    pub performance: Deadline,
    pub limitation: chapter12::Assessment,
}

impl DemandClaim {
    pub fn evaluate(&self) -> Report<DemandAssessment> {
        Report::evaluate(RULES, |trace| {
            let performance = trace.include(
                StatutoryPeriod {
                    basis: Basis::OnDemand,
                    standard_case: self.standard_case,
                    anchor: self.demanded_on,
                    calendar: self.calendar,
                    action: Action::DateOnly {},
                }
                .evaluate(),
            )?;
            let mut claim = chapter12::Request::new(
                self.as_of,
                chapter12::Start::Demand {
                    incurred_on: self.incurred_on,
                    demanded_on: self.demanded_on,
                    grace_until: Some(performance.last_day),
                },
            );
            claim.calendar = self.calendar;
            claim.events.clone_from(&self.events);
            claim.motion = self.motion;
            let limitation = trace.include(claim.evaluate())?;
            Ok(DemandAssessment {
                performance,
                limitation,
            })
        })
    }
}

impl Display for DemandAssessment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Последний день исполнения — {}.\n{}",
            self.performance.last_day, self.limitation
        )
    }
}

/// Срок доверенности без указания продолжительности. Отсутствие даты
/// на документе отличается от отсутствия у пользователя сведений о ней.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Power {
    pub issued: Fact<Option<NaiveDate>>,
    pub notarized: bool,
    pub for_abroad: bool,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum PowerLimit {
    Void,
    UntilRevocation,
    Year { nominal_last_day: NaiveDate },
}

impl Power {
    pub fn evaluate(&self) -> Report<PowerLimit> {
        Report::evaluate(RULES, |trace| {
            let p = Provision::article(186).point(1);
            let date = match self.issued {
                Fact::Known(None) => {
                    trace.apply(p, "На доверенности нет даты совершения.");
                    return Ok(PowerLimit::Void);
                }
                Fact::Unknown => {
                    return Err(Issue::new(
                        IssueKind::MissingFacts,
                        p,
                        "power_date_unknown",
                        "Проверьте наличие даты совершения.",
                    ));
                }
                Fact::Disputed => {
                    return Err(Issue::new(
                        IssueKind::NeedsAssessment,
                        p,
                        "power_date_disputed",
                        "Дата совершения оспаривается.",
                    ));
                }
                Fact::Known(Some(d)) => d,
            };
            trace.apply(
                p,
                format!("Доверенность совершена {date}. Срок в ней не указан."),
            );
            if self.notarized && self.for_abroad {
                trace.apply(
                    Provision::article(186).point(2),
                    "Нотариальная доверенность для действий за границей.",
                );
                return Ok(PowerLimit::UntilRevocation);
            }
            trace.apply(p,"Применяется годичный срок. Рассчитывается только календарная граница, основания прекращения по статье 188 проверяются отдельно.");
            Ok(PowerLimit::Year {
                nominal_last_day: YEAR.nominal_day(date, trace)?,
            })
        })
    }
}

impl Display for PowerLimit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Void => f.write_str("Доверенность ничтожна из-за отсутствия даты совершения."),
            Self::UntilRevocation => f.write_str("До отмены, если нет иных оснований прекращения."),
            Self::Year { nominal_last_day } => write!(
                f,
                "Номинальное окончание годичного срока — {nominal_last_day}."
            ),
        }
    }
}
