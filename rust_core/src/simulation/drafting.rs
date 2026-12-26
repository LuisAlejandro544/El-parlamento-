//! Redacción progresiva de leyes reales, comisiones/puestos y debate parlamentario el mismo día.
//!
//! Propósito y lógica:
//! - Ninguna ley real se crea al instante: el jugador asigna una entrada de `law_catalog`
//!   a un miembro de su partido, quien la redacta durante días o meses según complejidad,
//!   tipo (`normal` / `constitutional`) y perfil del redactor.
//! - Al terminar, queda en la biblioteca (`Ready`) para usarse en cualquier momento y
//!   agendarse en el calendario designando al diputado ponente (con bono si ocupa el puesto
//!   de la comisión competente: Finanzas, Seguridad, Interior, Economía, Justicia o Constitucional).
//! - El día agendado se abre una discusión en vivo con diálogos desde archivos `.txt`
//!   (`dialogues.rs`), posturas realistas (`approve`, `reject`, `abstain`, `free_vote`) basadas
//!   en amistad, beneficio nacional e ideología partidista, y opción de prórroga al día siguiente
//!   únicamente cuando el resultado es muy cerrado o indeciso.

use super::{alloc_id, dialogues, law_catalog, PoliticalSimulation};
use crate::models::{
    law_category_catalog, CommitteeRoleSeat, DebateLine, LawDiscussionSession, LawDraftStatus,
    LawDraftTask, LawImpacts, LawType, PartyDebateStance, VotingThreshold,
};

const COMMITTEE_DEFS: &[(&str, &str)] = &[
    ("finanzas", "Comisión de Finanzas y Presupuesto"),
    ("economia", "Comisión de Economía y PIB"),
    ("seguridad", "Comisión de Seguridad Pública"),
    ("justicia", "Comisión de Justicia y Penal"),
    ("interior", "Comisión de Interior y Migración"),
    ("asuntos_constitucionales", "Comisión de Asuntos Constitucionales"),
];

fn category_label(cat: &str) -> String {
    law_category_catalog()
        .into_iter()
        .find(|c| c.id == cat)
        .map(|c| c.label)
        .unwrap_or_else(|| cat.to_string())
}

fn fmt_signed_pct(v: f32) -> String {
    if v >= 0.0 {
        format!("+{v:.2}%")
    } else {
        format!("{v:.2}%")
    }
}

fn evaluate_nation_benefit(imp: &LawImpacts) -> f32 {
    let score = imp.gdp_pct_delta * 0.22
        + imp.revenue_pct_delta * 0.06
        - imp.expense_pct_delta * 0.05
        - imp.inflation_delta * 0.14
        - imp.unemployment_delta * 0.25
        - imp.theft_delta * 0.004
        - imp.murder_delta * 0.07
        + imp.democracy_delta * 0.04
        + imp.approval_delta * 0.03;
    score.clamp(-1.0, 1.0)
}

impl PoliticalSimulation {
    /// Asegura que existan los 6 puestos de comisión parlamentaria y los actualiza según bancadas.
    pub(super) fn ensure_committees(&mut self) {
        let mut ranked_parties: Vec<(String, u32)> = self
            .state
            .parties
            .iter()
            .map(|p| (p.id.clone(), p.lower_seats + p.upper_seats))
            .collect();
        ranked_parties.sort_by(|a, b| b.1.cmp(&a.1));

        let fallback_party = self.state.player_party_id.clone();
        if self.state.committees.len() != COMMITTEE_DEFS.len() {
            self.state.committees.clear();
            for (idx, (role_id, title)) in COMMITTEE_DEFS.iter().enumerate() {
                let party_id = if ranked_parties.iter().any(|(_, s)| *s > 0) {
                    ranked_parties
                        .get(idx % ranked_parties.len().max(1))
                        .map(|(id, _)| id.clone())
                        .unwrap_or_else(|| fallback_party.clone())
                } else {
                    // Con parlamento disuelto, mantenemos puestos nominales para poder planificar.
                    if idx < 2 {
                        fallback_party.clone()
                    } else {
                        ranked_parties
                            .get(idx % ranked_parties.len().max(1))
                            .map(|(id, _)| id.clone())
                            .unwrap_or_else(|| fallback_party.clone())
                    }
                };
                let (pol_id, pol_name) = self.default_holder_for_party(&party_id);
                self.state.committees.push(CommitteeRoleSeat {
                    role_id: (*role_id).to_string(),
                    title: (*title).to_string(),
                    holder_party_id: party_id,
                    holder_politician_id: pol_id,
                    holder_name: pol_name,
                });
            }
            return;
        }

        // Si ya hay comisiones pero recién se constituyó el Parlamento, actualiza dueños vacíos.
        for (idx, seat) in self.state.committees.iter_mut().enumerate() {
            if seat.holder_party_id.is_empty()
                || !self.state.parties.iter().any(|p| p.id == seat.holder_party_id)
            {
                seat.holder_party_id = ranked_parties
                    .get(idx % ranked_parties.len().max(1))
                    .map(|(id, _)| id.clone())
                    .unwrap_or_else(|| fallback_party.clone());
            }
        }
    }

