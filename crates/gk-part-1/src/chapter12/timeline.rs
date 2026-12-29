use super::{
    Assessment, CourtOutcome, Date, Event, Ground, Issue, Origin, Period, Provision, Request,
    Status, Trace, WorkCalendar, art, assess, check_period, final_window, invalid, known, last_day,
    range,
};

/// Дата обычного окончания и объективный предел хранятся раздельно.
/// Округление до рабочего дня не накапливается после каждой паузы.
struct Clock<'a> {
    period: Period,
    first: Date,
    end: Date,
    ceiling: Option<Date>,
    demand: bool,
    paused_until: Option<Date>,
    ongoing: Option<Status>,
    calendar: &'a dyn WorkCalendar,
    as_of: Date,
}

impl Request {
    pub(super) fn timeline(
        &self,
        origin: Origin,
        period: Period,
        calendar: &dyn WorkCalendar,
        answer: &mut Assessment,
        trace: &mut Trace,
    ) -> Result<bool, Issue> {
        let mut events: Vec<_> = self.events.iter().collect();
        events.sort_by_key(|event| event.date());
        if events.iter().any(|e| e.date() > self.as_of) {
            return Err(invalid(
                art(195),
                "future_event",
                "В хронологии есть событие после даты оценки.",
            ));
        }
        let mut last_change = None;
        for event in &events {
            if !matches!(event, Event::PartyChange { .. }) {
                let date = event.date();
                if last_change.replace(date) == Some(date) {
                    return Err(assess(
                        art(195),
                        "same_day_events",
                        format!(
                            "На {date} указано несколько юридически значимых событий. Для расчёта нужно установить их порядок и самостоятельное значение."
                        ),
                    ));
                }
            }
        }

        let Some(anchor) = origin.anchor.filter(|d| *d < self.as_of) else {
            trace.apply(art(200), "На дату проверки обычный срок ещё не начался.");
            for e in events {
                if let Event::PartyChange { on } = e {
                    party_change(*on, trace);
                } else {
                    return Err(assess(
                        art(200),
                        "before_start",
                        "Событие до начала срока требует отдельной квалификации.",
                    ));
                }
            }
            if let Some(limit) = origin.ceiling.filter(|d| *d <= self.as_of) {
                let last = last_day(limit, calendar, trace)?;
                if self.as_of > last {
                    answer.status = Status::Expired;
                    answer.nominal_last_day = Some(limit);
                    answer.last_day = Some(last);
                    trace.apply(
                        art(200).point(2),
                        format!("Предельный срок истёк {last} независимо от даты востребования."),
                    );
                    return Ok(true);
                }
            }
            return Ok(false);
        };
        let mut clock = Clock {
            period,
            first: next(anchor)?,
            end: period.nominal_day(anchor, trace)?,
            ceiling: origin.ceiling,
            demand: origin.demand,
            paused_until: None,
            ongoing: None,
            calendar,
            as_of: self.as_of,
        };
        for event in events {
            clock.process(event, answer, trace)?;
        }
        clock.finish(answer, self.restoration.is_some(), trace)
    }
}

fn next(day: Date) -> Result<Date, Issue> {
    day.succ_opt().ok_or_else(|| range(art(191)))
}

fn party_change(on: Date, trace: &mut Trace) {
    trace.apply(
        art(201),
        format!("{on} в обязательстве сменилось лицо. Даты и порядок исчисления сохраняются."),
    );
}

