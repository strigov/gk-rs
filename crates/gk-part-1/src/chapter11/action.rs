use chrono::{NaiveDate, NaiveTime};
use legal_core::{Issue, IssueKind, Trace};

use super::{ART_193, ART_194, Action, Deadline, Nominal, Timing, WrittenDocument, tomorrow};

impl Action {
    pub(super) fn finish(
        self,
        nominal: Nominal,
        day: NaiveDate,
        trace: &mut Trace,
    ) -> Result<Deadline, Issue> {
        let mut deadline = Deadline {
            starts_at: nominal.start,
            nominal_last_day: nominal.day,
            last_day: day,
            cutoff_exclusive: None,
            timing: None,
        };
        let general = ART_194.point(1);
        let (rule, observed, closing) = match self {
            Self::DateOnly {} => return Ok(deadline),
            Self::General { performed_at } => {
                trace.apply(
                    general,
                    format!("Общая граница для действия — 24:00 дня {day}."),
                );
                (general, performed_at, None)
            }
            Self::Organization {
                closes_at,
                performed_at,
            } => {
                let closing = closes_at.ok_or_else(|| {
                    Issue::new(
                        IssueKind::MissingFacts,
                        general,
                        "operation_hours",
                        format!(
                            "Нужно время прекращения именно этой операции в организации за {day}."
                        ),
                    )
                })?;
                super::validate_time(closing, general)?;
                if closing == NaiveTime::MIN {
                    return Err(Issue::new(
                        IssueKind::NeedsAssessment,
                        general,
                        "midnight_closing",
                        format!(
                            "00:00 — начало дня {day}. Уточните часы приёма. Для круглосуточного приёма до конца дня используйте общий порядок."
                        ),
                    ));
                }
                trace.apply(
                    general,
                    format!("{day} организация прекращает соответствующие операции в {closing}."),
                );
                trace.interpret(
                    general,
                    "В сам момент прекращения операции приём уже закрыт.",
                );
                (general, performed_at, Some(closing))
            }
            Self::Postal {
                document,
                accepted_at,
            } => {
                let rule = ART_194.point(2);
                let name = match document {
                    WrittenDocument::Statement => "письменного заявления",
                    WrittenDocument::Notice => "письменного извещения",
                };
                trace.apply(rule, format!("Для {name} учитываем сдачу в организацию связи до 24:00 дня {day}. Дата доставки не влияет на эту проверку."));
                (rule, accepted_at, None)
            }
        };

        if let Some(at) = observed {
            super::validate_time(at.time(), rule)?;
        }

        // Внутридневной срок не продлевается до полуночи из-за способа подачи.
        let cutoff_exclusive = if let Some(hour) = nominal.time {
            if day != nominal.day {
                trace.interpret(
                    ART_193,
                    format!("При переносе часового срока на {day} сохраняем время {hour}."),
                );
            }
            let limit = closing.map_or(hour, |close| close.min(hour));
            trace.interpret(rule, format!("Учитываем ограничение часового срока до {hour}. Итоговая граница — {day} {limit}."));
            day.and_time(limit)
        } else if let Some(close) = closing {
            day.and_time(close)
        } else {
            let end = tomorrow(day, rule)?.and_time(NaiveTime::MIN);
            trace.apply(
                rule,
                format!("24:00 дня {day} соответствует началу следующих суток {end}."),
            );
            end
        };

        if nominal.start.is_some_and(|start| start >= cutoff_exclusive) {
            return Err(Issue::new(
                IssueKind::NeedsAssessment,
                rule,
                "no_action_window",
                "К началу срока операции уже прекращены. Нужно проверить режим работы и условия исполнения.",
            ));
        }

        deadline.cutoff_exclusive = Some(cutoff_exclusive);
        deadline.timing = observed.map(|actual| {
            let (result, explanation) = if nominal.start.is_some_and(|start| actual < start) {
                (Timing::BeforeStart, "раньше начала периода")
            } else if actual < cutoff_exclusive {
                (Timing::InTime, "раньше предельного момента")
            } else if actual == cutoff_exclusive {
                (Timing::Late, "ровно на исключённой границе срока")
            } else {
                (Timing::Late, "позднее предельного момента")
            };
            trace.apply(rule, format!("Сравниваем {actual} с границей {cutoff_exclusive}. Действие совершено {explanation}."));
            result
        });
        Ok(deadline)
    }
}
