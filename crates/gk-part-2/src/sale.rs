//! Обмен качественного товара и сроки по недостаткам без гарантии.
//! Для п. 2 ст. 477 применён [п. 3 Постановления КС РФ от 09.06.2026 № 38-П](https://www.consultant.ru/document/cons_doc_LAW_536314/).
use super::RULES;
use chrono::NaiveDate as Date;
use gk_part_1::{
    chapter11::{self, Action, Anchor, Calendar, Period, Source, Term},
    chapter12,
};
use legal_core::{Fact, Issue, IssueKind, Provision, Report};
use serde::{Deserialize, Serialize};
use std::{
    fmt::{self, Display},
    num::NonZeroU32,
};

const EXCHANGE: Provision = Provision::article(502);
const DISCOVERY: Provision = Provision::article(477).point(2);

#[derive(Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum Stock {
    Available(u64),
    Unavailable,
    Unknown,
}

/// Обычная розничная продажа непродовольственной вещи надлежащего качества.
/// Подтверждение охватывает допустимую причину, место и порядок обмена.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Exchange {
    pub standard_case: bool,
    pub delivered_on: Date,
    pub requested_on: Date,
    pub extended_days: Option<NonZeroU32>,
    pub excluded_by_list: bool,
    pub unused: bool,
    pub properties_preserved: bool,
    pub purchase_proven: bool,
    pub paid_kopecks: u64,
    /// Цена подходящей замены либо явно подтверждённое отсутствие.
    pub stock: Stock,
    #[serde(default)]
    pub calendar: Calendar,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
#[serde(tag = "result", rename_all = "snake_case")]
pub enum ExchangeResult {
    Excluded,
    ConditionsFailed,
    Late {
        last_day: Date,
    },
    Refund {
        last_day: Date,
        refund_kopecks: u64,
    },
    Exchange {
        last_day: Date,
        buyer_pays_kopecks: u64,
        seller_pays_kopecks: u64,
    },
}

impl Exchange {
    pub fn evaluate(&self) -> Report<ExchangeResult> {
        let p = EXCHANGE.point(1);
        Report::evaluate(RULES, |trace| {
            if !self.standard_case {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    p,
                    "exchange_scope",
                    "Уточните основание обмена и применимые специальные правила продажи.",
                ));
            }
            if self.requested_on < self.delivered_on
                || self.paid_kopecks == 0
                || matches!(self.stock, Stock::Available(0))
            {
                return Err(Issue::new(
                    IssueKind::InvalidInput,
                    p,
                    "exchange_input",
                    "Проверьте порядок дат и положительность цен.",
                ));
            }
            if self.excluded_by_list {
                trace.apply(EXCHANGE.point(2), "Товар отнесён к перечню исключений.");
                return Ok(ExchangeResult::Excluded);
            }
            trace.apply(p,format!("Не использовался — {}. Свойства сохранены — {}. Покупка у продавца доказана — {}.",yes(self.unused),yes(self.properties_preserved),yes(self.purchase_proven)));
            if !(self.unused && self.properties_preserved && self.purchase_proven) {
                return Ok(ExchangeResult::ConditionsFailed);
            }
            let days = self.extended_days.map_or(14, NonZeroU32::get).max(14);
            trace.apply(
                p,
                format!(
                    "Товар передан {}. Для обмена берём {days} дней с учётом минимума в 14 дней.",
                    self.delivered_on
                ),
            );
            let mut req = chapter11::Request::new(
                if days > 14 {
                    Source::Transaction
                } else {
                    Source::Law
                },
                Term::Period {
                    from: Anchor::Date {
                        date: self.delivered_on,
                    },
                    period: Period::Days {
                        count: NonZeroU32::new(days).expect("минимум 14"),
                    },
                },
            );
            req.calendar = self.calendar;
            req.action = Action::DateOnly {};
            let last_day = trace.include(req.evaluate())?.last_day;
            trace.apply(
                p,
                format!(
                    "Обращение {}. Последний день включительно — {last_day}.",
                    self.requested_on
                ),
            );
            if self.requested_on > last_day {
                return Ok(ExchangeResult::Late { last_day });
            }
            match self.stock {
                Stock::Unavailable => {
                    trace.apply(p,format!("Подходящей замены у продавца нет. При возврате товара возмещается вся цена {} коп.",self.paid_kopecks));
                    Ok(ExchangeResult::Refund {
                        last_day,
                        refund_kopecks: self.paid_kopecks,
                    })
                }
                Stock::Available(price) => {
                    let buyer = price.saturating_sub(self.paid_kopecks);
                    let seller = self.paid_kopecks.saturating_sub(price);
                    trace.apply(
                        p,
                        format!(
                            "Цена замены {price} коп., уплачено {} коп. Разница {} коп.",
                            self.paid_kopecks,
                            price.abs_diff(self.paid_kopecks)
                        ),
                    );
                    Ok(ExchangeResult::Exchange {
                        last_day,
                        buyer_pays_kopecks: buyer,
                        seller_pays_kopecks: seller,
                    })
                }
                Stock::Unknown => Err(Issue::new(
                    IssueKind::MissingFacts,
                    p,
                    "exchange_stock",
                    "Для выбора между обменом и возвратом нужно установить наличие подходящей замены.",
                )),
            }
        })
    }
}

