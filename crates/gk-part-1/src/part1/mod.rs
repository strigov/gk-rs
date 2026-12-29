//! Применение правил части первой к одному делу. Проверки независимы.
//! Точное юридическое значение оценочных признаков задаётся во входных данных.
//!
//! ```
//! use gk_part_1::part1::{branch, Answer, Decision};
//! use legal_core::Outcome;
//! let b = branch("429:4:1").unwrap();
//! let mut q = b.template();
//! assert!(!b.evaluate(&q.facts).is_resolved());
//! q.facts.insert(b.conditions[0].into(), Answer::Established(true));
//! assert!(matches!(b.evaluate(&q.facts).outcome,
//!     Outcome::Resolved(Decision::Applies { .. })));
//! ```

pub mod capacity;
mod catalog;
pub mod formation;
pub mod money;
pub mod offset;
pub mod periods;
pub mod shares;
pub mod vote;
pub mod working;
pub use catalog::*;

use crate::{chapter11, chapter12};
use legal_core::{Report, RuleSet};
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display};

pub const RULES: RuleSet = RuleSet {
    title: "ГК РФ, часть первая (№ 51-ФЗ)",
    edition: chapter11::RULES.edition,
    source: "https://www.consultant.ru/document/cons_doc_LAW_5142/",
    version: env!("CARGO_PKG_VERSION"),
};

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub checks: Vec<Check>,
}

#[derive(Debug, Serialize)]
pub struct CaseReport {
    pub checks: Vec<CheckReport>,
}

impl Case {
    /// По полному номеру статьи или по идентификатору одной ветви.
    pub fn template(selector: &str) -> Result<Self, String> {
        let checks = if let Some(a) = article(selector) {
            if !a.active {
                return Err(format!("Статья {selector} утратила силу."));
            }
            a.branches
                .iter()
                .map(|b| Check::Rule(b.template()))
                .collect()
        } else {
            let b = branch(selector)
                .ok_or_else(|| format!("Неизвестная статья или ветвь «{selector}»."))?;
            vec![Check::Rule(b.template())]
        };
        Ok(Self { checks })
    }

    pub fn evaluate(&self) -> Result<CaseReport, String> {
        if self.checks.is_empty() {
            return Err("В деле нет проверок.".into());
        }
        self.checks
            .iter()
            .enumerate()
            .map(|(i, c)| c.evaluate().map_err(|e| format!("Проверка {}. {e}", i + 1)))
            .collect::<Result<_, _>>()
            .map(|checks| CaseReport { checks })
    }
}

impl CaseReport {
    pub fn is_resolved(&self) -> bool {
        self.checks.iter().all(CheckReport::is_resolved)
    }
}

impl Display for CaseReport {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, check) in self.checks.iter().enumerate() {
            if i > 0 {
                writeln!(f)?;
            }
            writeln!(f, "Проверка {}\n{check}", i + 1)?;
        }
        Ok(())
    }
}

// Схемы входа и ответа объявлены рядом, чтобы новая проверка сразу
// участвовала в пакетном расчёте, текстовом и JSON-отчётах.
macro_rules! checks {
    ($($kind:ident($input:ty) => $output:ty),+ $(,)?) => {
        #[derive(Debug, Deserialize, Serialize)]
        #[serde(tag="type", content="input", rename_all="snake_case",deny_unknown_fields)]
        pub enum Check {
            Rule(RuleCheck),
            $($kind($input)),+
        }

        #[derive(Debug, Serialize)]
        #[serde(tag="type", content="report", rename_all="snake_case")]
        pub enum CheckReport {
            Rule(Report<Decision>),
            $($kind(Report<$output>)),+
        }

        impl Check {
            pub fn evaluate(&self) -> Result<CheckReport,String> {
                Ok(match self {
                    Self::Rule(check) => {
                        let b=branch(&check.id).ok_or_else(||format!("Неизвестная ветвь «{}».",check.id))?;
                        CheckReport::Rule(b.evaluate(&check.facts))
                    }
                    $(Self::$kind(q) => CheckReport::$kind(q.evaluate())),+
                })
            }
        }

        impl CheckReport {
            pub fn is_resolved(&self) -> bool {
                match self {
                    Self::Rule(r) => r.is_resolved(),
                    $(Self::$kind(r) => r.is_resolved()),+
                }
            }
        }

        impl Display for CheckReport {
            fn fmt(&self,f:&mut fmt::Formatter<'_>)->fmt::Result {
                match self {
                    Self::Rule(r)=>Display::fmt(r,f),
                    $(Self::$kind(r)=>Display::fmt(r,f)),+
                }
            }
        }
    }
}

checks! {
    Deadline(Box<chapter11::Request>) => chapter11::Deadline,
    Limitation(Box<chapter12::Request>) => chapter12::Assessment,
    StatutoryPeriod(periods::StatutoryPeriod) => chapter11::Deadline,
    WorkingNotice(working::WorkingNotice) => working::WorkingResult,
    DemandClaim(periods::DemandClaim) => periods::DemandAssessment,
    Power(periods::Power) => periods::PowerLimit,
    Vote(vote::Vote) => vote::VoteResult,
    Shares(shares::Shares) => shares::SharesResult,
    Offset(offset::Offset) => offset::OffsetResult,
    Formation(formation::Formation) => formation::FormationResult,
    Interest(money::Interest) => money::InterestResult,
    Allocation(money::Allocation) => money::AllocationResult,
    Capacity(capacity::Capacity) => capacity::CapacityResult,
}