    fn default_holder_for_party(&self, party_id: &str) -> (Option<u64>, String) {
        if let Some(leg) = self.state.legislators.iter().find(|l| l.party_id == party_id) {
            return (Some(leg.id), leg.full_name.clone());
        }
        if let Some(p) = self.state.parties.iter().find(|p| p.id == party_id) {
            if let Some(sec) = &p.secretary {
                return (Some(sec.id), sec.full_name.clone());
            }
            return (Some(p.leader.id), p.leader.full_name.clone());
        }
        (None, "Sin titular".to_string())
    }

    /// Permite al jugador asignar a un diputado/miembro propio al puesto de una comisión controlada por su partido.
    pub fn assign_committee_holder(
        &mut self,
        role_id: &str,
        politician_id: u64,
    ) -> Result<Vec<CommitteeRoleSeat>, String> {
        self.ensure_committees();
        let player_id = self.state.player_party_id.clone();
        let member_name = self
            .party_members(&player_id)
            .into_iter()
            .find(|m| m.id == politician_id)
            .map(|m| m.full_name)
            .ok_or_else(|| "El miembro seleccionado no pertenece a tu partido.".to_string())?;

        let seat = self
            .state
            .committees
            .iter_mut()
            .find(|c| c.role_id == role_id)
            .ok_or_else(|| "Puesto de comisión no encontrado.".to_string())?;

        if seat.holder_party_id != player_id {
            return Err("Tu partido no controla actualmente ese puesto de comisión.".to_string());
        }
        seat.holder_politician_id = Some(politician_id);
        seat.holder_name = member_name;
        Ok(self.state.committees.clone())
    }

