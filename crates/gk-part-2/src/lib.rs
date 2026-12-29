//! Часть вторая Гражданского кодекса. Для дела с нормами из обеих
//! частей используйте [combined::Case].
#![forbid(unsafe_code)]

pub mod deposit;
pub mod enrichment;
pub mod harm;
pub mod loan;
pub mod periods;
pub mod sale;
pub mod supply;

pub use legal_core::catalog::{Answer, Article, Branch, Decision, Facts, RuleCheck, Uncertainty};
use legal_core::{RuleSet, catalog::Catalog};
use std::sync::LazyLock;

pub const RULES: RuleSet = RuleSet {
    title: "ГК РФ, часть вторая (№ 14-ФЗ)",
    edition: "ред. от 24.06.2025, с изм. от 09.06.2026",
    source: "https://www.consultant.ru/document/cons_doc_LAW_9027/",
    version: env!("CARGO_PKG_VERSION"),
};

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    Catalog::from_tables(
        RULES,
        include_str!("../rules/chapters.psv"),
        include_str!("../rules/index.psv"),
        &[
            include_str!("../rules/sales.psv"),
            include_str!("../rules/works.psv"),
            include_str!("../rules/services.psv"),
            include_str!("../rules/liability.psv"),
        ],
    )
});

pub fn articles() -> &'static [Article] {
    CATALOG.articles()
}
pub fn article(number: &str) -> Option<&'static Article> {
    CATALOG.article(number)
}
pub fn branch(id: &str) -> Option<&'static Branch> {
    CATALOG.branch(id)
}

/// Общая точка входа для CLI и приложений, работающих с обеими частями.
pub mod combined {
    use super::{Article, Branch};
    use gk_part_1::part1;

    pub fn articles() -> impl Iterator<Item = &'static Article> {
        part1::articles().iter().chain(super::articles())
    }
    pub fn article(n: &str) -> Option<&'static Article> {
        part1::article(n).or_else(|| super::article(n))
    }
    pub fn branch(id: &str) -> Option<&'static Branch> {
        part1::branch(id).or_else(|| super::branch(id))
    }

    gk_part_1::declare_gk_case! {
        Exchange(super::sale::Exchange) => super::sale::ExchangeResult,
        Defect(super::sale::Defect) => super::sale::DefectResult,
        SupplyLoss(super::supply::SupplyLoss) => super::supply::SupplyResult,
        Loan(super::loan::Loan) => super::loan::LoanResult,
        Deposit(super::deposit::Deposit) => super::deposit::DepositResult,
        ContractPeriod(super::periods::ContractPeriod) => super::periods::Boundary,
        LostEarnings(super::harm::LostEarnings) => super::harm::Compensation,
        HarmIndex(super::harm::HarmIndex) => super::harm::Indexed,
        Enrichment(super::enrichment::Enrichment) => super::enrichment::EnrichmentResult,
    }
}
