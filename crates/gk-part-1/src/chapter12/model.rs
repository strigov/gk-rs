use crate::chapter11::{Calendar, Period};
use chrono::NaiveDate as Date;
use legal_core::Fact;
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display};

/// Одно требование к одному ответчику. Время оценки задаётся явно.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub as_of: Date,
    #[serde(default)]
    pub claim: Claim,
    pub start: Option<Start>,
    pub special: Option<Special>,
    /// Попытка изменить давность соглашением сторон, ст. 198.
    pub agreed_period: Option<Period>,
    #[serde(default)]
    pub cap: Cap,
    #[serde(default)]
    pub events: Vec<Event>,
    #[serde(default)]
    pub motion: Motion,
    pub restoration: Option<Restoration>,
    #[serde(default)]
    pub calendar: Calendar,
}

impl Request {
    pub fn new(as_of: Date, start: Start) -> Self {
        Self {
            as_of,
            start: Some(start),
            claim: Claim::default(),
            special: None,
            agreed_period: None,
            cap: Cap::default(),
            events: vec![],
            motion: Motion::default(),
            restoration: None,
            calendar: Calendar::default(),
        }
    }
}

/// Квалификация требования устанавливается до расчёта.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Claim {
    Ordinary {},
    Accessory {
        main: MainClaim,
    },
    PersonalRights {},
    BankDeposit {},
    LifeOrHealth {
        right_arose: Date,
        filed_on: Option<Date>,
        #[serde(default)]
        terrorism_exception: bool,
    },
    /// Владелец сохранил владение, требует устранить нарушение.
    Negatory {},
    StatutoryExemption {
        law: String,
    },
    /// В пределах предмета постановления КС РФ от 31.10.2024 № 49-П.
    AntiCorruptionRecovery {},
}

impl Default for Claim {
    fn default() -> Self {
        Self::Ordinary {}
    }
}

/// Установленный результат отдельной проверки главного требования.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MainClaim {
    Current,
    Expired,
    WritDeadlineMissed,
}

/// Входные даты обязанности уже учитывают правила её исполнения и все переносы.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Start {
    Knowledge {
        violation_on: Date,
        #[serde(default)]
        violation_known: Fact<Date>,
        #[serde(default)]
        defendant_known: Fact<Date>,
    },
    Fixed {
        due_on: Date,
    },
    Demand {
        incurred_on: Date,
        demanded_on: Date,
        grace_until: Option<Date>,
    },
    AwaitingDemand {
        incurred_on: Date,
    },
    Recourse {
        performed_on: Date,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Special {
    pub law: String,
    pub period: Period,
}

/// Исключения из общего десятилетнего предела по п. 2 ст. 196.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Cap {
    #[default]
    Standard,
    CounterTerrorism,
    ReligiousProperty,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Motion {
    #[default]
    Unknown,
    Absent,
    /// Заявление надлежащего лица до вынесения решения.
    Timely,
    Late,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Event {
    PartyChange {
        on: Date,
    },
    /// Признание именно рассматриваемого долга или его самостоятельной части.
    Recognition {
        on: Date,
        #[serde(default)]
        established: Fact<bool>,
        #[serde(default)]
        written: Fact<bool>,
    },
    /// Отдельно проверяем право требовать исполненное обратно по п. 1 ст. 206.
    Performance {
        on: Date,
    },
    Suspension {
        from: Date,
        resumed_on: Option<Date>,
        ground: Ground,
    },
    /// Юридически значимая досудебная процедура. При отсутствии срока применяются шесть месяцев.
    Pretrial {
        from: Date,
        limit: Option<Period>,
        ended_on: Option<Date>,
    },
    Court {
        filed_on: Date,
        outcome: CourtOutcome,
    },
}

impl Event {
    pub(super) fn date(&self) -> Date {
        match *self {
            Self::PartyChange { on } | Self::Recognition { on, .. } | Self::Performance { on } => {
                on
            }
            Self::Suspension { from, .. } | Self::Pretrial { from, .. } => from,
            Self::Court { filed_on, .. } => filed_on,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Ground {
    ForceMajeure,
    ArmedForcesUnderMartialLaw,
    Moratorium,
    LegalActSuspended,
}

/// Указываются юридически значимые даты возобновления течения срока.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum CourtOutcome {
    Pending {},
    Returned {},
    LeftWithoutReview {
        effective_on: Date,
        claimant_fault: bool,
    },
    CriminalClaim {
        verdict_effective_on: Option<Date>,
    },
    OrderCancelled {
        on: Date,
    },
    /// Прекращение по основаниям п. 18 постановления Пленума ВС РФ № 43.
    Terminated {
        effective_on: Date,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Restoration {
    pub claimant: Claimant,
    pub reason: String,
    pub from: Date,
    pub through: Date,
    #[serde(default)]
    pub decision: Decision,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Claimant {
    Citizen,
    Business,
    LegalEntity,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Decision {
    #[default]
    Pending,
    Granted,
    Denied,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Exempt,
    NotStarted,
    Running,
    Suspended,
    InCourt,
    Expired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CourtEffect {
    NoLimitationDefense,
    MotionUnknown,
    CannotApplyExOfficio,
    GroundForDenial,
    NeedsJudicialAssessment,
    Restored,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Assessment {
    pub as_of: Date,
    pub status: Status,
    /// Первый день последнего периода с учётом признаний.
    pub starts_on: Option<Date>,
    /// После изменения течения срока, до ст. 193.
    pub nominal_last_day: Option<Date>,
    /// Включительно. Нет при незавершённой паузе либо неизвестном календаре будущего.
    pub last_day: Option<Date>,
    pub court_effect: CourtEffect,
    pub unilateral_actions_barred: bool,
    /// Даты исполнений, возврат которых исключён по п. 1 ст. 206.
    pub non_returnable: Vec<Date>,
    /// Предел взыскания за прошлое время по ст. 208 для вреда жизни или здоровью.
    pub compensation_from: Option<Date>,
}

impl Display for Assessment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self.status {
            Status::Exempt => "исковая давность не применяется",
            Status::NotStarted => "течение давности не началось",
            Status::Running => "срок не истёк",
            Status::Suspended => "течение срока приостановлено",
            Status::InCourt => "идёт судебная защита, срок не течёт",
            Status::Expired => "срок истёк",
        };
        write!(f, "На {} {text}.", self.as_of)?;
        if let Some(last) = self.last_day {
            write!(f, " Последний день — {last} включительно.")?;
        } else if let Some(day) = self.nominal_last_day {
            write!(f, " Дата до проверки рабочего дня — {day}.")?;
        }
        if let Some(day) = self.compensation_from {
            write!(f, " Предел за прошлое время — с {day}.")?;
        }
        f.write_str(match self.court_effect {
            CourtEffect::NoLimitationDefense => "",
            CourtEffect::MotionUnknown => " Неизвестно, заявлено ли о давности.",
            CourtEffect::CannotApplyExOfficio => {
                " Суд не применяет давность по собственной инициативе."
            }
            CourtEffect::GroundForDenial => " Есть основание для отказа в иске по давности.",
            CourtEffect::NeedsJudicialAssessment => " Вопрос восстановления решает суд.",
            CourtEffect::Restored => " Суд восстановил срок.",
        })
    }
}
