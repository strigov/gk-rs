//! Статический указатель. Порядок статей соответствует оглавлению, а не
//! лексикографической сортировке номеров вроде 123.20-4 и 123.3.
use super::RULES;
use legal_core::{Issue, IssueKind, Provision, Report};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fmt::{self, Display},
    sync::LazyLock,
};

#[derive(Debug, Serialize)]
pub struct Article {
    pub number: &'static str,
    pub chapter: &'static str,
    pub chapter_title: &'static str,
    pub title: &'static str,
    pub active: bool,
    pub points: Vec<&'static str>,
    pub references: Vec<&'static str>,
    pub source: String,
    pub branches: Vec<Branch>,
}

#[derive(Debug, Serialize)]
pub struct Branch {
    pub id: String,
    pub point: &'static str,
    pub provision: Provision,
    pub conditions: Vec<&'static str>,
    pub effect: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Uncertainty {
    Unknown,
    Disputed,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(untagged)]
pub enum Answer {
    Established(bool),
    Uncertain(Uncertainty),
}

pub type Facts = BTreeMap<String, Answer>;

#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct RuleCheck {
    pub id: String,
    #[serde(deserialize_with = "unique_facts")]
    pub facts: Facts,
}

// BTreeMap по умолчанию молча заменяет первый ответ на повторяющийся ключ.
fn unique_facts<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Facts, D::Error> {
    struct Visitor;
    impl<'de> serde::de::Visitor<'de> for Visitor {
        type Value = Facts;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("объект с одним ответом на каждое условие")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(self, mut map: A) -> Result<Facts, A::Error> {
            let mut facts = Facts::new();
            while let Some((key, value)) = map.next_entry()? {
                if facts.insert(key, value).is_some() {
                    return Err(serde::de::Error::custom(
                        "Одно условие указано несколько раз",
                    ));
                }
            }
            Ok(facts)
        }
    }
    d.deserialize_map(Visitor)
}

#[derive(Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum Decision {
    Applies { effect: &'static str },
    Excluded { failed: Vec<&'static str> },
}

impl Display for Decision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Applies { effect } => f.write_str(effect),
            Self::Excluded { failed } => write!(
                f,
                "Условия этой ветви не выполнены. Опровергнуто «{}». Другие основания проверяются отдельно.",
                failed.join("», «")
            ),
        }
    }
}

impl Branch {
    pub fn template(&self) -> RuleCheck {
        RuleCheck {
            id: self.id.clone(),
            facts: self
                .conditions
                .iter()
                .map(|s| (s.to_string(), Answer::Uncertain(Uncertainty::Unknown)))
                .collect(),
        }
    }

    /// Все условия одной ветви соединены логическим «и». Установленная ложь
    /// исключает ветвь даже при неизвестности остальных фактов.
    pub fn evaluate(&self, facts: &Facts) -> Report<Decision> {
        let p = self.provision;
        Report::evaluate(RULES, |trace| {
            trace.apply(p, format!("Проверяем ветвь {}.", self.id));
            if let Some(key) = facts
                .keys()
                .find(|s| !self.conditions.contains(&s.as_str()))
            {
                return Err(Issue::new(
                    IssueKind::InvalidInput,
                    p,
                    "unexpected_fact",
                    format!("Неизвестное условие «{key}»."),
                ));
            }
            let mut failed = vec![];
            let mut missing = vec![];
            let mut disputed = vec![];
            for &condition in &self.conditions {
                let result = match facts.get(condition) {
                    Some(Answer::Established(true)) => "подтверждено",
                    Some(Answer::Established(false)) => {
                        failed.push(condition);
                        "опровергнуто"
                    }
                    Some(Answer::Uncertain(Uncertainty::Disputed)) => {
                        disputed.push(condition);
                        "оспаривается"
                    }
                    Some(Answer::Uncertain(Uncertainty::Unknown)) | None => {
                        missing.push(condition);
                        "нет данных"
                    }
                };
                trace.apply(p, format!("«{condition}» — {result}."));
            }
            if !failed.is_empty() {
                return Ok(Decision::Excluded { failed });
            }
            if !disputed.is_empty() {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    p,
                    "disputed_conditions",
                    format!("Разрешите спор о фактах «{}».", disputed.join("», «")),
                ));
            }
            if !missing.is_empty() {
                return Err(Issue::new(
                    IssueKind::MissingFacts,
                    p,
                    "missing_conditions",
                    format!("Уточните «{}».", missing.join("», «")),
                ));
            }
            Ok(Decision::Applies {
                effect: self.effect,
            })
        })
    }
}

