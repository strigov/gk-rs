//! Общие типы заключения и обоснования правового вывода.
#![forbid(unsafe_code)]

pub mod catalog;

use serde::{Deserialize, Serialize};
use std::fmt::{self, Display};

/// Неустановленное обстоятельство нельзя приравнять к установленному отрицанию.
#[derive(Debug, Default, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fact<T> {
    Known(T),
    #[default]
    Unknown,
    Disputed,
}

/// Одна воспроизводимая версия правил. Версия кода и редакция акта независимы.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct RuleSet {
    pub title: &'static str,
    pub edition: &'static str,
    pub source: &'static str,
    pub version: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Provision {
    pub article: u16,
    /// Полный номер добавляется для статей вида 8.1, 123.20-4.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub article_id: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paragraph: Option<u8>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub paragraph_id: Option<&'static str>,
}

impl Provision {
    pub const fn article(article: u16) -> Self {
        Self {
            article,
            article_id: None,
            paragraph: None,
            paragraph_id: None,
        }
    }

    pub const fn point(self, paragraph: u8) -> Self {
        Self {
            paragraph: Some(paragraph),
            paragraph_id: None,
            ..self
        }
    }

    /// Номер из статического указателя кодекса. Ноль означает статью без пунктов.
    pub fn numbered(number: &'static str, point: &'static str) -> Option<Self> {
        fn digits(s: &str) -> bool {
            !s.is_empty() && s.bytes().all(|c| c.is_ascii_digit())
        }
        let (main, tail) = number.split_once('.').unwrap_or((number, ""));
        if !digits(main)
            || main.starts_with('0')
            || (number.contains('.')
                && !tail
                    .split_once('-')
                    .map_or_else(|| digits(tail), |(a, b)| digits(a) && digits(b)))
        {
            return None;
        }
        let mut provision = Self::article(main.parse().ok()?);
        provision.article_id = (!tail.is_empty()).then_some(number);
        if point != "0" {
            let (base, fraction) = point.split_once('.').unwrap_or((point, ""));
            if !digits(base) || base.starts_with('0') || (point.contains('.') && !digits(fraction))
            {
                return None;
            }
            provision.paragraph = Some(base.parse().ok()?);
            provision.paragraph_id = (!fraction.is_empty()).then_some(point);
        }
        Some(provision)
    }
}

impl Display for Provision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(n) = self.paragraph_id {
            write!(f, "п. {n} ")?;
        } else if let Some(n) = self.paragraph {
            write!(f, "п. {n} ")?;
        }
        if let Some(n) = self.article_id {
            return write!(f, "ст. {n}");
        }
        write!(f, "ст. {}", self.article)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    Application,
    Interpretation,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Step {
    pub provision: Provision,
    pub kind: StepKind,
    pub explanation: String,
}

#[derive(Debug, Default)]
pub struct Trace(Vec<Step>);

impl Trace {
    /// Сохранить шаги вложенного расчёта, включая причину его остановки.
    pub fn include<T>(&mut self, report: Report<T>) -> Result<T, Issue> {
        self.0.extend(report.steps);
        match report.outcome {
            Outcome::Resolved(value) => Ok(value),
            Outcome::Unresolved(issue) => Err(issue),
        }
    }

    pub fn apply(&mut self, provision: Provision, explanation: impl Into<String>) {
        self.0.push(Step {
            provision,
            kind: StepKind::Application,
            explanation: explanation.into(),
        });
    }

    pub fn interpret(&mut self, provision: Provision, explanation: impl Into<String>) {
        self.0.push(Step {
            provision,
            kind: StepKind::Interpretation,
            explanation: explanation.into(),
        });
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum IssueKind {
    MissingFacts,
    NeedsAssessment,
    NotApplicable,
    InvalidInput,
}

impl Display for IssueKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::MissingFacts => "Недостаточно данных",
            Self::NeedsAssessment => "Нужна правовая оценка",
            Self::NotApplicable => "Норма неприменима",
            Self::InvalidInput => "Неверные исходные данные",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Issue {
    pub kind: IssueKind,
    pub provision: Provision,
    pub code: &'static str,
    pub message: String,
}

impl Issue {
    pub fn new(
        kind: IssueKind,
        provision: Provision,
        code: &'static str,
        message: impl Into<String>,
    ) -> Self {
        Self {
            kind,
            provision,
            code,
            message: message.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", content = "data", rename_all = "snake_case")]
pub enum Outcome<T> {
    Resolved(T),
    Unresolved(Issue),
}

/// Даже при остановке расчёта отчёт сохраняет уже проверенные шаги.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Report<T> {
    pub rules: RuleSet,
    pub steps: Vec<Step>,
    pub outcome: Outcome<T>,
}

impl<T> Report<T> {
    pub fn evaluate(rules: RuleSet, run: impl FnOnce(&mut Trace) -> Result<T, Issue>) -> Self {
        let mut trace = Trace::default();
        let outcome = match run(&mut trace) {
            Ok(value) => Outcome::Resolved(value),
            Err(issue) => Outcome::Unresolved(issue),
        };
        Self {
            rules,
            steps: trace.0,
            outcome,
        }
    }

    pub fn is_resolved(&self) -> bool {
        matches!(self.outcome, Outcome::Resolved(_))
    }
}

impl<T: Display> Display for Report<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "{} · {} · правила v{}",
            self.rules.title, self.rules.edition, self.rules.version
        )?;
        for (i, step) in self.steps.iter().enumerate() {
            let label = match step.kind {
                StepKind::Application => "",
                StepKind::Interpretation => "Принятое толкование. ",
            };
            writeln!(
                f,
                "{}. [{}] {label}{}",
                i + 1,
                step.provision,
                step.explanation
            )?;
        }
        match &self.outcome {
            Outcome::Resolved(value) => write!(f, "{value}"),
            Outcome::Unresolved(issue) => {
                write!(f, "{} [{}]. {}", issue.kind, issue.provision, issue.message)
            }
        }
    }
}