impl Clock<'_> {
    fn nominal(&self) -> Date {
        self.ceiling.map_or(self.end, |c| c.min(self.end))
    }

    fn expired_at(&self, on: Date, trace: &mut Trace) -> Result<bool, Issue> {
        let end = self.nominal();
        Ok(on > end && on > last_day(end, self.calendar, trace)?)
    }

    fn process(
        &mut self,
        event: &Event,
        answer: &mut Assessment,
        trace: &mut Trace,
    ) -> Result<(), Issue> {
        let on = event.date();
        if let Event::PartyChange { .. } = event {
            party_change(on, trace);
            return Ok(());
        }
        if self.ongoing.is_some() || self.paused_until.is_some_and(|resume| on < resume) {
            return Err(assess(
                art(195),
                "overlap",
                format!(
                    "Событие {on} попало в ранее установленный период, когда срок не течёт. Для исключения двойного зачёта нужна отдельная оценка."
                ),
            ));
        }
        if on < self.first && !matches!(event, Event::Suspension { .. }) {
            return Err(assess(
                art(200),
                "before_start",
                format!(
                    "Событие {on} предшествует первому дню срока {}. Уточните хронологию.",
                    self.first
                ),
            ));
        }
        let expired = self.expired_at(on, trace)?;
        match *event {
            Event::PartyChange { .. } => unreachable!(),
            Event::Performance { .. } => {
                if expired {
                    trace.apply(art(206).point(1), format!("Исполнение {on} последовало после истечения давности. Требовать исполненное обратно из-за пропуска срока нельзя."));
                    answer.non_returnable.push(on);
                } else {
                    trace.apply(art(206).point(1), format!("На день исполнения {on} срок не истёк. Запрет возврата по этому основанию не применяется."));
                }
            }
            Event::Recognition {
                ref established,
                ref written,
                ..
            } => {
                let rule = if expired { art(206).point(2) } else { art(203) };
                let confirmed = known(
                    established,
                    rule,
                    "recognition",
                    "Установите, признало ли обязанное лицо именно рассматриваемый долг.",
                )?;
                if !confirmed {
                    trace.apply(rule, format!("По установленным фактам действие {on} не признаёт рассматриваемый долг. Даты сохраняются."));
                    return Ok(());
                }
                if expired
                    && !known(
                        written,
                        rule,
                        "written",
                        "Для признания после истечения срока нужно установить письменную форму.",
                    )?
                {
                    trace.apply(rule, format!("Признание {on} последовало после истечения срока без письменной формы. Новый срок не начался."));
                    return Ok(());
                }
                if expired && on < Date::from_ymd_opt(2015, 6, 1).unwrap() {
                    return Err(assess(
                        rule,
                        "historical_recognition",
                        "Письменное признание до 01.06.2015 требует проверки прежней редакции.",
                    ));
                }
                if expired {
                    trace.apply(rule, format!("{on} должник письменно признал долг после истечения давности. Начинается новый срок."));
                } else {
                    trace.apply(rule, format!("{on} должник признал долг в пределах срока. Ранее прошедшее время не засчитываем."));
                }
                self.protect(on, trace)?;
                self.first = next(on)?;
                self.end = self.period.nominal_day(on, trace)?;
            }
            Event::Court { outcome, .. } => {
                self.check_resume(on, outcome.resumption(), art(204).point(2))?;
                if matches!(outcome, CourtOutcome::Returned {}) {
                    trace.interpret(art(204).point(1), format!("Заявление от {on} возвращено. При отсутствии отмены возврата срок течёт далее (п. 17 Пленума ВС РФ № 43)."));
                } else if expired {
                    trace.apply(art(204).point(1), format!("На дату обращения {on} давность уже истекла. Обращение не запускает её заново."));
                    if let Some(cap) = self.ceiling
                        && (on <= cap || on <= last_day(cap, self.calendar, trace)?)
                    {
                        self.protect(on, trace)?;
                    }
                } else {
                    self.court(on, outcome, trace)?;
                }
            }
            Event::Suspension {
                ground, resumed_on, ..
            } => {
                self.check_resume(on, resumed_on, art(202).point(1))?;
                if expired {
                    trace.apply(
                        art(202).point(2),
                        format!("Обстоятельство возникло {on}, когда срок уже истёк."),
                    );
                } else {
                    self.suspension(on, resumed_on, ground, trace)?;
                }
            }
            Event::Pretrial {
                limit, ended_on, ..
            } => {
                let rule = art(202).point(3);
                self.check_resume(on, ended_on, rule)?;
                if expired {
                    trace.apply(
                        rule,
                        format!(
                            "Процедура {on} начата после истечения срока. Приостановления нет."
                        ),
                    );
                    return Ok(());
                }
                let duration = limit.unwrap_or(Period::HalfYear {});
                check_period(duration, rule)?;
                let basis = if limit.is_some() {
                    "установленный срок"
                } else {
                    "шесть месяцев при отсутствии установленного срока"
                };
                trace.apply(
                    rule,
                    format!("Внесудебная процедура начата {on}. Проверяем {basis}."),
                );
                let until = duration.nominal_day(on, trace)?;
                let resume = ended_on.map_or(until, |d| d.min(until));
                trace.interpret(rule, format!("Учитываем фактическое время процедуры в пределах срока до {until}, без доведения остатка до полугода (п. 16 Пленума ВС РФ № 43)."));
                if resume > self.as_of {
                    self.stop(Status::Suspended, rule, on, trace);
                } else {
                    self.pause(on, resume, None, rule, trace)?;
                }
            }
        }
        Ok(())
    }

    /// П. 8 постановления Пленума ВС РФ № 43 относится к пределу по ст. 196.
    fn protect(&mut self, on: Date, trace: &mut Trace) -> Result<(), Issue> {
        if let Some(ceiling) = self.ceiling {
            if on > ceiling && on > last_day(ceiling, self.calendar, trace)? {
                return Err(assess(
                    art(206).point(2),
                    "recognition_after_cap",
                    "Признание сделано за пределами десяти лет. Необходимо оценить соотношение объективного предела и нового письменного признания.",
                ));
            }
            if !self.demand {
                trace.interpret(art(196).point(2), format!("Событие {on} произошло в пределах десяти лет. Прежний предел сам по себе не препятствует защите права (п. 8 Пленума ВС РФ № 43)."));
                self.ceiling = None;
            }
        }
        Ok(())
    }

    fn check_resume(&self, from: Date, resume: Option<Date>, rule: Provision) -> Result<(), Issue> {
        if resume.is_some_and(|d| d < from || d > self.as_of) {
            return Err(invalid(
                rule,
                "interval",
                format!(
                    "Окончание интервала должно быть между {from} и датой оценки {}. Незавершённый интервал оставьте открытым.",
                    self.as_of
                ),
            ));
        }
        Ok(())
    }

    fn stop(&mut self, status: Status, rule: Provision, on: Date, trace: &mut Trace) {
        self.ongoing = Some(status);
        trace.apply(
            rule,
            format!(
                "С {on} срок не течёт. На {} дата возобновления ещё не установлена.",
                self.as_of
            ),
        );
    }

    fn court(
        &mut self,
        filed: Date,
        outcome: CourtOutcome,
        trace: &mut Trace,
    ) -> Result<(), Issue> {
        let rule = art(204);
        trace.apply(rule.point(1), format!("Обращение {filed} в установленном порядке состоялось в срок. Время судебной защиты исключаем."));
        let (extend, why) = match outcome {
            CourtOutcome::Pending {} => (false, "Судебная защита продолжается"),
            CourtOutcome::LeftWithoutReview { claimant_fault, .. } => (
                !claimant_fault,
                if claimant_fault {
                    "Иск оставлен без рассмотрения из-за действий или бездействия истца"
                } else {
                    "Иск оставлен без рассмотрения по иной причине"
                },
            ),
            CourtOutcome::CriminalClaim { .. } => (
                true,
                "Иск в уголовном деле оставлен без рассмотрения. Учитываем вступление приговора в силу",
            ),
            CourtOutcome::OrderCancelled { .. } => (true, "Судебный приказ отменён"),
            CourtOutcome::Terminated { .. } => (
                true,
                "Производство прекращено по основанию из п. 18 Пленума ВС РФ № 43",
            ),
            CourtOutcome::Returned {} => unreachable!(),
        };
        self.protect(filed, trace)?;
        if matches!(
            outcome,
            CourtOutcome::OrderCancelled { .. } | CourtOutcome::Terminated { .. }
        ) {
            trace.interpret(
                rule.point(2),
                format!("{why}. Применяем п. 18 Пленума ВС РФ № 43."),
            );
        } else if !matches!(outcome, CourtOutcome::Pending {}) {
            trace.apply(rule.point(2), format!("{why}."));
        }
        if let Some(day) = outcome.resumption() {
            if !extend {
                trace.apply(
                    rule.point(3),
                    "Из-за поведения истца остаток до полугода не увеличиваем.",
                );
            }
            self.pause(
                filed,
                day,
                extend.then_some(Period::HalfYear {}),
                rule.point(3),
                trace,
            )?;
        } else {
            self.stop(Status::InCourt, rule.point(1), filed, trace);
        }
        Ok(())
    }

    fn suspension(
        &mut self,
        on: Date,
        resumed: Option<Date>,
        ground: Ground,
        trace: &mut Trace,
    ) -> Result<(), Issue> {
        let rule = art(202);
        let label = match ground {
            Ground::ForceMajeure => "Непреодолимая сила препятствовала предъявлению иска",
            Ground::ArmedForcesUnderMartialLaw => {
                "Сторона в составе ВС РФ, переведённых на военное положение"
            }
            Ground::Moratorium => "Правительство РФ на основании закона ввело мораторий",
            Ground::LegalActSuspended => "Приостановлено действие регулирующего акта",
        };
        trace.apply(rule.point(1), format!("{label} с {on}."));
        let short = super::is_short(self.period, self.first)?;
        let end = if short {
            self.end.max(on)
        } else {
            // Если крайний день перенесён, граница последних шести месяцев
            // должна считаться от фактического окончания срока.
            match last_day(self.end, self.calendar, trace) {
                Ok(day) => day,
                Err(issue) if issue.code == "calendar_day" && self.end > self.as_of => {
                    let earliest = final_window(self.first, self.end)?;
                    if self.as_of < earliest || resumed.is_some_and(|d| d <= earliest) {
                        trace.apply(rule.point(2), format!("Препятствие вне последних шести месяцев даже без переноса. Ранее {earliest} этот период не начинается."));
                        return Ok(());
                    }
                    return Err(issue);
                }
                Err(issue) => return Err(issue),
            }
        };
        let window = if short {
            self.first
        } else {
            final_window(self.first, end)?
        };
        trace.apply(
            rule.point(2),
            format!("Проверяем, действовало ли препятствие в период с {window} по {end}."),
        );
        if resumed.is_some_and(|d| d <= window || d == on) || self.as_of < window {
            trace.apply(
                rule.point(2),
                "На дату оценки нет пересечения с последними шестью месяцами. Срок сохраняется.",
            );
            return Ok(());
        }
        let from = on.max(self.first);
        if let Some(day) = resumed {
            let floor = if short {
                self.period
            } else {
                Period::HalfYear {}
            };
            self.pause(from, day, Some(floor), rule.point(4), trace)?;
        } else {
            self.stop(Status::Suspended, rule.point(1), from, trace);
        }
        Ok(())
    }

    /// Закрытый слева интервал. День возобновления уже не относится к паузе.
    fn pause(
        &mut self,
        from: Date,
        resume: Date,
        minimum: Option<Period>,
        rule: Provision,
        trace: &mut Trace,
    ) -> Result<(), Issue> {
        let elapsed = resume - from;
        let before = self.end.max(from);
        let shifted = before
            .checked_add_signed(elapsed)
            .ok_or_else(|| range(rule))?;
        trace.interpret(rule, format!("Пауза с {from} до {resume} без дня возобновления. К дате {before} добавляем {} дн. Получаем {shifted}.", elapsed.num_days()));
        self.end = shifted;
        self.paused_until = Some(resume);
        if let Some(period) = minimum {
            trace.apply(
                rule,
                "Проверяем минимальную продолжительность оставшейся части срока.",
            );
            let floor = period.nominal_day(resume, trace)?;
            self.end = shifted.max(floor);
            trace.apply(
                rule,
                format!(
                    "Из дат {shifted} и {floor} выбираем более позднюю — {}.",
                    self.end
                ),
            );
        }
        Ok(())
    }

    fn finish(
        self,
        answer: &mut Assessment,
        check_restoration: bool,
        trace: &mut Trace,
    ) -> Result<bool, Issue> {
        answer.starts_on = Some(self.first);
        let cap_binds = self.ceiling.is_some_and(|d| d <= self.end);
        if let Some(status) = self.ongoing {
            if let Some(cap) = self.ceiling.filter(|d| *d < self.as_of)
                && self.as_of > last_day(cap, self.calendar, trace)?
            {
                return Err(assess(
                    art(196).point(2),
                    "pause_across_cap",
                    "Десятилетний предел пройден во время незавершённой процедуры. Проверьте специальное правило.",
                ));
            }
            answer.status = status;
            return Ok(false);
        }
        let end = self.nominal();
        if cap_binds {
            let rule = if self.demand {
                art(200).point(2)
            } else {
                art(196).point(2)
            };
            trace.apply(rule, format!("Из относительного срока до {} и объективного предела до {end} применяем предел {end}.", self.end));
        }
        answer.nominal_last_day = Some(end);
        let last = match last_day(end, self.calendar, trace) {
            Ok(day) => day,
            Err(issue) if issue.code == "calendar_day" && end > self.as_of => {
                trace.apply(art(193), format!("{} На {} срок ещё не истёк даже без переноса. Окончательная дата пока неизвестна.", issue.message, self.as_of));
                if self.first <= self.as_of {
                    answer.status = Status::Running;
                }
                return Ok(false);
            }
            Err(issue) => return Err(issue),
        };
        answer.last_day = Some(last);
        if last < self.first {
            answer.starts_on = None;
            trace.apply(art(200), format!("Десятилетний предел истёк {last} до начала обычного срока. Позднейшее основание отсчёта не даёт нового периода."));
        }
        let expired = self.as_of > last;
        answer.status = if expired {
            Status::Expired
        } else if self.first > self.as_of {
            Status::NotStarted
        } else {
            Status::Running
        };
        trace.apply(
            art(195),
            format!(
                "Последний день {last} входит в срок. На {} срок {}.",
                self.as_of,
                if expired {
                    "истёк"
                } else {
                    "не истёк"
                }
            ),
        );
        if expired
            && !cap_binds
            && check_restoration
            && let Some(cap) = self.ceiling.filter(|date| *date < self.as_of)
        {
            trace.apply(if self.demand {art(200).point(2)} else {art(196).point(2)},
                format!("Для восстановления проверяем отдельно, истёк ли к {} десятилетний предел {cap}.", self.as_of));
            return Ok(self.as_of > last_day(cap, self.calendar, trace)?);
        }
        Ok(expired && cap_binds)
    }
}

impl CourtOutcome {
    fn resumption(self) -> Option<Date> {
        match self {
            Self::Pending {} | Self::Returned {} => None,
            Self::CriminalClaim {
                verdict_effective_on,
            } => verdict_effective_on,
            Self::LeftWithoutReview { effective_on, .. } | Self::Terminated { effective_on } => {
                Some(effective_on)
            }
            Self::OrderCancelled { on } => Some(on),
        }
    }
}
