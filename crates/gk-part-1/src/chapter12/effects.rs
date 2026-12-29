use super::{
    Assessment, Claim, Claimant, CourtEffect, Date, Decision, Issue, IssueKind, MainClaim, Months,
    Motion, Request, Restoration, Status, Trace, art, assess, final_window, invalid, range,
};

impl Assessment {
    pub(super) fn new(as_of: Date) -> Self {
        Self {
            as_of,
            status: Status::NotStarted,
            starts_on: None,
            nominal_last_day: None,
            last_day: None,
            court_effect: CourtEffect::NoLimitationDefense,
            unilateral_actions_barred: false,
            non_returnable: vec![],
            compensation_from: None,
        }
    }
}

impl Claim {
    /// Возвращает true, когда квалификации уже достаточно для вывода о давности.
    pub(super) fn classify(
        &self,
        answer: &mut Assessment,
        trace: &mut Trace,
    ) -> Result<bool, Issue> {
        let rule = art(208);
        let reason = match self {
            Self::Ordinary {} => return Ok(false),
            Self::Accessory { main } => {
                match main {
                    MainClaim::Current => {
                        trace.apply(art(207).point(1), "Давность по главному требованию не истекла. Проверяем собственный срок дополнительного требования.");
                        return Ok(false);
                    }
                    MainClaim::Expired => trace.apply(art(207).point(1), "Давность по главному требованию истекла. Это распространяется и на дополнительные требования, включая возникшие позднее."),
                    MainClaim::WritDeadlineMissed => trace.apply(art(207).point(2), "Пропущен срок предъявления исполнительного документа по главному требованию. Давность по дополнительному требованию считается истекшей."),
                }
                answer.status = Status::Expired;
                return Ok(true);
            }
            Self::PersonalRights {} => "Защита личных неимущественных прав или нематериальных благ без специального исключения.".to_owned(),
            Self::BankDeposit {} => "Вкладчик требует выдачи вклада от банка.".to_owned(),
            Self::Negatory {} => "Владелец требует устранить нарушение без лишения владения.".to_owned(),
            Self::StatutoryExemption { law } => {
                if law.trim().is_empty() {
                    return Err(Issue::new(IssueKind::MissingFacts, rule, "exemption_law", "Укажите норму, исключающую давность."));
                }
                format!("Указано самостоятельное исключение по закону «{law}».")
            }
            Self::AntiCorruptionRecovery {} => {
                trace.interpret(rule, "Применена позиция КС РФ № 49-П от 31.10.2024 по иску прокурора об обращении коррупционного имущества в доход РФ.");
                "Для этой категории требований прокурора срок не исчисляется.".to_owned()
            }
            Self::LifeOrHealth { right_arose, filed_on, terrorism_exception } => {
                if *right_arose > answer.as_of || filed_on.is_some_and(|d| d < *right_arose || d > answer.as_of) {
                    return Err(invalid(rule, "injury_dates", "Проверьте даты возникновения права на возмещение, подачи иска и оценки."));
                }
                if let Some(filed) = filed_on {
                    let earliest = if *terrorism_exception {
                        trace.apply(rule, "По заданному исключению закона № 35-ФЗ трёхлетнее ограничение за прошлое время не применяется.");
                        *right_arose
                    } else {
                        let boundary = filed.checked_sub_months(Months::new(36)).ok_or_else(|| range(rule))?;
                        trace.apply(rule, format!("Дата иска {filed} минус три года — {boundary}. Право на возмещение возникло {right_arose}. Берём более позднюю дату."));
                        boundary.max(*right_arose)
                    };
                    answer.compensation_from = Some(earliest);
                    trace.apply(rule, format!("По этому ограничению взыскание за прошлое время возможно с {earliest}."));
                } else {
                    trace.apply(rule, "Без даты предъявления иска предел взыскания за прошлое время не рассчитываем.");
                }
                "Заявлено возмещение вреда жизни или здоровью гражданина.".to_owned()
            }
        };
        trace.apply(
            rule,
            format!("{reason} Исковая давность не распространяется на требование."),
        );
        answer.status = Status::Exempt;
        Ok(true)
    }
}

