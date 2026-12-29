use chrono::{NaiveDate, NaiveDateTime};
use gk_part_1::{
    chapter11::{Action, Calendar, Timing},
    chapter12::Status,
    part1::{
        formation::{Formation, FormationResult as F, LateReaction, Response},
        periods::{Basis, DemandClaim, Power, PowerLimit, StatutoryPeriod},
        vote::{Mode, Vote},
    },
};
use legal_core::{Fact, IssueKind, Outcome, Report};

fn resolved<T>(report: Report<T>) -> T {
    match report.outcome {
        Outcome::Resolved(v) => v,
        Outcome::Unresolved(e) => panic!("{e:?}"),
    }
}
fn stopped<T>(report: Report<T>) -> IssueKind {
    let Outcome::Unresolved(e) = report.outcome else {
        panic!("ожидался незавершённый расчёт")
    };
    e.kind
}
fn date(s: &str) -> NaiveDate {
    s.parse().unwrap()
}
fn moment(s: &str) -> NaiveDateTime {
    s.parse().unwrap()
}

#[test]
fn quorum_is_inclusive_majority_is_strict_and_cannot_overflow() {
    let mut v = Vote {
        mode: Mode::Meeting,
        standard_case: true,
        total: 8,
        participants: 4,
        in_favor: 2,
    };
    let result = resolved(v.evaluate());
    assert!(result.quorum_met);
    assert!(!result.majority_met && !result.passed);
    v.in_favor = 3;
    assert!(resolved(v.evaluate()).passed);
    v.mode = Mode::Absentee;
    v.total = 9;
    let report = v.evaluate();
    assert_eq!(report.steps[0].provision.to_string(), "п. 1.1 ст. 181.2");
    let result = resolved(report);
    assert!(!result.quorum_met && result.majority_met && !result.passed);
    v.total = u64::MAX;
    v.participants = u64::MAX;
    v.in_favor = 1 << 63;
    assert!(resolved(v.evaluate()).passed);
    v.participants = 0;
    assert_eq!(stopped(v.evaluate()), IssueKind::InvalidInput);
    v.standard_case = false;
    assert_eq!(stopped(v.evaluate()), IssueKind::NeedsAssessment);
}

#[test]
fn statutory_periods_use_their_own_anchor_rule_before_chapter_11() {
    use Basis::*;
    for (basis, day, article) in [
        (PartnershipConversion, "2025-07-31", 81),
        (CooperativeBalance, "2026-01-31", 106),
        (RestoreRecords, "2025-02-28", 148),
        (StrayAnimal, "2025-02-03", 230),
        (PledgePurchase, "2025-02-10", 350),
        (PledgeRetention, "2025-02-28", 350),
        (GuaranteeReview, "2025-02-05", 375),
        (ImmovableShare, "2025-02-28", 250),
        (MovableShare, "2025-02-10", 250),
        (OnDemand, "2025-02-07", 314),
        (Preliminary, "2026-01-31", 429),
        (CompelContract, "2025-07-31", 429),
        (OptionAcceptance, "2026-01-31", 429),
        (MandatoryOffer, "2025-03-02", 445),
        (DisagreementReply, "2025-03-02", 445),
        (ContractDispute, "2025-07-31", 446),
        (ChangeProposal, "2025-03-02", 452),
    ] {
        let request = StatutoryPeriod {
            basis,
            standard_case: true,
            anchor: date("2025-01-31"),
            calendar: Calendar::AllDays,
            action: Action::DateOnly {},
        };
        let report = request.evaluate();
        assert_eq!(report.steps[0].provision.article, article);
        assert!(report.steps.iter().any(|s| s.provision.article == 191));
        assert_eq!(resolved(report).last_day, date(day));
    }
}

#[test]
fn action_after_the_rollover_and_special_period() {
    let mut r = StatutoryPeriod {
        basis: Basis::ChangeProposal,
        standard_case: true,
        anchor: date("2025-01-31"),
        calendar: Calendar::Federal,
        action: Action::General {
            performed_at: Some(moment("2025-03-04T00:00:00")),
        },
    };
    let result = resolved(r.evaluate());
    assert_eq!(result.last_day, date("2025-03-03"));
    assert_eq!(result.timing, Some(Timing::Late));
    r.standard_case = false;
    assert_eq!(stopped(r.evaluate()), IssueKind::NeedsAssessment);
}