    /// Asigna la redacción de una de las 21 leyes reales a un miembro del partido jugador (no es instantánea).
    pub fn assign_law_draft(
        &mut self,
        catalog_id: &str,
        drafter_id: u64,
    ) -> Result<LawDraftTask, String> {
        let entry = law_catalog::find_catalog_law(catalog_id)
            .ok_or_else(|| "Ley no encontrada en el catálogo.".to_string())?;
        let player_id = self.state.player_party_id.clone();
        let drafter = self
            .party_members(&player_id)
            .into_iter()
            .find(|m| m.id == drafter_id)
            .ok_or_else(|| "Debes elegir a un miembro o diputado de tu partido.".to_string())?;

        // Evita duplicar la misma ley mientras ya se redacta o espera discusión.
        if self.state.law_drafts.iter().any(|d| {
            d.catalog_id == entry.id
                && matches!(
                    d.status,
                    LawDraftStatus::Drafting
                        | LawDraftStatus::Scheduled
                        | LawDraftStatus::InDiscussion
                        | LawDraftStatus::Postponed
                )
        }) {
            return Err("Esa ley ya se encuentra en redacción o en agenda parlamentaria.".to_string());
        }

        // Complejidad y tipo constitucional definen duración (semanas o meses).
        let const_mult = if entry.law_type == LawType::Constitutional {
            1.35_f32
        } else {
            1.0_f32
        };
        let skill = (drafter.charisma * 0.45 + drafter.loyalty * 0.35 + 0.20).clamp(0.45, 1.0);
        let total_days = ((entry.base_draft_days as f32 * const_mult) / (0.75 + skill * 0.45))
            .round()
            .clamp(7.0, 180.0) as u32;

        let task = LawDraftTask {
            id: alloc_id(&mut self.state.next_id),
            catalog_id: entry.id,
            title: entry.title,
            category: entry.category,
            law_type: entry.law_type,
            voting_threshold: entry.voting_threshold,
            summary: entry.summary,
            committee_role: entry.committee_role,
            complexity: entry.complexity,
            drafter_id: drafter.id,
            drafter_name: drafter.full_name,
            progress_days: 0,
            total_days,
            status: LawDraftStatus::Drafting,
            scheduled_day: None,
            presenter_id: None,
            presenter_name: String::new(),
            presenter_has_committee_post: false,
            ideology: entry.ideology,
            impacts: entry.impacts,
            chamber_target: self.state.country.lower_house_name.clone(),
        };
        self.state.law_drafts.insert(0, task.clone());
        self.push_news(
            "Redacción",
            format!("{} inicia redacción: {}", task.drafter_name, task.title),
            format!(
                "Duración estimada: {total_days} días ({}).",
                task.law_type.label()
            ),
        );
        Ok(task)
    }

    /// Avanza +1 día todas las redacciones en curso y dispara discusiones agendadas para hoy.
    pub(crate) fn advance_drafts_one_day(&mut self, day: u64) {
        let mut finished: Vec<String> = Vec::new();
        for d in &mut self.state.law_drafts {
            if d.status == LawDraftStatus::Drafting {
                d.progress_days = (d.progress_days + 1).min(d.total_days);
                if d.progress_days >= d.total_days {
                    d.status = LawDraftStatus::Ready;
                    finished.push(d.title.clone());
                }
            }
        }
        for title in finished {
            self.push_news(
                "Leyes",
                format!("Redacción completada: {title}"),
                "La ley ya está en tu biblioteca. Puedes agendar su discusión cuando prefieras.".to_string(),
            );
        }

        // Si el Parlamento no está disuelto y no hay discusión activa, abre la que toca hoy.
        if !self.state.parliament_dissolved && self.state.active_discussion.is_none() {
            let due_id = self
                .state
                .law_drafts
                .iter()
                .find(|d| {
                    matches!(d.status, LawDraftStatus::Scheduled | LawDraftStatus::Postponed)
                        && d.scheduled_day.is_some_and(|sd| sd <= day)
                })
                .map(|d| d.id);
            if let Some(draft_id) = due_id {
                let _ = self.start_law_discussion(draft_id);
            }
        }
    }

    /// Agenda una ley ya redactada (`Ready` / `Postponed` / `Scheduled`) para un día específico
    /// y designa qué diputado la presentará y defenderá ante la oposición.
    pub fn schedule_draft_presentation(
        &mut self,
        draft_id: u64,
        scheduled_day: u64,
        presenter_id: u64,
    ) -> Result<LawDraftTask, String> {
        self.ensure_committees();
        if scheduled_day < self.state.day {
            return Err("No puedes agendar una presentación en un día pasado.".to_string());
        }
        let player_id = self.state.player_party_id.clone();
        let presenter = self
            .party_members(&player_id)
            .into_iter()
            .find(|m| m.id == presenter_id)
            .ok_or_else(|| "Ponente inválido: elige un miembro o diputado de tu partido.".to_string())?;

        let draft_role = self
            .state
            .law_drafts
            .iter()
            .find(|d| d.id == draft_id)
            .map(|d| d.committee_role.clone())
            .ok_or_else(|| "Borrador de ley no encontrado.".to_string())?;

        let has_post = self.state.committees.iter().any(|c| {
            c.role_id == draft_role
                && c.holder_party_id == player_id
                && c.holder_politician_id == Some(presenter.id)
        });

        let d = self
            .state
            .law_drafts
            .iter_mut()
            .find(|d| d.id == draft_id)
            .ok_or_else(|| "Borrador no encontrado.".to_string())?;

        if !matches!(
            d.status,
            LawDraftStatus::Ready | LawDraftStatus::Scheduled | LawDraftStatus::Postponed
        ) {
            return Err("Esta ley aún no termina de redactarse o ya fue tramitada.".to_string());
        }
        d.status = LawDraftStatus::Scheduled;
        d.scheduled_day = Some(scheduled_day);
        d.presenter_id = Some(presenter.id);
        d.presenter_name = presenter.full_name.clone();
        d.presenter_has_committee_post = has_post;
        let out = d.clone();

        if scheduled_day == self.state.day && !self.state.parliament_dissolved {
            let _ = self.start_law_discussion(draft_id);
        }
        Ok(out)
    }

