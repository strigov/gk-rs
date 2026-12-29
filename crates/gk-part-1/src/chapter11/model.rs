use chrono::{NaiveDate, NaiveDateTime, NaiveTime};
use legal_core::Fact;
use serde::{Deserialize, Deserializer, Serialize, de};
use std::fmt::{self, Display};
use std::num::NonZeroU32;
use std::str::FromStr;

/// Расчёт предельного срока действия. Все моменты заданы в одной местной шкале времени.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Request {
    pub source: Source,
    pub term: Term,
    #[serde(default)]
    pub calendar: Calendar,
    #[serde(default)]
    pub rollover: Rollover,
    #[serde(default)]
    pub action: Action,
}

impl Request {
    pub fn new(source: Source, term: Term) -> Self {
        Self {
            source,
            term,
            calendar: Calendar::default(),
            rollover: Rollover::default(),
            action: Action::default(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Source {
    Law,
    OtherLegalAct,
    Transaction,
    Court,
}

impl Display for Source {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Law => "Срок установлен законом",
            Self::OtherLegalAct => "Срок установлен иным правовым актом",
            Self::Transaction => "Срок установлен сделкой",
            Self::Court => "Срок назначен судом",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Event {
    pub name: String,
    #[serde(default)]
    pub occurred_on: Fact<NaiveDate>,
}

/// В роли самостоятельного срока событие требует отдельной проверки неизбежности.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Term {
    Date {
        date: NaiveDate,
    },
    Event {
        event: Event,
        #[serde(default)]
        inevitable: Fact<bool>,
    },
    Period {
        from: Anchor,
        period: Period,
    },
}

/// Факт, с которого отсчитывают период по ст. 191.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Anchor {
    Date { date: NaiveDate },
    Event { event: Event },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "unit", rename_all = "snake_case", deny_unknown_fields)]
pub enum Period {
    Years {
        count: NonZeroU32,
    },
    HalfYear {},
    Quarters {
        count: NonZeroU32,
        partial: Option<PartialQuarter>,
    },
    Months {
        count: NonZeroU32,
    },
    HalfMonth {},
    Weeks {
        count: NonZeroU32,
    },
    Days {
        count: NonZeroU32,
    },
    Hours {
        count: NonZeroU32,
        start: Option<HourStart>,
    },
}

/// Как учесть неполный первый квартал, если это определено условиями дела.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PartialQuarter {
    Include,
    NextFull,
}

/// Статья 191 прямо не описывает, как отсчитывать часы от события внутри дня.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum HourStart {
    NextDay,
    At(#[serde(deserialize_with = "read_time")] NaiveTime),
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Calendar {
    #[default]
    Federal,
    Weekdays,
    AllDays,
}

#[derive(Debug, Default, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Rollover {
    #[default]
    NextWorkingDay,
    /// Основание для исполнения именно в этот день уже установлено пользователем.
    Fixed(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum WrittenDocument {
    Statement,
    Notice,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Action {
    /// Только последний календарный день, без проверки действия по ст. 194.
    DateOnly {},
    General {
        #[serde(default, deserialize_with = "optional_time")]
        performed_at: Option<NaiveDateTime>,
    },
    /// Момент прекращения нужной операции в итоговый день срока.
    Organization {
        #[serde(default, deserialize_with = "optional_time")]
        closes_at: Option<NaiveTime>,
        #[serde(default, deserialize_with = "optional_time")]
        performed_at: Option<NaiveDateTime>,
    },
    /// Момент приёма письменного заявления или извещения организацией связи.
    Postal {
        document: WrittenDocument,
        #[serde(default, deserialize_with = "optional_time")]
        accepted_at: Option<NaiveDateTime>,
    },
}

// Chrono отбрасывает разряды мельче наносекунды. При строгой границе
// это может превратить два разных момента в один и изменить вывод.
fn parse_time<T: FromStr<Err = chrono::ParseError>, E: de::Error>(value: String) -> Result<T, E> {
    if value
        .split_once('.')
        .is_some_and(|(_, fraction)| fraction.len() > 9)
    {
        return Err(E::custom("допустимо до девяти знаков долей секунды"));
    }
    value.parse().map_err(E::custom)
}

pub(crate) fn read_time<'de, D: Deserializer<'de>, T: FromStr<Err = chrono::ParseError>>(
    d: D,
) -> Result<T, D::Error> {
    parse_time(String::deserialize(d)?)
}

pub(crate) fn optional_time<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: Deserializer<'de>,
    T: FromStr<Err = chrono::ParseError>,
{
    Option::<String>::deserialize(d)?
        .map(parse_time)
        .transpose()
}

impl Default for Action {
    fn default() -> Self {
        Self::General { performed_at: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Timing {
    BeforeStart,
    InTime,
    Late,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Deadline {
    /// Для срока, заданного датой либо событием, начало периода отсутствует.
    pub starts_at: Option<NaiveDateTime>,
    pub nominal_last_day: NaiveDate,
    pub last_day: NaiveDate,
    /// Момент, начиная с которого действие уже опоздало. Отсутствует в режиме date_only.
    pub cutoff_exclusive: Option<NaiveDateTime>,
    /// Отсутствует, если запрошен только расчёт границы.
    pub timing: Option<Timing>,
}

impl Display for Deadline {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Последний день — {}.", self.last_day)?;
        if let Some(cutoff) = self.cutoff_exclusive {
            write!(
                f,
                " Действие нужно совершить до {cutoff} (граница не включается)."
            )?;
        }
        if let Some(timing) = self.timing {
            f.write_str(match timing {
                Timing::BeforeStart => " Действие предшествует началу срока. Допустимость досрочного исполнения оценивается отдельно.",
                Timing::InTime => " Действие совершено в срок.",
                Timing::Late => " Срок пропущен.",
            })?;
        }
        Ok(())
    }
}