impl Request {
    pub(super) fn consequences(
        &self,
        answer: &mut Assessment,
        objective_expired: bool,
        trace: &mut Trace,
    ) -> Result<(), Issue> {
        let rule = art(199);
        trace.apply(
            rule.point(1),
            "Само истечение давности не препятствует принятию иска.",
        );
        if answer.status != Status::Expired {
            trace.apply(
                rule.point(2),
                "На дату оценки пропуск срока не установлен. Основания отказать по давности нет.",
            );
            return Ok(());
        }
        trace.apply(rule.point(3), "После истечения срока одностороннее осуществление этого права, включая зачёт, не допускается.");
        answer.unilateral_actions_barred = true;
        answer.court_effect = match self.motion {
            Motion::Unknown => {
                trace.apply(rule.point(2), "Нет сведений о заявлении надлежащего лица до вынесения решения. Судебный вывод зависит от этого факта.");
                CourtEffect::MotionUnknown
            }
            Motion::Absent | Motion::Late => {
                let why = if self.motion == Motion::Absent {
                    "Заявления не было"
                } else {
                    "Заявление подано после вынесения решения"
                };
                trace.apply(
                    rule.point(2),
                    format!("{why}. Суд не применяет давность по собственной инициативе."),
                );
                CourtEffect::CannotApplyExOfficio
            }
            Motion::Timely => {
                trace.apply(rule.point(2), "Надлежащее лицо заявило о давности до вынесения решения. Проверяем, есть ли основания восстановить срок.");
                match &self.restoration {
                    Some(r) => {
                        let short = match (&self.special, answer.starts_on) {
                            (Some(s), Some(first)) => super::is_short(s.period, first)?,
                            _ => false,
                        };
                        r.evaluate(answer, objective_expired, short, trace)?
                    }
                    None => CourtEffect::GroundForDenial,
                }
            }
        };
        Ok(())
    }
}

impl Restoration {
    fn evaluate(
        &self,
        answer: &Assessment,
        objective_expired: bool,
        short: bool,
        trace: &mut Trace,
    ) -> Result<CourtEffect, Issue> {
        let rule = art(205);
        if self.through < self.from || self.through > answer.as_of || self.reason.trim().is_empty()
        {
            return Err(invalid(
                rule,
                "restoration_details",
                "Укажите личное обстоятельство и действительный интервал до даты оценки включительно.",
            ));
        }
        let excluded = if objective_expired {
            trace.interpret(rule, "Десятилетний предельный срок не восстанавливается (п. 8 постановления Пленума ВС РФ № 43).");
            true
        } else if self.claimant != Claimant::Citizen {
            trace.interpret(rule, "Статья 205 не применяется к организации и к требованиям ИП, связанным с предпринимательской деятельностью (п. 12 постановления Пленума ВС РФ № 43).");
            true
        } else if let (Some(first), Some(last)) = (answer.starts_on, answer.last_day) {
            let window = if short {
                first
            } else {
                final_window(first, last)?
            };
            trace.apply(
                rule,
                format!(
                    "Проверяем период с {window} по {last} включительно. Указано «{}» с {} по {}.",
                    self.reason, self.from, self.through
                ),
            );
            self.through < window || self.from > last
        } else {
            return Err(assess(
                rule,
                "restoration_window",
                "Для проверки восстановления нужны даты течения пропущенного срока.",
            ));
        };
        if excluded {
            if self.decision == Decision::Granted {
                return Err(assess(
                    rule,
                    "restoration_conflict",
                    "Введённое восстановление противоречит условиям применимости ст. 205. Проверьте квалификацию и судебный акт.",
                ));
            }
            trace.apply(
                rule,
                "По установленным обстоятельствам условия восстановления не выполнены.",
            );
            return Ok(CourtEffect::GroundForDenial);
        }
        Ok(match self.decision {
            Decision::Pending => {
                trace.apply(rule, "Условие о времени выполнено. Исключительность и уважительность личной причины оценивает суд.");
                CourtEffect::NeedsJudicialAssessment
            }
            Decision::Granted => {
                trace.apply(rule, "По представленным данным суд признал причину уважительной и восстановил срок. Новый период не начисляется.");
                CourtEffect::Restored
            }
            Decision::Denied => {
                trace.apply(
                    rule,
                    "По представленным данным суд отказал в восстановлении.",
                );
                CourtEffect::GroundForDenial
            }
        })
    }
}