    /// Inicia la sesión de discusión en cámara (el mismo día, pausando el reloj).
    pub fn start_law_discussion(&mut self, draft_id: u64) -> Result<LawDiscussionSession, String> {
        if self.state.parliament_dissolved {
            return Err("El Parlamento está disuelto. Espera a las elecciones para discutir leyes.".to_string());
        }
        self.ensure_committees();

        let (
            title,
            category,
            law_type,
            voting_threshold,
            committee_role,
            presenter_name,
            presenter_has_post,
            ideology,
            impacts,
            chamber_name,
            postponed_once,
        ) = {
            let d = self
                .state
                .law_drafts
                .iter_mut()
                .find(|d| d.id == draft_id)
                .ok_or_else(|| "Borrador de ley no encontrado.".to_string())?;
            if !matches!(
                d.status,
                LawDraftStatus::Ready
                    | LawDraftStatus::Scheduled
                    | LawDraftStatus::Postponed
                    | LawDraftStatus::InDiscussion
            ) {
                return Err("La ley no está lista para entrar en discusión.".to_string());
            }
            let was_postponed = d.status == LawDraftStatus::Postponed;
            d.status = LawDraftStatus::InDiscussion;
            if d.presenter_name.is_empty() {
                if let Some(p) = self.state.parties.iter().find(|p| p.id == self.state.player_party_id) {
                    d.presenter_name = p.secretary.as_ref().unwrap_or(&p.leader).full_name.clone();
                }
            }
            (
                d.title.clone(),
                d.category.clone(),
                d.law_type,
                d.voting_threshold,
                d.committee_role.clone(),
                d.presenter_name.clone(),
                d.presenter_has_committee_post,
                d.ideology,
                d.impacts,
                d.chamber_target.clone(),
                was_postponed,
            )
        };

        // Pausa el reloj automáticamente para discutir en ese mismo día.
        self.state.paused = true;

        let post_bonus = if presenter_has_post { 0.14 } else { 0.0 }
            + if postponed_once { 0.08 } else { 0.0 };
        let (stances, yes, no, abs, req, total) =
            self.compute_party_stances(&ideology, &impacts, voting_threshold, post_bonus);

        let cat_lbl = category_label(&category);
        let gdp_str = fmt_signed_pct(impacts.gdp_pct_delta);
        let rev_str = fmt_signed_pct(impacts.revenue_pct_delta);
        let player_id = self.state.player_party_id.clone();
        let player_ac = self
            .state
            .parties
            .iter()
            .find(|p| p.id == player_id)
            .map(|p| p.acronym.clone())
            .unwrap_or_else(|| "GOV".to_string());
        let player_col = self
            .state
            .parties
            .iter()
            .find(|p| p.id == player_id)
            .map(|p| p.color_hex.clone())
            .unwrap_or_else(|| "#235382".to_string());

        let mut lines = Vec::new();
        let (_, open_txt) = dialogues::render_dialogue_line(
            &category,
            "PROPONENTE",
            &presenter_name,
            &player_ac,
            &title,
            &cat_lbl,
            &gdp_str,
            &rev_str,
            0,
        );
        lines.push(DebateLine {
            speaker_name: presenter_name.clone(),
            party_acronym: player_ac,
            color_hex: player_col,
            role: "proponente".into(),
            stance: "approve".into(),
            text: open_txt,
        });

        // Añade intervenciones de un aliado, una oposición y un indeciso desde los archivos .txt
        for (target_stance, role_key) in [
            ("approve", "ALIADO"),
            ("reject", "OPOSICION"),
            ("abstain", "INDECISO"),
        ] {
            if let Some(st) = stances.iter().find(|s| {
                s.party_id != player_id
                    && (s.stance == target_stance
                        || (target_stance == "abstain" && s.stance == "free_vote"))
            }) {
                let speaker = self
                    .state
                    .legislators
                    .iter()
                    .find(|l| l.party_id == st.party_id)
                    .map(|l| l.full_name.clone())
                    .unwrap_or_else(|| format!("Vocero {}", st.acronym));
                let (d_stance, d_txt) = dialogues::render_dialogue_line(
                    &category,
                    role_key,
                    &speaker,
                    &st.acronym,
                    &title,
                    &cat_lbl,
                    &gdp_str,
                    &rev_str,
                    lines.len(),
                );
                lines.push(DebateLine {
                    speaker_name: speaker,
                    party_acronym: st.acronym.clone(),
                    color_hex: st.color_hex.clone(),
                    role: role_key.to_lowercase(),
                    stance: if d_stance.is_empty() { st.stance.clone() } else { st.stance.clone() },
                    text: d_txt,
                });
            }
        }

        let can_postpone = !postponed_once
            && total > 0
            && (((yes as i32 - no as i32).abs() as f32 / total as f32) <= 0.14
                || (abs as f32 / total as f32) >= 0.10);

        let session = LawDiscussionSession {
            draft_id,
            title,
            category,
            law_type,
            voting_threshold,
            chamber_name,
            committee_role,
            presenter_name,
            presenter_has_committee_post: presenter_has_post,
            day: self.state.day,
            round: 1,
            postponed_once,
            resolved: false,
            approved: false,
            can_postpone,
            votes_yes: yes,
            votes_no: no,
            votes_abstain: abs,
            required_votes: req,
            total_seats: total,
            impacts,
            party_stances: stances,
            lines,
            last_note: if presenter_has_post {
                "Tu ponente preside la comisión correspondiente (+credibilidad en el debate).".into()
            } else {
                "Sesión abierta. El reloj está pausado mientras se discute la ley hoy.".into()
            },
        };
        self.state.active_discussion = Some(session.clone());
        Ok(session)
    }

