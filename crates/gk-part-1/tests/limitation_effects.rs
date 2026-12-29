use chrono::NaiveDate;
use gk_part_1::chapter12::*;
use legal_core::Outcome;
use serde_json::{Value, json};

fn date(day: &str) -> NaiveDate {
    day.parse().unwrap()
}

fn evaluate(input: Value, article: u16) -> Assessment {
    let request: Request = serde_json::from_value(input).unwrap();
    let report = request.evaluate();
    assert!(
        report
            .steps
            .iter()
            .any(|step| step.provision.article == article && !step.explanation.trim().is_empty()),
        "Нет пояснения по ст. {article}. {report}"
    );
    let Outcome::Resolved(result) = report.outcome else {
        panic!("{report}");
    };
    result
}

// Последний день общего срока — 10 июня 2025 года, вторник.
fn debt() -> Value {
    json!({
        "as_of": "2025-07-01",
        "start": {"type": "fixed", "due_on": "2022-06-10"},
        "motion": "timely"
    })
}

#[test]
fn expired_claim_requires_a_timely_motion_but_always_bars_unilateral_actions() {
    for (motion, effect) in [
        ("unknown", CourtEffect::MotionUnknown),
        ("absent", CourtEffect::CannotApplyExOfficio),
        ("late", CourtEffect::CannotApplyExOfficio),
        ("timely", CourtEffect::GroundForDenial),
    ] {
        let mut input = debt();
        input["motion"] = json!(motion);
        let result = evaluate(input, 199);
        assert_eq!(result.status, Status::Expired);
        assert_eq!(result.court_effect, effect, "{motion}");
        assert!(result.unilateral_actions_barred);
    }
}

#[test]
fn motion_on_the_last_day_does_not_establish_a_defense() {
    let mut input = debt();
    input["as_of"] = json!("2025-06-10");
    let result = evaluate(input, 199);
    assert_eq!(result.status, Status::Running);
    assert_eq!(result.court_effect, CourtEffect::NoLimitationDefense);
    assert!(!result.unilateral_actions_barred);
}

fn restoration() -> Value {
    let mut input = debt();
    input["restoration"] = json!({
        "claimant": "citizen", "reason": "Тяжёлая болезнь",
        "from": "2025-05-01", "through": "2025-06-10"
    });
    input
}

#[test]
fn personal_circumstances_require_a_court_decision() {
    for (decision, effect) in [
        ("pending", CourtEffect::NeedsJudicialAssessment),
        ("granted", CourtEffect::Restored),
        ("denied", CourtEffect::GroundForDenial),
    ] {
        let mut input = restoration();
        input["restoration"]["decision"] = json!(decision);
        assert_eq!(evaluate(input, 205).court_effect, effect, "{decision}");
    }
}

#[test]
fn restoration_excludes_business_claims_and_early_circumstances() {
    for claimant in ["business", "legal_entity"] {
        let mut input = restoration();
        input["restoration"]["claimant"] = json!(claimant);
        assert_eq!(
            evaluate(input, 205).court_effect,
            CourtEffect::GroundForDenial
        );
    }

    let mut early = restoration();
    early["restoration"]["from"] = json!("2024-10-01");
    early["restoration"]["through"] = json!("2024-11-30");
    assert_eq!(
        evaluate(early, 205).court_effect,
        CourtEffect::GroundForDenial
    );
}

#[test]
fn only_performance_after_expiry_is_non_returnable_and_does_not_restart_time() {
    let mut input = debt();
    input["events"] = json!([
        {"type": "performance", "on": "2025-06-09"},
        {"type": "performance", "on": "2025-06-10"},
        {"type": "performance", "on": "2025-06-11"}
    ]);
    let result = evaluate(input, 206);
    assert_eq!(result.non_returnable, [date("2025-06-11")]);
    assert_eq!(result.last_day, Some(date("2025-06-10")));
    assert_eq!(result.status, Status::Expired);
}

#[test]
fn both_grounds_for_accessory_expiry_work_without_a_separate_start() {
    for main in ["expired", "writ_deadline_missed"] {
        let result = evaluate(
            json!({
                "as_of": "2025-07-01",
                "claim": {"type": "accessory", "main": main},
                "motion": "timely"
            }),
            207,
        );
        assert_eq!(result.status, Status::Expired, "{main}");
        assert_eq!(result.court_effect, CourtEffect::GroundForDenial);
    }
}

#[test]
fn current_main_claim_leaves_the_accessory_period_to_be_checked() {
    let mut input = debt();
    input["claim"] = json!({"type": "accessory", "main": "current"});
    let result = evaluate(input, 207);
    assert_eq!(result.status, Status::Expired);
    assert_eq!(result.last_day, Some(date("2025-06-10")));
}

#[test]
fn exempt_claims_have_no_last_day_even_with_a_motion() {
    for claim in [
        json!({"type": "personal_rights"}),
        json!({"type": "bank_deposit"}),
        json!({"type": "negatory"}),
        json!({"type": "statutory_exemption", "law": "Специальный закон (тест)"}),
    ] {
        let result = evaluate(
            json!({
                "as_of": "2025-07-01", "claim": claim, "motion": "timely"
            }),
            208,
        );
        assert_eq!(result.status, Status::Exempt, "{claim}");
        assert_eq!(result.last_day, None);
        assert_eq!(result.court_effect, CourtEffect::NoLimitationDefense);
        assert!(!result.unilateral_actions_barred);
    }
}

#[test]
fn health_compensation_uses_filing_date_and_never_predates_the_right() {
    for (right_arose, exception, expected) in [
        ("2020-02-12", false, "2022-05-16"),
        ("2024-02-12", false, "2024-02-12"),
        ("2020-02-12", true, "2020-02-12"),
    ] {
        let result = evaluate(
            json!({
                "as_of": "2025-07-01",
                "claim": {
                    "type": "life_or_health",
                    "right_arose": right_arose,
                    "filed_on": "2025-05-16",
                    "terrorism_exception": exception
                }
            }),
            208,
        );
        assert_eq!(result.status, Status::Exempt);
        assert_eq!(result.compensation_from, Some(date(expected)));
    }
}
