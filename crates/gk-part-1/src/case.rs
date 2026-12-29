//! Общее описание пакетного расчёта. Подключение следующей части
//! расширяет набор операций, сохраняя формат запросов предыдущей.

/// Создаёт типы дела для каталога с функциями article и branch.
/// Первые операции одинаковы для всех частей, новые передаются аргументами.
#[macro_export]
macro_rules! declare_gk_case {
    ($($extra:ident($input:ty) => $output:ty),* $(,)?) => {
        $crate::declare_gk_case!(@build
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
            $($extra($input) => $output,)*
        );
    };
    (@build $($kind:ident($input:ty) => $output:ty,)+) => {
        use $crate::{chapter11, chapter12, part1::{
            Decision, RuleCheck, periods, working, vote, shares, offset, formation, money, capacity,
        }};
        use legal_core::Report;
        use serde::{Deserialize, Serialize};
        use std::fmt::{self, Display};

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
            pub fn evaluate(&self) -> Result<CheckReport, String> {
                Ok(match self {
                    Self::Rule(check) => {
                        let b = branch(&check.id)
                            .ok_or_else(|| format!("Неизвестная ветвь «{}».", check.id))?;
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
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                match self {
                    Self::Rule(r) => Display::fmt(r, f),
                    $(Self::$kind(r) => Display::fmt(r, f)),+
                }
            }
        }
    };
}
