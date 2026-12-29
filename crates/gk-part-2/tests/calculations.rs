use chrono::NaiveDate;
use gk_part_1::{chapter11::Calendar, chapter12::Status, part1::money::Rate};
use gk_part_2::{
    enrichment::{Enrichment, EnrichmentResult, FirstDay, Transfer},
    harm::{Earnings, HarmIndex, LostEarnings},
    periods::{Basis, ContractPeriod},
    sale::{Defect, Exchange, ExchangeResult, Stock},
};
use legal_core::{Fact, IssueKind, Outcome, Report};

fn date(s: &str) -> NaiveDate {
    s.parse().unwrap()
}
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

fn exchange() -> Exchange {
    Exchange {
        standard_case: true,
        delivered_on: date("2025-02-16"),
        requested_on: date("2025-03-03"),
        calendar: Calendar::Federal,
        extended_days: None,
        excluded_by_list: false,
        unused: true,
        properties_preserved: true,
        purchase_proven: true,
        paid_kopecks: 1500,
        stock: Stock::Unavailable,
    }
}

#[test]
fn exchange_rolls_sunday_over_before_comparing_and_uses_longer_offer() {
    let mut r = exchange();
    let last_day = date("2025-03-03");
    assert_eq!(
        resolved(r.evaluate()),
        ExchangeResult::Refund {
            last_day,
            refund_kopecks: 1500
        }
    );
    r.requested_on = date("2025-03-04");
    r.extended_days = 7.try_into().ok();
    assert_eq!(resolved(r.evaluate()), ExchangeResult::Late { last_day });
    r.extended_days = 20.try_into().ok();
    assert!(matches!(
        resolved(r.evaluate()),
        ExchangeResult::Refund { .. }
    ));
}

#[test]
fn price_differences_and_unconfirmed_replacement() {
    let mut r = exchange();
    for (price, buyer, seller) in [(1700, 200, 0), (1500, 0, 0), (1000, 0, 500)] {
        r.stock = Stock::Available(price);
        assert_eq!(
            resolved(r.evaluate()),
            ExchangeResult::Exchange {
                last_day: date("2025-03-03"),
                buyer_pays_kopecks: buyer,
                seller_pays_kopecks: seller
            }
        );
    }
    r.stock = Stock::Unknown;
    assert_eq!(stopped(r.evaluate()), IssueKind::MissingFacts);
    r.unused = false;
    assert_eq!(resolved(r.evaluate()), ExchangeResult::ConditionsFailed);
    r.excluded_by_list = true;
    assert_eq!(resolved(r.evaluate()), ExchangeResult::Excluded);
    r.requested_on = date("2025-01-31");
    assert_eq!(stopped(r.evaluate()), IssueKind::InvalidInput);
}

fn defect() -> Defect {
    Defect {
        standard_case: true,
        transferred_on: date("2022-05-02"),
        delivered_on: Some(date("2022-05-12")),
        notice_on: Some(date("2024-05-10")),
        proven_discovery_on: None,
        should_have_discovered_on: None,
        as_of: date("2026-11-12"),
        reasonable: Fact::Known(true),
        motion: Default::default(),
        events: vec![],
        calendar: Calendar::AllDays,
    }
}

#[test]
fn discovery_and_claim_do_not_share_a_single_cutoff() {
    let mut r = defect();
    let out = r.evaluate();
    assert!(out.steps.iter().any(|s| s.explanation.contains("38-П")));
    assert!(out.steps.iter().any(|s| s.provision.article == 200));
    let answer = resolved(out);
    assert_eq!(answer.discovery_limit, date("2024-05-12"));
    let limitation = answer.limitation.unwrap();
    assert_eq!(limitation.status, Status::Running);
    assert_eq!(limitation.starts_on, Some(date("2024-05-11")));
    assert_eq!(limitation.last_day, Some(date("2027-05-10")));
    r.should_have_discovered_on = Some(date("2023-02-01"));
    let l = resolved(r.evaluate()).limitation.unwrap();
    assert_eq!(l.status, Status::Expired);
    assert_eq!(l.last_day, Some(date("2026-02-01")));
}