    fn compute_party_stances(
        &self,
        law_ideo: &crate::models::IdeologyVector,
        impacts: &LawImpacts,
        threshold: VotingThreshold,
        persuasion_bonus: f32,
    ) -> (Vec<PartyDebateStance>, u32, u32, u32, u32, u32) {
        let player_id = self.state.player_party_id.clone();
        let nation_benefit = evaluate_nation_benefit(impacts);
        let mut stances = Vec::new();
        let mut yes = 0u32;
        let mut no = 0u32;
        let mut abs = 0u32;
        let mut total = 0u32;

        for p in &self.state.parties {
            let seats = p.lower_seats;
            total += seats;
            if p.id == player_id {
                yes += seats;
                stances.push(PartyDebateStance {
                    party_id: p.id.clone(),
                    party_name: p.name.clone(),
                    acronym: p.acronym.clone(),
                    color_hex: p.color_hex.clone(),
                    seats,
                    stance: "approve".into(),
                    friendliness: 1.0,
                    nation_benefit,
                    party_alignment: 1.0,
                    support_score: 1.0,
                    reason: "Autor/ponente de la iniciativa".into(),
                });
                continue;
            }

            let friendliness = if p.in_coalition {
                (self.relation_between(&player_id, &p.id) + 0.35).clamp(-1.0, 1.0)
            } else {
                self.relation_between(&player_id, &p.id)
            };
            let party_alignment = ((1.0 - p.ideology.distance(law_ideo)) * 2.0 - 1.0).clamp(-1.0, 1.0);
            let combined = (friendliness * 0.32
                + nation_benefit * 0.34
                + party_alignment * 0.34
                + persuasion_bonus)
                .clamp(-1.0, 1.0);

            let (stance, y_share, n_share, a_share, reason) = if combined >= 0.24 {
                ("approve", 0.90, 0.05, 0.05, "Ve beneficio nacional y sintonía política")
            } else if combined <= -0.24 {
                ("reject", 0.06, 0.88, 0.06, "Choque ideológico o reserva fiscal")
            } else if combined.abs() <= 0.11 {
                ("free_vote", 0.44, 0.38, 0.18, "Libertad de voto en su bancada")
            } else {
                ("abstain", 0.22, 0.22, 0.56, "Pide mayores concesiones o evidencia")
            };

            let py = ((seats as f32) * y_share).round() as u32;
            let pn = ((seats as f32) * n_share).round() as u32;
            let pa = seats.saturating_sub(py + pn);
            let _ = a_share;
            yes += py;
            no += pn;
            abs += pa;

            stances.push(PartyDebateStance {
                party_id: p.id.clone(),
                party_name: p.name.clone(),
                acronym: p.acronym.clone(),
                color_hex: p.color_hex.clone(),
                seats,
                stance: stance.into(),
                friendliness,
                nation_benefit,
                party_alignment,
                support_score: combined,
                reason: reason.into(),
            });
        }

        let valid = yes + no;
        let req = threshold.required_votes(total.max(1), valid.max(1), self.state.country.supermajority_ratio);
        (stances, yes, no, abs, req, total)
    }