fn yes(v: bool) -> &'static str {
    if v { "да" } else { "нет" }
}

impl Display for ExchangeResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Excluded => f.write_str("Товар исключён из обмена по этому основанию."),
            Self::ConditionsFailed => f.write_str("Условия обмена по статье 502 не выполнены."),
            Self::Late { last_day } => write!(f, "Срок обмена закончился {last_day}."),
            Self::Refund { refund_kopecks, .. } => write!(
                f,
                "При возврате товара продавец возвращает {refund_kopecks} коп."
            ),
            Self::Exchange {
                buyer_pays_kopecks,
                seller_pays_kopecks,
                ..
            } => {
                if *buyer_pays_kopecks > 0 {
                    write!(f, "Обмен с доплатой покупателя {buyer_pays_kopecks} коп.")
                } else if *seller_pays_kopecks > 0 {
                    write!(
                        f,
                        "При обмене продавец возвращает {seller_pays_kopecks} коп."
                    )
                } else {
                    f.write_str("Обмен без доплаты.")
                }
            }
        }
    }
}

/// Пункт 2 статьи 477. Только товары без гарантии и срока годности.
/// Продавец известен с передачи, нарушения и применимость общего режима
/// уже установлены. Дата доставки берётся для отправленного товара.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Defect {
    pub standard_case: bool,
    pub transferred_on: Date,
    pub delivered_on: Option<Date>,
    pub notice_on: Option<Date>,
    pub proven_discovery_on: Option<Date>,
    pub should_have_discovered_on: Option<Date>,
    #[serde(default)]
    pub reasonable: Fact<bool>,
    pub as_of: Date,
    #[serde(default)]
    pub events: Vec<chapter12::Event>,
    #[serde(default)]
    pub motion: chapter12::Motion,
    #[serde(default)]
    pub calendar: Calendar,
}

#[derive(Debug, Serialize, PartialEq, Eq)]
pub struct DefectResult {
    pub discovery_limit: Date,
    pub discovered_on: Date,
    pub within_period: bool,
    pub limitation: Option<chapter12::Assessment>,
}