#[test]
fn proof_can_overcome_a_late_notice_and_earlier_delivery_matters() {
    let mut r = defect();
    r.notice_on = Some(date("2024-05-13"));
    assert_eq!(stopped(r.evaluate()), IssueKind::MissingFacts);
    r.proven_discovery_on = Some(date("2024-05-12"));
    assert!(resolved(r.evaluate()).within_period);
    r.notice_on = None;
    assert!(resolved(r.evaluate()).within_period);
    r.delivered_on = None;
    let late = resolved(r.evaluate());
    assert!(!late.within_period && late.limitation.is_none());
    r.proven_discovery_on = None;
    assert_eq!(stopped(r.evaluate()), IssueKind::MissingFacts);
}

#[test]
fn reasonableness_is_a_separate_fact() {
    let mut r = defect();
    r.reasonable = Fact::Unknown;
    assert_eq!(stopped(r.evaluate()), IssueKind::MissingFacts);
    r.reasonable = Fact::Disputed;
    assert_eq!(stopped(r.evaluate()), IssueKind::NeedsAssessment);
    r.reasonable = Fact::Known(false);
    assert!(!resolved(r.evaluate()).within_period);
    r.proven_discovery_on = Some(date("2024-06-20"));
    assert_eq!(stopped(r.evaluate()), IssueKind::InvalidInput);
}

#[test]
fn every_contract_period_selects_its_legal_basis() {
    use Basis::*;
    for (basis, n, expected) in [
        (SupplyTerms, 507, "2025-03-02"),
        (PublicSupplyDraft, 529, "2025-03-02"),
        (ReplaceBuyer, 530, "2025-03-02"),
        (LoanDemand, 810, "2025-03-02"),
        (AccountBalance, 859, "2025-02-07"),
        (LetterOfCredit, 871, "2025-02-05"),
        (ChequeNotice, 884, "2025-02-02"),
        (HiddenShortage, 911, "2025-02-03"),
        (ExtraStorage, 923, "2025-03-02"),
        (CommissionProperty, 1004, "2025-02-15"),
        (Winnings, 1063, "2025-02-10"),
    ] {
        let out = ContractPeriod {
            standard_case: true,
            calendar: Calendar::AllDays,
            basis,
            anchor: date("2025-01-31"),
        }
        .evaluate();
        assert_eq!(out.steps[0].provision.article, n);
        assert_eq!(resolved(out).last_day, date(expected));
    }
}

#[test]
fn five_workdays_and_two_workdays_include_working_saturday() {
    let mut r = ContractPeriod {
        standard_case: true,
        calendar: Calendar::Federal,
        basis: Basis::LetterOfCredit,
        anchor: date("2025-10-31"),
    };
    assert_eq!(resolved(r.evaluate()).last_day, date("2025-11-10"));
    r.basis = Basis::ChequeNotice;
    assert_eq!(resolved(r.evaluate()).last_day, date("2025-11-05"));
    r.anchor = date("2020-06-23");
    assert_eq!(stopped(r.evaluate()), IssueKind::MissingFacts);
}

#[test]
fn earnings_keep_fractional_kopecks_until_the_end() {
    let mut r = LostEarnings {
        standard_case: true,
        earnings: Earnings::Employment {
            months_kopecks: vec![2, 3],
        },
        loss_basis_points: 5000,
        necessary_costs_kopecks: 200,
    };
    let v = resolved(r.evaluate());
    assert_eq!(v.lost_kopecks, 1);
    assert_eq!(v.total_kopecks, 201);
    r.earnings = Earnings::Employment {
        months_kopecks: vec![3; 12],
    };
    assert_eq!(resolved(r.evaluate()).lost_kopecks, 2);
    r.earnings = Earnings::Unemployed {
        chosen_kopecks: 90000,
        federal_minimum_kopecks: 100000,
    };
    assert_eq!(resolved(r.evaluate()).lost_kopecks, 50000);
    r.loss_basis_points = 10001;
    assert_eq!(stopped(r.evaluate()), IssueKind::InvalidInput);
}