impl Display for Article {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "Глава {}. {}\nСтатья {}. {}\n{}",
            self.chapter, self.chapter_title, self.number, self.title, self.source
        )?;
        for b in &self.branches {
            writeln!(f, "\n{} [{}]", b.id, b.provision)?;
            for fact in &b.conditions {
                writeln!(f, "  • {fact}")?;
            }
            writeln!(f, "  → {}", b.effect)?;
        }
        if !self.references.is_empty() {
            let mut refs = self.references.as_slice();
            let mut labels = Vec::new();
            while let Some(&start) = refs.first() {
                let consecutive = articles()
                    .iter()
                    .skip_while(|a| a.number != start)
                    .zip(refs)
                    .take_while(|(a, n)| a.number == **n)
                    .count();
                if consecutive >= 3 {
                    labels.push(format!("{start}–{}", refs[consecutive - 1]));
                    refs = &refs[consecutive..];
                } else {
                    labels.push(start.to_string());
                    refs = &refs[1..];
                }
            }
            writeln!(f, "См. также ст. {}", labels.join(", "))?;
        }
        Ok(())
    }
}

fn fields<const N: usize>(line: &'static str) -> [&'static str; N] {
    line.split('|')
        .map(str::trim)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap_or_else(|_| panic!("Ошибка в таблице норм «{line}»"))
}

fn list(csv: &'static str) -> Vec<&'static str> {
    csv.split(',').filter(|s| !s.is_empty()).collect()
}

static ARTICLES: LazyLock<Vec<Article>> = LazyLock::new(|| {
    let chapters: BTreeMap<_, _> = include_str!("../../rules/chapters.psv")
        .lines()
        .map(|s| {
            let [id, title] = fields(s);
            (id, title)
        })
        .collect();
    let mut by_point = BTreeMap::<_, Vec<Branch>>::new();
    for file in [
        include_str!("../../rules/persons.psv"),
        include_str!("../../rules/property.psv"),
        include_str!("../../rules/time.psv"),
        include_str!("../../rules/obligations.psv"),
        include_str!("../../rules/contracts.psv"),
    ] {
        for line in file
            .lines()
            .filter(|s| !s.trim().is_empty() && !s.starts_with('#'))
        {
            let [number, point, conditions, effect] = fields(line);
            let group = by_point.entry((number, point)).or_default();
            group.push(Branch {
                id: format!("{number}:{point}:{}", group.len() + 1),
                point,
                provision: Provision::numbered(number, point).expect("номер в таблице норм"),
                conditions: conditions.split(';').map(str::trim).collect(),
                effect,
            });
        }
    }
    let articles = include_str!("../../rules/index.psv")
        .lines()
        .map(|line| {
            let [number, chapter, title, units, hash, references] = fields(line);
            let points = list(units);
            let branches = points
                .iter()
                .flat_map(|point| by_point.remove(&(number, *point)).unwrap_or_default())
                .collect();
            Article {
                number,
                chapter,
                chapter_title: chapters[chapter],
                title,
                active: !points.is_empty(),
                points,
                references: list(references),
                source: format!("{}{hash}/", RULES.source),
                branches,
            }
        })
        .collect();
    assert!(
        by_point.is_empty(),
        "Нет в указателе статей и пунктов {:?}",
        by_point.keys()
    );
    articles
});

/// Оглавление, включая статьи, утратившие силу.
pub fn articles() -> &'static [Article] {
    &ARTICLES
}
pub fn article(number: &str) -> Option<&'static Article> {
    articles().iter().find(|a| a.number == number)
}
pub fn branch(id: &str) -> Option<&'static Branch> {
    let (number, _) = id.split_once(':')?;
    article(number)?.branches.iter().find(|b| b.id == id)
}