#[test]
fn demand_passes_the_adjusted_day_into_limitation() {
    let mut r = DemandClaim {
        standard_case: true,
        incurred_on: date("2023-10-20"),
        demanded_on: date("2024-02-17"),
        as_of: date("2026-12-29"),
        calendar: Calendar::Federal,
        events: vec![],
        motion: Default::default(),
    };
    let report = r.evaluate();
    let steps: Vec<_> = report.steps.iter().map(|s| s.provision.article).collect();
    assert!(steps.contains(&314) && steps.contains(&193) && steps.contains(&200));
    let answer = resolved(report);
    assert_eq!(answer.performance.nominal_last_day, date("2024-02-24"));
    assert_eq!(answer.performance.last_day, date("2024-02-26"));
    assert_eq!(answer.limitation.starts_on, Some(date("2024-02-27")));
    assert_eq!(answer.limitation.last_day, Some(date("2027-02-26")));
    assert_eq!(answer.limitation.status, Status::Running);
    r.incurred_on = date("2024-04-15");
    assert_eq!(stopped(r.evaluate()), IssueKind::InvalidInput);
}

#[test]
fn undated_power_is_different_from_unknown_and_foreign_notarization() {
    let mut p = Power {
        issued: Fact::Known(None),
        notarized: true,
        for_abroad: true,
    };
    assert_eq!(resolved(p.evaluate()), PowerLimit::Void);
    p.issued = Fact::Unknown;
    assert_eq!(stopped(p.evaluate()), IssueKind::MissingFacts);
    p.issued = Fact::Disputed;
    assert_eq!(stopped(p.evaluate()), IssueKind::NeedsAssessment);
    p.issued = Fact::Known(Some(date("2024-02-29")));
    assert_eq!(resolved(p.evaluate()), PowerLimit::UntilRevocation);
    p.for_abroad = false;
    assert_eq!(
        resolved(p.evaluate()),
        PowerLimit::Year {
            nominal_last_day: date("2025-02-28")
        }
    );
}

fn formation() -> Formation {
    Formation {
        standard_case: true,
        offer_received: moment("2025-03-10T14:00:00"),
        offer_withdrawal_received: None,
        cutoff_exclusive: moment("2025-03-13T00:00:00"),
        response: Response::Acceptance,
        sent: moment("2025-03-12T13:00:00"),
        received: moment("2025-03-12T23:59:59"),
        acceptance_withdrawal_received: None,
        late_reaction: None,
        dispatched_in_due_time: None,
    }
}

#[test]
fn response_times_must_not_be_silently_truncated() {
    let mut request = serde_json::to_value(formation()).unwrap();
    request["received"] = "2025-03-12T23:59:59.1234567890".into();
    assert!(serde_json::from_value::<Formation>(request).is_err());
}

#[test]
fn simultaneous_withdrawals_and_counteroffer() {
    let mut f = formation();
    assert_eq!(resolved(f.evaluate()), F::Concluded);
    f.offer_withdrawal_received = Some(f.offer_received);
    assert_eq!(resolved(f.evaluate()), F::OfferWithdrawn);
    f.offer_withdrawal_received = Some(f.sent);
    assert_eq!(resolved(f.evaluate()), F::Concluded);
    f.acceptance_withdrawal_received = Some(f.received);
    assert_eq!(resolved(f.evaluate()), F::AcceptanceWithdrawn);
    f.acceptance_withdrawal_received = None;
    f.response = Response::Counteroffer;
    assert_eq!(resolved(f.evaluate()), F::NewOffer);
    f.response = Response::Rejection;
    assert_eq!(resolved(f.evaluate()), F::Rejected);
    f.received = f.offer_received;
    assert_eq!(stopped(f.evaluate()), IssueKind::InvalidInput);
}

#[test]
fn late_acceptance_requires_an_established_reaction() {
    let mut f = formation();
    f.received = f.cutoff_exclusive;
    assert_eq!(stopped(f.evaluate()), IssueKind::MissingFacts);
    f.late_reaction = Some(LateReaction::NoImmediateNotice);
    assert_eq!(stopped(f.evaluate()), IssueKind::NeedsAssessment);
    f.dispatched_in_due_time = Some(true);
    assert_eq!(resolved(f.evaluate()), F::Concluded);
    f.late_reaction = Some(LateReaction::NotifyDelayImmediately);
    assert_eq!(resolved(f.evaluate()), F::Late);
    f.late_reaction = Some(LateReaction::AcceptImmediately);
    assert_eq!(resolved(f.evaluate()), F::Concluded);
    f.late_reaction = Some(LateReaction::NoImmediateNotice);
    f.sent = f.cutoff_exclusive;
    assert_eq!(stopped(f.evaluate()), IssueKind::InvalidInput);
    f.dispatched_in_due_time = None;
    assert_eq!(resolved(f.evaluate()), F::Late);
}