#[test]
fn income_errors_and_extreme_amounts() {
    let mut r = LostEarnings {
        standard_case: true,
        earnings: Earnings::Employment {
            months_kopecks: vec![u64::MAX; 12],
        },
        loss_basis_points: 10000,
        necessary_costs_kopecks: 0,
    };
    assert_eq!(resolved(r.evaluate()).total_kopecks, u64::MAX);
    r.necessary_costs_kopecks = 1;
    assert_eq!(stopped(r.evaluate()), IssueKind::InvalidInput);
    for n in [0, 13] {
        r.earnings = Earnings::Employment {
            months_kopecks: vec![10; n],
        };
        assert_eq!(stopped(r.evaluate()), IssueKind::InvalidInput);
    }
}

#[test]
fn indexation_uses_growth_only() {
    let mut r = HarmIndex {
        standard_case: true,
        payment_kopecks: 201,
        previous_minimum_kopecks: 200,
        current_minimum_kopecks: 300,
    };
    assert_eq!(resolved(r.evaluate()).payment_kopecks, 302);
    r.current_minimum_kopecks = 190;
    assert_eq!(resolved(r.evaluate()).payment_kopecks, 201);
    r.previous_minimum_kopecks = 0;
    assert_eq!(stopped(r.evaluate()), IssueKind::InvalidInput);
    r.previous_minimum_kopecks = 1;
    r.current_minimum_kopecks = u64::MAX;
    assert_eq!(stopped(r.evaluate()), IssueKind::InvalidInput);
}

fn enrichment() -> Enrichment {
    Enrichment {
        standard_case: true,
        principal_kopecks: 366000,
        received_on: date("2024-02-01"),
        through: date("2024-03-01"),
        known_on: Fact::Known(date("2024-02-28")),
        first_day: Some(FirstDay::Following),
        rates: vec![Rate {
            from: date("2024-02-28"),
            through: date("2024-03-01"),
            basis_points: 1600,
        }],
        transfer: Transfer::Ordinary,
    }
}

#[test]
fn dated_enrichment_reuses_interest_calculation_and_retains_citations() {
    let mut r = enrichment();
    let answer = r.evaluate();
    for n in [1102, 1107, 395] {
        assert!(answer.steps.iter().any(|s| s.provision.article == n));
    }
    assert_eq!(
        resolved(answer),
        EnrichmentResult::Return {
            principal_kopecks: 366000,
            days: 2,
            interest_kopecks: 320,
            total_kopecks: 366320
        }
    );
    r.first_day = Some(FirstDay::Knowledge);
    assert!(matches!(
        resolved(r.evaluate()),
        EnrichmentResult::Return {
            days: 3,
            interest_kopecks: 480,
            ..
        }
    ));
    r.rates.clear();
    assert_eq!(stopped(r.evaluate()), IssueKind::MissingFacts);
    r.first_day = None;
    assert_eq!(stopped(r.evaluate()), IssueKind::NeedsAssessment);
}

#[test]
fn exceptions_precede_interest_and_do_not_imply_the_converse() {
    let mut r = enrichment();
    r.known_on = Fact::Unknown;
    r.rates.clear();
    for (transfer, subpoint) in [
        (
            Transfer::EarlyPerformance {
                agreed_return: false,
            },
            1,
        ),
        (Transfer::AfterLimitation, 2),
        (
            Transfer::Subsistence {
                good_faith: true,
                counting_error: false,
            },
            3,
        ),
        (
            Transfer::NonexistentDebt {
                knew_or_charity_proven: true,
            },
            4,
        ),
    ] {
        r.transfer = transfer;
        assert_eq!(
            resolved(r.evaluate()),
            EnrichmentResult::Excluded { subpoint }
        );
    }
    r.transfer = Transfer::Subsistence {
        good_faith: true,
        counting_error: true,
    };
    assert_eq!(stopped(r.evaluate()), IssueKind::NeedsAssessment);
}
