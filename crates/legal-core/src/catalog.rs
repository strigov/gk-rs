//! Статический указатель. Порядок статей соответствует оглавлению, а не
//! лексикографической сортировке номеров вроде 123.20-4 и 123.3.
use crate::{Issue, IssueKind, Provision, Report, RuleSet};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fmt::{self, Display},
};

#[derive(Debug, Serialize)]
pub struct Article {
    pub rules: RuleSet,
    pub number: &'static str,
    pub chapter: &'static str,
    pub chapter_title: &'static str,
    pub title: &'static str,
    pub active: bool,
    pub points: Vec<&'static str>,
    pub references: Vec<&'static str>,
    pub source: String,
    pub branches: Vec<Branch>,
    #[serde(skip)]
    short_refs: String,
}

#[derive(Debug, Serialize)]
pub struct Branch {
    pub id: String,
    pub point: &'static str,
    pub provision: Provision,
    pub conditions: Vec<&'static str>,
    pub effect: &'static str,
    #[serde(skip)]
    rules: RuleSet,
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
        Report::evaluate(self.rules, |trace| {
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
            "{} · {}\nГлава {}. {}\nСтатья {}. {}\n{}",
            self.rules.title,
            self.rules.edition,
            self.chapter,
            self.chapter_title,
            self.number,
            self.title,
            self.source
        )?;
        for b in &self.branches {
            writeln!(f, "\n{} [{}]", b.id, b.provision)?;
            for fact in &b.conditions {
                writeln!(f, "  • {fact}")?;
            }
            writeln!(f, "  → {}", b.effect)?;
        }
        if !self.references.is_empty() {
            writeln!(f, "См. также ст. {}", self.short_refs)?;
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

/// В отображении сжимаем только соседние статьи того же оглавления.
/// Ссылки на другие части сохраняются по отдельности.
fn ranges(mut refs: &[&str], positions: &BTreeMap<&str, usize>) -> String {
    let mut labels = Vec::new();
    while let Some(&start) = refs.first() {
        let count = positions.get(start).map_or(1, |i| {
            refs.iter()
                .enumerate()
                .take_while(|(offset, n)| positions.get(**n) == Some(&(i + offset)))
                .count()
        });
        if count >= 3 {
            labels.push(format!("{start}–{}", refs[count - 1]));
            refs = &refs[count..];
        } else {
            labels.push(start.to_string());
            refs = &refs[1..];
        }
    }
    labels.join(", ")
}

/// Одна часть кодекса со своей редакцией и источником.
pub struct Catalog {
    entries: Vec<Article>,
    positions: BTreeMap<&'static str, usize>,
}

impl Catalog {
    /// Разбор встроенных таблиц при первом обращении. Ошибки в структуре
    /// таблиц означают дефект сборки, а не ошибку при вводе дела.
    pub fn from_tables(
        rules: RuleSet,
        chapters: &'static str,
        index: &'static str,
        files: &[&'static str],
    ) -> Self {
        let chapters: BTreeMap<_, _> = chapters
            .lines()
            .map(|s| {
                let [id, title] = fields(s);
                (id, title)
            })
            .collect();
        let mut by_point = BTreeMap::<_, Vec<Branch>>::new();
        for &file in files {
            for line in file
                .lines()
                .filter(|s| !s.trim().is_empty() && !s.starts_with('#'))
            {
                let [number, point, conditions, effect] = fields(line);
                let group = by_point.entry((number, point)).or_default();
                group.push(Branch {
                    rules,
                    id: format!("{number}:{point}:{}", group.len() + 1),
                    point,
                    provision: Provision::numbered(number, point).expect("номер в таблице норм"),
                    conditions: conditions.split(';').map(str::trim).collect(),
                    effect,
                });
            }
        }
        let rows: Vec<_> = index.lines().map(fields::<6>).collect();
        let positions: BTreeMap<_, _> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| (row[0], i))
            .collect();
        assert_eq!(positions.len(), rows.len(), "повторный номер статьи");
        let entries = rows
            .into_iter()
            .map(|line| {
                let [number, chapter, title, units, hash, references] = line;
                let references = list(references);
                let points = list(units);
                let branches = points
                    .iter()
                    .flat_map(|point| by_point.remove(&(number, *point)).unwrap_or_default())
                    .collect();
                Article {
                    rules,
                    number,
                    chapter,
                    chapter_title: chapters[chapter],
                    title,
                    active: !points.is_empty(),
                    points,
                    short_refs: ranges(&references, &positions),
                    references,
                    source: format!("{}{hash}/", rules.source),
                    branches,
                }
            })
            .collect();
        assert!(
            by_point.is_empty(),
            "Нет в указателе статей и пунктов {:?}",
            by_point.keys()
        );
        Self { entries, positions }
    }

    pub fn articles(&self) -> &[Article] {
        &self.entries
    }
    pub fn article(&self, number: &str) -> Option<&Article> {
        self.positions.get(number).map(|&i| &self.entries[i])
    }
    pub fn branch(&self, id: &str) -> Option<&Branch> {
        let (n, _) = id.split_once(':')?;
        self.article(n)?.branches.iter().find(|b| b.id == id)
    }
}
