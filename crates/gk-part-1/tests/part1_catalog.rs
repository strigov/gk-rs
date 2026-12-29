use gk_part_1::part1::{self, Answer, Case, Decision, Facts, Uncertainty};
use legal_core::{IssueKind, Outcome, Report};
use std::collections::BTreeSet;

#[test]
fn malformed_ids_and_duplicate_answers_are_rejected() {
    use legal_core::Provision;
    for (n, p) in [
        ("1.", "1"),
        ("3", "2.a"),
        ("7", "-"),
        ("1.2-", "0"),
        ("0", "1"),
        ("1", "256"),
    ] {
        assert!(Provision::numbered(n, p).is_none());
    }
    let text =
        r#"{"checks":[{"type":"rule","input":{"id":"421:1:1","facts":{"A":false,"A":true}}}]}"#;
    assert!(serde_json::from_str::<Case>(text).is_err());
    assert!(part1::article("26").unwrap().references.contains(&"28"));
    let a = part1::article("420").unwrap();
    assert!(a.references.contains(&"393.1"));
    assert!(a.to_string().contains("307–368"));
}

fn issue<T>(report: Report<T>) -> IssueKind {
    let Outcome::Unresolved(issue) = report.outcome else {
        panic!("ожидалась остановка проверки")
    };
    issue.kind
}

#[test]
fn table_of_contents_is_consistent() {
    let articles = part1::articles();
    let mut chapters = BTreeSet::new();
    let mut numbers = BTreeSet::new();
    let mut count = 0;
    let mut ids = BTreeSet::new();
    for a in articles {
        assert!(numbers.insert(a.number), "дубликат ст. {}", a.number);
        chapters.insert(a.chapter);
        assert!(!a.chapter_title.is_empty() && !a.title.is_empty());
        assert!(a.source.starts_with(part1::RULES.source));
        assert_eq!(a.source.len(), part1::RULES.source.len() + 41);
        assert_eq!(a.active, !a.points.is_empty());
        assert_eq!(a.active, !a.branches.is_empty(), "ст. {}", a.number);
        assert_eq!(a.active, a.title != "Утратила силу");
        assert_eq!(
            a.points.len(),
            a.points.iter().collect::<BTreeSet<_>>().len()
        );
        if !a.active {
            assert!(Case::template(a.number).is_err());
        }
        for p in &a.points {
            count += 1;
            assert!(
                a.branches.iter().any(|b| b.point == *p),
                "ст. {} п. {p}",
                a.number
            );
        }
        for r in &a.references {
            assert_ne!(*r, a.number);
            assert!(
                part1::article(r).is_some_and(|v| v.active),
                "{} → {r}",
                a.number
            );
        }
        for b in &a.branches {
            assert!(ids.insert(&b.id));
            assert!(a.points.contains(&b.point));
            assert!(!b.effect.trim().is_empty());
            assert!(!b.conditions.is_empty());
            assert!(b.conditions.iter().all(|s| !s.is_empty()));
            assert_eq!(
                b.conditions.len(),
                b.template().facts.len(),
                "повторение факта в {}",
                b.id
            );
            let prefix = if b.point == "0" {
                String::new()
            } else {
                format!("п. {} ", b.point)
            };
            assert_eq!(b.provision.to_string(), format!("{prefix}ст. {}", a.number));
            assert_eq!(part1::branch(&b.id).unwrap().effect, b.effect);
        }
    }
    assert_eq!(numbers.len(), 613);
    assert_eq!(chapters.len(), 32);
    assert_eq!(articles.iter().filter(|a| a.active).count(), 581);
    assert_eq!(count, 1774);
    for n in 1..=453 {
        assert!(numbers.contains(n.to_string().as_str()));
    }
}

#[test]
fn every_condition_can_change_the_result() {
    for b in part1::articles().iter().flat_map(|a| &a.branches) {
        let mut facts: Facts = b
            .conditions
            .iter()
            .map(|s| (s.to_string(), Answer::Established(true)))
            .collect();
        let report = b.evaluate(&facts);
        assert_eq!(
            report.outcome,
            Outcome::Resolved(Decision::Applies { effect: b.effect }),
            "{}",
            b.id
        );
        assert_eq!(report.steps.len(), b.conditions.len() + 1);
        assert!(report.steps.iter().all(|s| s.provision == b.provision));
        for &s in &b.conditions {
            facts.remove(s);
            assert_eq!(issue(b.evaluate(&facts)), IssueKind::MissingFacts);
            facts.insert(s.to_string(), Answer::Uncertain(Uncertainty::Disputed));
            assert_eq!(issue(b.evaluate(&facts)), IssueKind::NeedsAssessment);
            facts.insert(s.to_string(), Answer::Established(false));
            assert_eq!(
                b.evaluate(&facts).outcome,
                Outcome::Resolved(Decision::Excluded { failed: vec![s] })
            );
            facts.insert(s.to_string(), Answer::Established(true));
        }
        facts.insert("лишнее условие".into(), Answer::Established(true));
        assert_eq!(issue(b.evaluate(&facts)), IssueKind::InvalidInput);
    }
}

#[test]
fn templates_round_trip_and_never_silently_assume_facts() {
    for a in part1::articles().iter().filter(|a| a.active) {
        let template = Case::template(a.number).unwrap();
        let json = serde_json::to_string(&template).unwrap();
        let case: Case = serde_json::from_str(&json).unwrap();
        let results = case.evaluate().unwrap();
        assert_eq!(results.checks.len(), a.branches.len());
        assert!(results.checks.iter().all(|r| !r.is_resolved()));
    }
    assert!(part1::branch("450:3:1").is_none());
    assert!(part1::branch("123.20-4:12:1").is_some());
    assert!(part1::branch("181.2:1.1:1").is_some());
    assert_eq!(Case::template("421:1:1").unwrap().checks.len(), 1);
    assert!(Case::template("454").is_err());
    assert!(Case { checks: vec![] }.evaluate().is_err());
}

#[test]
fn single_false_condition_excludes_only_one_branch_despite_missing_facts() {
    let branch = part1::branch("421:1:1").unwrap();
    assert_eq!(branch.conditions.len(), 2);
    let mut facts = Facts::new();
    facts.insert(branch.conditions[0].into(), Answer::Established(false));
    assert!(matches!(
        branch.evaluate(&facts).outcome,
        Outcome::Resolved(Decision::Excluded { .. })
    ));
    assert!(branch.effect.contains("Понуждать"));
    assert!(
        part1::branch("453:3:3")
            .unwrap()
            .effect
            .contains("не может предшествовать")
    );
    assert!(
        part1::branch("395:1:2")
            .unwrap()
            .effect
            .contains("не начисляются")
    );
}