impl Defect {
    pub fn evaluate(&self) -> Report<DefectResult> {
        Report::evaluate(RULES, |trace| {
            let p = DISCOVERY;
            if !self.standard_case {
                return Err(Issue::new(
                    IssueKind::NeedsAssessment,
                    p,
                    "defect_scope",
                    "Проверьте гарантию, срок годности, более длительные и специальные сроки и основание требования к продавцу.",
                ));
            }
            let anchor = self.delivered_on.unwrap_or(self.transferred_on);
            if anchor < self.transferred_on
                || anchor > self.as_of
                || [
                    self.proven_discovery_on,
                    self.notice_on,
                    self.should_have_discovered_on,
                ]
                .into_iter()
                .flatten()
                .any(|day| day < anchor || day > self.as_of)
                || matches!((self.proven_discovery_on,self.notice_on),(Some(proof),Some(notice)) if proof>notice)
            {
                return Err(Issue::new(
                    IssueKind::InvalidInput,
                    p,
                    "defect_dates",
                    "Проверьте последовательность передачи, доставки, обнаружения, извещения и даты оценки.",
                ));
            }
            trace.apply(p,format!("Исходная дата {} — {anchor}. Нет гарантии, срока годности и специального продления.",if self.delivered_on.is_some(){"доставки в место назначения"}else{"передачи"}));
            let mut req = chapter11::Request::new(
                Source::Law,
                Term::Period {
                    from: Anchor::Date { date: anchor },
                    period: Period::Years {
                        count: NonZeroU32::new(2).unwrap(),
                    },
                },
            );
            req.action = Action::DateOnly {};
            req.rollover=chapter11::Rollover::Fixed("Для фактического обнаружения оцениваем календарную двухлетнюю границу без переноса на рабочий день.".into());
            let discovery_limit = trace.include(req.evaluate())?.last_day;
            trace.interpret(p,"Пункт 3 постановления КС РФ от 09.06.2026 № 38-П. Давность для предъявления иска проверяется отдельно от периода обнаружения.");
            if let Some(day) = self.notice_on {
                trace.apply(Provision::article(483).point(1),format!("Продавец извещён {day}. Своевременность самого извещения проверяется отдельно."));
            }
            let discovered_on = match (self.proven_discovery_on, self.notice_on) {
                (Some(day), _) => {
                    trace.apply(p, format!("Доказана дата обнаружения {day}."));
                    day
                }
                (None, Some(day)) if day <= discovery_limit => {
                    trace.interpret(p,"При отсутствии доказательств иной даты учитываем своевременное извещение как дату обнаружения.");
                    day
                }
                _ => {
                    return Err(Issue::new(
                        IssueKind::MissingFacts,
                        p,
                        "discovery_proof",
                        format!(
                            "Нет извещения к {discovery_limit}. Покупателю нужно доказать обнаружение недостатка в пределах этого срока."
                        ),
                    ));
                }
            };
            if discovered_on > discovery_limit || self.reasonable == Fact::Known(false) {
                trace.apply(p,format!("Недостаток обнаружен {discovered_on}, граница {discovery_limit}. Превышена календарная граница или установлено нарушение разумного срока."));
                return Ok(DefectResult {
                    discovery_limit,
                    discovered_on,
                    within_period: false,
                    limitation: None,
                });
            }
            if self.reasonable != Fact::Known(true) {
                return Err(Issue::new(
                    if self.reasonable == Fact::Disputed {
                        IssueKind::NeedsAssessment
                    } else {
                        IssueKind::MissingFacts
                    },
                    p,
                    "reasonable_discovery",
                    "Подтвердите разумность срока обнаружения. Попадания в два года недостаточно.",
                ));
            }
            let knowledge = self
                .should_have_discovered_on
                .map_or(discovered_on, |d| d.min(discovered_on));
            trace.apply(p,format!("Срок обнаружения соблюдён. Узнал или должен был узнать {knowledge}. Продавец известен с момента передачи."));
            let mut claim = chapter12::Request::new(
                self.as_of,
                chapter12::Start::Knowledge {
                    violation_on: self.transferred_on,
                    violation_known: Fact::Known(knowledge),
                    defendant_known: Fact::Known(self.transferred_on),
                },
            );
            claim.events.clone_from(&self.events);
            claim.calendar = self.calendar;
            claim.motion = self.motion;
            let limitation = trace.include(claim.evaluate())?;
            Ok(DefectResult {
                discovery_limit,
                discovered_on,
                within_period: true,
                limitation: Some(limitation),
            })
        })
    }
}

impl Display for DefectResult {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "Недостаток обнаружен {}. Двухлетняя граница — {}. ",
            self.discovered_on, self.discovery_limit
        )?;
        match &self.limitation {
            Some(r) => write!(f, "Условие о сроке обнаружения выполнено. {r}"),
            None => f.write_str(
                "Условие о сроке обнаружения не выполнено. Давность отдельно не рассчитана.",
            ),
        }
    }
}