    /// Ejecuta una acción en la discusión activa (`"data"`, `"concession"`, `"national_interest"`, `"postpone"`, `"vote"`).
    pub fn discussion_intervene(&mut self, action_key: &str) -> Result<LawDiscussionSession, String> {
        let Some(mut session) = self.state.active_discussion.take() else {
            return Err("No hay ninguna discusión legislativa activa.".to_string());
        };
        if session.resolved {
            self.state.active_discussion = Some(session.clone());
            return Ok(session);
        }

        let action = action_key.trim().to_lowercase();
        let cat_lbl = category_label(&session.category);
        let gdp_str = fmt_signed_pct(session.impacts.gdp_pct_delta);
        let rev_str = fmt_signed_pct(session.impacts.revenue_pct_delta);
        let player_id = self.state.player_party_id.clone();
        let (player_ac, player_col) = self
            .state
            .parties
            .iter()
            .find(|p| p.id == player_id)
            .map(|p| (p.acronym.clone(), p.color_hex.clone()))
            .unwrap_or_else(|| ("GOV".into(), "#235382".into()));

        if action == "postpone" {
            if !session.can_postpone {
                session.last_note = "Solo se puede aplazar una vez y cuando la votación está cerrada o indecisa.".into();
                self.state.active_discussion = Some(session.clone());
                return Ok(session);
            }
            let (_, txt) = dialogues::render_dialogue_line(
                &session.category,
                "POSTPONE",
                &session.presenter_name,
                &player_ac,
                &session.title,
                &cat_lbl,
                &gdp_str,
                &rev_str,
                session.lines.len(),
            );
            session.lines.push(DebateLine {
                speaker_name: "Mesa Directiva".into(),
                party_acronym: "CAM".into(),
                color_hex: "#46586B".into(),
                role: "moderador".into(),
                stance: "abstain".into(),
                text: txt,
            });
            session.postponed_once = true;
            session.can_postpone = false;
            session.last_note = "Cuarto intermedio aprobado: la discusión continuará mañana.".into();
            if let Some(d) = self.state.law_drafts.iter_mut().find(|d| d.id == session.draft_id) {
                d.status = LawDraftStatus::Postponed;
                d.scheduled_day = Some(self.state.day + 1);
            }
            // Cierra la sesión de hoy y reanuda automáticamente mañana.
            self.push_news(
                "Parlamento",
                format!("Discusión aplazada al día siguiente: {}", session.title),
                "La votación estaba muy cerrada y se pidió cuarto intermedio.".into(),
            );
            return Ok(session);
        }

        if action == "vote" {
            let (_, mod_txt) = dialogues::render_dialogue_line(
                &session.category,
                "MODERADOR",
                "Presidencia de Cámara",
                "CAM",
                &session.title,
                &cat_lbl,
                &gdp_str,
                &rev_str,
                session.lines.len(),
            );
            session.lines.push(DebateLine {
                speaker_name: "Mesa Directiva".into(),
                party_acronym: "CAM".into(),
                color_hex: "#46586B".into(),
                role: "moderador".into(),
                stance: "neutral".into(),
                text: mod_txt,
            });

            let approved = session.voting_threshold.is_approved(
                session.votes_yes,
                session.votes_no,
                session.total_seats,
                self.state.country.supermajority_ratio,
            );
            session.resolved = true;
            session.approved = approved;
            session.can_postpone = false;

            if approved {
                self.apply_real_law_impacts(&session.impacts);
                session.last_note = format!(
                    "APROBADA el mismo día ({} a favor / {} en contra / {} abst. · req. {}).",
                    session.votes_yes, session.votes_no, session.votes_abstain, session.required_votes
                );
                let enacted_year =
                    self.state.start_year + (self.state.day / 365) as u32;
                let author_party_id = self.state.player_party_id.clone();
                if let Some(d) = self.state.law_drafts.iter_mut().find(|d| d.id == session.draft_id) {
                    d.status = LawDraftStatus::Passed;
                    let enacted_id = format!("ENACTED_{}", d.id);
                    if !self.state.laws.iter().any(|l| l.id == enacted_id) {
                        self.state.laws.insert(
                            0,
                            crate::models::Law {
                                id: enacted_id,
                                title: d.title.clone(),
                                category: d.category.clone(),
                                law_type: d.law_type,
                                voting_threshold: d.voting_threshold,
                                summary: d.summary.clone(),
                                version: 1,
                                enacted_year,
                                author_party_id,
                                ideology: d.ideology,
                                fiscal_impact_gdp_pct: d.impacts.expense_pct_delta - d.impacts.revenue_pct_delta,
                                approval_impact: d.impacts.approval_delta,
                                growth_impact: d.impacts.gdp_pct_delta,
                                equality_impact: d.impacts.democracy_delta * 0.25,
                                env_impact: 0.0,
                                clauses: Vec::new(),
                            },
                        );
                    }
                }
                self.push_news(
                    "Ley Aprobada",
                    format!("Aprobada: {}", session.title),
                    format!(
                        "PIB {gdp_str} · Ingresos {rev_str} · Votos: {}/{} (req. {}).",
                        session.votes_yes, session.total_seats, session.required_votes
                    ),
                );
            } else {
                session.last_note = format!(
                    "RECHAZADA ({} a favor / {} en contra / {} abst. · req. {}).",
                    session.votes_yes, session.votes_no, session.votes_abstain, session.required_votes
                );
                if let Some(d) = self.state.law_drafts.iter_mut().find(|d| d.id == session.draft_id) {
                    d.status = LawDraftStatus::Rejected;
                }
                self.push_news(
                    "Ley Rechazada",
                    format!("Rechazada en cámara: {}", session.title),
                    format!(
                        "No alcanzó {} (obtuvo {} votos a favor).",
                        session.voting_threshold.label(),
                        session.votes_yes
                    ),
                );
            }

            self.state.active_discussion = Some(session.clone());
            return Ok(session);
        }

        // Ronda argumental en el mismo día (datos, concesión o bien nacional).
        let (role_key, bonus, note_label) = match action.as_str() {
            "concession" => ("PROPONENTE_CONCESSION", 0.14_f32, "Concesión incorporada"),
            "national_interest" => ("PROPONENTE_NATION", 0.09_f32, "Llamado al interés nacional"),
            _ => ("PROPONENTE_DATA", 0.11_f32, "Defensa con cifras económicas"),
        };

        let (_, prop_txt) = dialogues::render_dialogue_line(
            &session.category,
            role_key,
            &session.presenter_name,
            &player_ac,
            &session.title,
            &cat_lbl,
            &gdp_str,
            &rev_str,
            session.lines.len(),
        );
        session.lines.push(DebateLine {
            speaker_name: session.presenter_name.clone(),
            party_acronym: player_ac,
            color_hex: player_col,
            role: "proponente".into(),
            stance: "approve".into(),
            text: prop_txt,
        });

        let law_ideo = self
            .state
            .law_drafts
            .iter()
            .find(|d| d.id == session.draft_id)
            .map(|d| d.ideology)
            .unwrap_or_else(|| self.player_ideology());

        session.round += 1;
        let total_bonus = (if session.presenter_has_committee_post { 0.14 } else { 0.0 })
            + (if session.postponed_once { 0.08 } else { 0.0 })
            + (session.round.saturating_sub(1) as f32 * 0.02)
            + bonus;

        let (stances, yes, no, abs, req, total) = self.compute_party_stances(
            &law_ideo,
            &session.impacts,
            session.voting_threshold,
            total_bonus,
        );
        session.party_stances = stances;
        session.votes_yes = yes;
        session.votes_no = no;
        session.votes_abstain = abs;
        session.required_votes = req;
        session.total_seats = total;
        session.can_postpone = !session.postponed_once
            && total > 0
            && (((yes as i32 - no as i32).abs() as f32 / total as f32) <= 0.14
                || (abs as f32 / total as f32) >= 0.10);
        session.last_note = format!(
            "{note_label}: ahora proyecta {yes} a favor, {no} en contra y {abs} abstenciones."
        );

        // Respuesta breve de una bancada opositora o aliada.
        if let Some(op) = session
            .party_stances
            .iter()
            .find(|s| s.party_id != player_id && s.stance == "reject")
        {
            let (_, rtxt) = dialogues::render_dialogue_line(
                &session.category,
                "OPOSICION_REBUT",
                "Vocero",
                &op.acronym,
                &session.title,
                &cat_lbl,
                &gdp_str,
                &rev_str,
                session.lines.len(),
            );
            session.lines.push(DebateLine {
                speaker_name: format!("Vocero {}", op.acronym),
                party_acronym: op.acronym.clone(),
                color_hex: op.color_hex.clone(),
                role: "oposicion".into(),
                stance: op.stance.clone(),
                text: rtxt,
            });
        }

        self.state.active_discussion = Some(session.clone());
        Ok(session)
    }

