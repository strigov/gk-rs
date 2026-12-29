use gk_part_1::part1;
use gk_part_2::{self as part2, Answer, Decision, Facts, Uncertainty, combined};
use legal_core::{IssueKind, Outcome, Report};
use std::collections::BTreeSet;

#[test]
fn all_articles_and_points_in_the_official_order_have_rules() {
    let mut chapter_ids = BTreeSet::new();
    let mut numbers = BTreeSet::new();
    let mut ids = BTreeSet::new();
    let mut inactive = vec![];
    let mut next = 454;
    let mut units = 0;
    for a in part2::articles() {
        chapter_ids.insert(a.chapter);
        assert!(numbers.insert(a.number));
        assert_eq!(a.rules, part2::RULES);
        assert!(a.source.starts_with(part2::RULES.source));
        assert_eq!(a.source.len(), part2::RULES.source.len() + 41);
        if let Ok(n) = a.number.parse::<u16>() {
            assert_eq!(n, next);
            next += 1;
        }
        assert_eq!(a.active, !a.points.is_empty());
        assert_eq!(a.active, !a.branches.is_empty(), "{}", a.number);
        if !a.active {
            inactive.push(a.number);
            assert!(combined::Case::template(a.number).is_err());
            continue;
        }
        let points: BTreeSet<_> = a.points.iter().copied().collect();
        units += a.points.len();
        assert_eq!(points.len(), a.points.len());
        assert_eq!(
            points,
            a.branches.iter().map(|b| b.point).collect(),
            "ст. {}",
            a.number
        );
        for b in &a.branches {
            assert!(ids.insert(&b.id));
            assert!(std::ptr::eq(part2::branch(&b.id).unwrap(), b));
            assert!(!b.effect.is_empty());
            assert!(!b.conditions.is_empty());
            assert_eq!(b.template().facts.len(), b.conditions.len());
            assert!(b.conditions.iter().all(|f| !f.trim().is_empty()));
            assert_eq!(
                b.provision.to_string(),
                if b.point == "0" {
                    format!("ст. {}", a.number)
                } else {
                    format!("п. {} ст. {}", b.point, a.number)
                }
            );
        }
        for &other in &a.references {
            assert_ne!(a.number, other);
            assert!(
                combined::article(other).is_some_and(|r| r.active),
                "{} → {other}",
                a.number
            );
        }
    }
    assert_eq!(chapter_ids.len(), 32);
    assert!(chapter_ids.contains("47.1"));
    assert_eq!(next, 1110);
    assert_eq!(numbers.len(), 685);
    assert_eq!(inactive, ["553", "815", "816"]);
    assert_eq!(units, 1627);
    assert_eq!(combined::articles().count(), 1298);
    assert!(part2::article("1107").unwrap().references.contains(&"395"));
    assert!(part2::article("395").is_none());
    assert_eq!(part2::article("926.1").unwrap().chapter, "47.1");
    assert!(part2::branch("1081:3.1:1").is_some());
}

fn stopped<T>(r: Report<T>) -> IssueKind {
    let Outcome::Unresolved(e) = r.outcome else {
        panic!("проверка должна остановиться")
    };
    e.kind
}

#[test]
fn all_conditions_are_enforced_individually() {
    for b in part2::articles().iter().flat_map(|a| &a.branches) {
        let mut facts: Facts = b
            .conditions
            .iter()
            .map(|s| (s.to_string(), Answer::Established(true)))
            .collect();
        let report = b.evaluate(&facts);
        assert_eq!(report.rules, part2::RULES);
        assert_eq!(
            report.outcome,
            Outcome::Resolved(Decision::Applies { effect: b.effect }),
            "{}",
            b.id
        );
        assert_eq!(report.steps.len(), facts.len() + 1);
        assert!(report.steps.iter().all(|s| s.provision == b.provision));
        for &condition in &b.conditions {
            facts.remove(condition);
            assert_eq!(stopped(b.evaluate(&facts)), IssueKind::MissingFacts);
            facts.insert(condition.into(), Answer::Uncertain(Uncertainty::Disputed));
            assert_eq!(stopped(b.evaluate(&facts)), IssueKind::NeedsAssessment);
            facts.insert(condition.into(), Answer::Established(false));
            assert_eq!(
                b.evaluate(&facts).outcome,
                Outcome::Resolved(Decision::Excluded {
                    failed: vec![condition]
                })
            );
            facts.insert(condition.into(), Answer::Established(true));
        }
        facts.insert("посторонний ключ".into(), Answer::Established(true));
        assert_eq!(stopped(b.evaluate(&facts)), IssueKind::InvalidInput);
    }
}

#[test]
fn templates_for_both_parts_preserve_edition_and_unknown_facts() {
    for a in combined::articles().filter(|a| a.active) {
        let input = combined::Case::template(a.number).unwrap();
        let encoded = serde_json::to_string(&input).unwrap();
        let r = serde_json::from_str::<combined::Case>(&encoded)
            .unwrap()
            .evaluate()
            .unwrap();
        assert_eq!(r.checks.len(), a.branches.len());
        for check in r.checks {
            let combined::CheckReport::Rule(report) = check else {
                panic!()
            };
            assert_eq!(report.rules, a.rules);
            assert_eq!(stopped(report), IssueKind::MissingFacts);
        }
    }
    assert_eq!(combined::article("453").unwrap().rules, part1::RULES);
    assert_eq!(combined::article("454").unwrap().rules, part2::RULES);
    assert!(combined::Case::template("1110").is_err());
    assert!(combined::Case::template("477:2:5").is_err());
}
