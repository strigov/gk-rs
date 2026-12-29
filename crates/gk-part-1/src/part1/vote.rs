//! Подсчёт голосов по одному вопросу при равном весе голосов.
use super::RULES;
use legal_core::{Issue, IssueKind, Provision, Report};
use serde::{Deserialize, Serialize};
use std::fmt::{self, Display};

#[derive(Debug, Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Mode {
    Meeting,
    Absentee,
}

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Vote {
    pub mode: Mode,
    pub standard_case: bool,
    pub total: u64,
    pub participants: u64,
    pub in_favor: u64,
}

#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct VoteResult {
    pub quorum_required: u64,
    pub votes_required: u64,
    pub quorum_met: bool,
    pub majority_met: bool,
    pub passed: bool,
}

impl Vote {
    pub fn evaluate(&self) -> Report<VoteResult> {
        Report::evaluate(RULES, |trace| {
            let (point, name) = match self.mode {
                Mode::Meeting => ("1", "Участвовали в заседании"),
                Mode::Absentee => ("1.1", "Направили документы о голосовании"),
            };
            let p = Provision::numbered("181.2", point).expect("пункт ст. 181.2");
            if !self.standard_case {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    p,
                    "special_vote",
                    "Проверьте специальные правила определения кворума и большинства.",
                ));
            }
            if self.total == 0
                || self.participants > self.total
                || self.in_favor > self.participants
            {
                return Err(Issue::new(
                    IssueKind::InvalidInput,
                    p,
                    "vote_counts",
                    "Проверьте общую численность, число участников и голоса за.",
                ));
            }
            let quorum_required = self.total.div_ceil(2);
            let votes_required = self.participants / 2 + 1;
            let quorum_met = self.participants >= quorum_required;
            let majority_met = self.in_favor >= votes_required;
            trace.apply(p,format!("{name} {} из {}. Для кворума нужно не меньше половины, то есть {quorum_required}.", self.participants,self.total));
            trace.apply(
                p,
                format!(
                    "За — {}. Больше половины от {} участников — минимум {votes_required}.",
                    self.in_favor, self.participants
                ),
            );
            Ok(VoteResult {
                quorum_required,
                votes_required,
                quorum_met,
                majority_met,
                passed: quorum_met && majority_met,
            })
        })
    }
}

impl Display for VoteResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if !self.quorum_met {
            "Нет кворума."
        } else if !self.majority_met {
            "Не набрано большинство голосов."
        } else {
            "Условия кворума и большинства выполнены."
        })
    }
}