    /// Aplica los impactos reales sobre PIB, PIB per cápita, presupuesto/ingresos, crimen, migración e inflación.
    pub(crate) fn apply_real_law_impacts(&mut self, imp: &LawImpacts) {
        let ind = &mut self.state.indicators;
        ind.gdp_billion_usd *= 1.0 + (imp.gdp_pct_delta as f64 / 100.0);
        ind.gdp_growth = (ind.gdp_growth + imp.gdp_pct_delta * 0.45).clamp(-10.0, 14.0);
        ind.annual_revenue_b *= 1.0 + (imp.revenue_pct_delta as f64 / 100.0);
        ind.annual_expense_b *= 1.0 + (imp.expense_pct_delta as f64 / 100.0);
        let annual_diff = ind.annual_revenue_b - ind.annual_expense_b;
        ind.national_budget_b += annual_diff * 0.12;
        ind.inflation += imp.inflation_delta;
        ind.unemployment += imp.unemployment_delta;
        ind.theft_rate += imp.theft_delta;
        ind.murder_rate += imp.murder_delta;
        ind.immigration_net_k += imp.immigration_delta;
        ind.democracy_index += imp.democracy_delta;
        ind.happiness_index += imp.happiness_delta;
        ind.institutional_trust = (ind.institutional_trust + imp.democracy_delta * 0.5).clamp(10.0, 96.0);
        ind.recompute_derived();

        self.state.president.approval_rating =
            (self.state.president.approval_rating + imp.approval_delta).clamp(10.0, 90.0);
        let player_id = self.state.player_party_id.clone();
        self.apply_national_support_delta(&player_id, imp.approval_delta * 0.35);
    }

    pub fn close_resolved_discussion(&mut self) {
        if self
            .state
            .active_discussion
            .as_ref()
            .is_some_and(|d| d.resolved)
        {
            self.state.active_discussion = None;
        }
    }
}
