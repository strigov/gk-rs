//! Оглавление первой части, включая статьи, утратившие силу.
use legal_core::catalog::Catalog;
pub use legal_core::catalog::{Answer, Article, Branch, Decision, Facts, RuleCheck, Uncertainty};
use std::sync::LazyLock;

static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    Catalog::from_tables(
        super::RULES,
        include_str!("../../rules/chapters.psv"),
        include_str!("../../rules/index.psv"),
        &[
            include_str!("../../rules/persons.psv"),
            include_str!("../../rules/property.psv"),
            include_str!("../../rules/time.psv"),
            include_str!("../../rules/obligations.psv"),
            include_str!("../../rules/contracts.psv"),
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
