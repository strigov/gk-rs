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

use legal_core::RuleSet;

pub const RULES: RuleSet = RuleSet {
    title: "ГК РФ, часть первая (№ 51-ФЗ)",
    edition: crate::chapter11::RULES.edition,
    source: "https://www.consultant.ru/document/cons_doc_LAW_5142/",
    version: env!("CARGO_PKG_VERSION"),
};

mod cases {
    use super::{article, branch};
    crate::declare_gk_case!();
}
pub use cases::{Case, CaseReport, Check, CheckReport};
