//! Ciclo legislativo de proyectos de ley, votaciones nominales y despacho presidencial.
//!
//! Propósito y lógica:
//! - Tramita proyectos desde comisiones hasta debate en el pleno, votación nominal evaluada
//!   con reglas Lua 5.5.1 y firma/veto presidencial (IA o jugador).
//! - Aplica los impactos macroeconómicos y diplomáticos al promulgar o vetar una ley.

use super::{PoliticalSimulation, alloc_id};
use crate::models::*;
use crate::name_gen::DetRng;

impl PoliticalSimulation {
    /// Presenta un nuevo proyecto de ley o reforma de una ley en vigor al parlamento.
    pub fn submit_bill(
        &mut self,
        base_law_id: Option<String>,
        title: &str,
        category: &str,
        summary: &str,
        clauses: Vec<LawClause>,
        supermajority_required: bool,
    ) -> Result<ActiveBill, String> {
        let law_type = if supermajority_required {
            LawType::Constitutional
        } else {
            LawType::Normal
        };
        let threshold = if supermajority_required {
            self.state.country.constitutional_law_threshold
        } else {
            self.state.country.normal_law_threshold
        };
        self.submit_bill_v2(
            base_law_id,
            title,
            category,
            summary,
            clauses,
            law_type,
            threshold,
        )
    }

    /// Presenta un proyecto especificando tipo jurídico (normal/constitucional) y regla de votación.
    #[allow(clippy::too_many_arguments)]
    pub fn submit_bill_v2(
        &mut self,
        base_law_id: Option<String>,
        title: &str,
        category: &str,
        summary: &str,
        clauses: Vec<LawClause>,
        law_type: LawType,
        voting_threshold: VotingThreshold,
    ) -> Result<ActiveBill, String> {
        if self.state.parliament_dissolved {
            return Err("El Parlamento está disuelto. Espera a las elecciones para presentar leyes.".to_string());
        }
        if title.trim().len() < 4 {
            return Err("El título del proyecto debe tener al menos 4 caracteres.".to_string());
        }
        let eval = self.lua.evaluate_law(category, &clauses);
        let player_id = self.state.player_party_id.clone();
        let supermajority_required =
            voting_threshold.is_qualified() || law_type == LawType::Constitutional;

        let mut bill = ActiveBill {
            id: format!("BILL_{}", alloc_id(&mut self.state.next_id)),
            base_law_id,
            title: title.trim().to_string(),
            category: category.to_string(),
            law_type,
            voting_threshold,
            summary: summary.trim().to_string(),
            proposer_party_id: player_id,
            stage: BillStage::Committee,
            days_in_stage: 0,
            supermajority_required,
            ideology: eval.ideology,
            clauses,
            fiscal_impact_gdp_pct: eval.fiscal_impact_gdp_pct,
            approval_impact: eval.approval_impact,
            growth_impact: eval.growth_impact,
            equality_impact: eval.equality_impact,
            env_impact: eval.env_impact,
            projected_yes_pct: 50.0,
            votes_yes: 0,
            votes_no: 0,
            votes_abstain: 0,
            chamber_target: self.state.country.lower_house_name.clone(),
            legislator_votes: Vec::new(),
            last_resolution_note: format!(
                "Ingresado ({}) · Regla: {}.",
                law_type.label(),
                voting_threshold.label()
            ),
        };
        bill.projected_yes_pct = self.estimate_bill_support(&bill);
        let proposer = bill.proposer_party_id.clone();
        let bill_ideo = bill.ideology;
        self.state.active_bills.push(bill.clone());
        // Presentar un proyecto alinea o tensa las relaciones según afinidad ideológica.
        let rel_weight = if law_type == LawType::Constitutional { 0.10 } else { 0.06 };
        self.shift_relations_by_ideology_event(&proposer, &bill_ideo, rel_weight);
        self.push_news(
            "Parlamento",
            format!("Nuevo proyecto ({}) ingresado: {}", law_type.label(), bill.title),
            format!(
                "Regla: {} · Apoyo proyectado inicial: {:.0}%.",
                voting_threshold.label(),
                bill.projected_yes_pct
            ),
        );
        Ok(bill)
    }

    /// Adelanta inmediatamente la etapa de un proyecto para pruebas o sesiones extraordinarias.
    pub fn force_advance_bill(&mut self, bill_id: &str) -> Result<ActiveBill, String> {
        if self.state.parliament_dissolved {
            return Err("El Parlamento está disuelto. No hay sesiones activas.".to_string());
        }
        let idx = self
            .state
            .active_bills
            .iter()
            .position(|b| b.id == bill_id)
            .ok_or_else(|| "Proyecto de ley no encontrado".to_string())?;
        self.advance_bill_at(idx, true);
        if let Some(b) = self.state.active_bills.iter().find(|b| b.id == bill_id) {
            Ok(b.clone())
        } else if let Some(b) = self.state.past_bills.iter().rev().find(|b| b.id == bill_id) {
            Ok(b.clone())
        } else {
            Err("No se pudo recuperar el estado del proyecto".to_string())
        }
    }

    /// Permite que el presidente (o el jugador si controla la presidencia) firme o vete una ley.
    pub fn presidential_decision(&mut self, bill_id: &str, sign: bool) -> Result<String, String> {
        let idx = self
            .state
            .active_bills
            .iter()
            .position(|b| b.id == bill_id && b.stage == BillStage::PresidentialDesk)
            .ok_or_else(|| "Ese proyecto no está en despacho presidencial.".to_string())?;
        let mut bill = self.state.active_bills.remove(idx);
        if sign {
            bill.stage = BillStage::Enacted;
            bill.last_resolution_note = "Promulgada y publicada en el diario oficial.".to_string();
            self.enact_bill(&bill);
            self.state.president.laws_signed += 1;
            self.state.past_bills.push(bill.clone());
            Ok(format!("Ley promulgada: {}", bill.title))
        } else {
            bill.stage = BillStage::Vetoed;
            bill.last_resolution_note = "Vetada por el Poder Ejecutivo.".to_string();
            self.state.president.vetoes_issued += 1;
            let pres_party = self.state.president.leader.party_id.clone();
            let prop_party = bill.proposer_party_id.clone();
            self.adjust_party_relation(&pres_party, &prop_party, -0.22);
            self.state.past_bills.push(bill.clone());
            self.push_news(
                "Presidencia",
                format!("Veto presidencial: {}", bill.title),
                "El Ejecutivo devolvió la norma y deterioró la relación con el proponente.".to_string(),
            );
            Ok(format!("Ley vetada: {}", bill.title))
        }
    }

    pub(super) fn advance_bills(&mut self) {
        let mut i = 0;
        while i < self.state.active_bills.len() {
            self.state.active_bills[i].days_in_stage += 1;
            let ready = match self.state.active_bills[i].stage {
                BillStage::Committee => self.state.active_bills[i].days_in_stage >= 6,
                BillStage::FloorDebate => self.state.active_bills[i].days_in_stage >= 5,
                BillStage::RollCallVote => self.state.active_bills[i].days_in_stage >= 2,
                BillStage::PresidentialDesk => self.state.active_bills[i].days_in_stage >= 4,
                _ => false,
            };
            if ready {
                let removed = self.advance_bill_at(i, false);
                if !removed {
                    i += 1;
                }
            } else {
                i += 1;
            }
        }
    }

    fn advance_bill_at(&mut self, idx: usize, auto_exec: bool) -> bool {
        let stage = self.state.active_bills[idx].stage;
        match stage {
            BillStage::Committee => {
                let b = &mut self.state.active_bills[idx];
                b.stage = BillStage::FloorDebate;
                b.days_in_stage = 0;
                b.last_resolution_note = "Dictamen emitido; pasa a debate en el pleno.".to_string();
                false
            }
            BillStage::FloorDebate => {
                let proj = self.estimate_bill_support(&self.state.active_bills[idx]);
                let b = &mut self.state.active_bills[idx];
                b.projected_yes_pct = proj;
                b.stage = BillStage::RollCallVote;
                b.days_in_stage = 0;
                b.last_resolution_note = "Debate cerrado; votación nominal abierta.".to_string();
                false
            }
            BillStage::RollCallVote => {
                let (yes, no, abs, roll_call) = self.run_parliament_roll_call(&self.state.active_bills[idx]);
                let total_seats: u32 = self.state.parties.iter().map(|p| p.lower_seats).sum();
                let threshold = self.state.active_bills[idx].voting_threshold;
                let law_type = self.state.active_bills[idx].law_type;
                let req = threshold.required_votes(
                    total_seats.max(yes + no),
                    (yes + no).max(1),
                    self.state.country.supermajority_ratio,
                );
                let approved = threshold.is_approved(
                    yes,
                    no,
                    total_seats,
                    self.state.country.supermajority_ratio,
                );

                let mut bill = self.state.active_bills.remove(idx);
                bill.votes_yes = yes;
                bill.votes_no = no;
                bill.votes_abstain = abs;
                bill.legislator_votes = roll_call;

                if approved {
                    bill.stage = BillStage::PresidentialDesk;
                    bill.days_in_stage = 0;
                    bill.last_resolution_note = format!(
                        "Aprobada ({}) — {} ({yes} sí / {no} no / {abs} abst, req. {req}). Enviada a Presidencia.",
                        law_type.label(),
                        threshold.label()
                    );
                    self.push_news(
                        "Parlamento",
                        format!("Aprobada en pleno ({}): {}", law_type.label(), bill.title),
                        bill.last_resolution_note.clone(),
                    );
                    if auto_exec {
                        // Si el usuario fuerza avance y el presidente no es el jugador, resuelve de inmediato
                        if self.state.president.leader.party_id != self.state.player_party_id {
                            self.resolve_presidential_ai(&mut bill);
                            self.state.past_bills.push(bill);
                            return true;
                        }
                    }
                    self.state.active_bills.insert(idx, bill);
                    false
                } else {
                    bill.stage = BillStage::Rejected;
                    bill.last_resolution_note = format!(
                        "Rechazada ({}) — {} ({yes} sí / {no} no / {abs} abst, req. {req}).",
                        law_type.label(),
                        threshold.label()
                    );
                    self.push_news(
                        "Parlamento",
                        format!("Rechazada ({}): {}", law_type.label(), bill.title),
                        bill.last_resolution_note.clone(),
                    );
                    self.state.past_bills.push(bill);
                    true
                }
            }
            BillStage::PresidentialDesk => {
                let mut bill = self.state.active_bills.remove(idx);
                self.resolve_presidential_ai(&mut bill);
                self.state.past_bills.push(bill);
                true
            }
            _ => false,
        }
    }

    fn resolve_presidential_ai(&mut self, bill: &mut ActiveBill) {
        let pres_party_id = self.state.president.leader.party_id.clone();
        let pres_ideo = self.state.president.leader.ideology;
        let aff = self.lua.ideology_affinity(&pres_ideo, &bill.ideology);
        let rel = self.relation_between(&pres_party_id, &bill.proposer_party_id);
        let should_sign = bill.proposer_party_id == pres_party_id
            || (aff >= 0.42 && rel > -0.35)
            || rel >= 0.45
            || bill.approval_impact > 1.6;
        if should_sign {
            bill.stage = BillStage::Enacted;
            bill.last_resolution_note = "Promulgada por la Presidencia.".to_string();
            self.enact_bill(bill);
            self.state.president.laws_signed += 1;
        } else {
            bill.stage = BillStage::Vetoed;
            bill.last_resolution_note = "Vetada por objeción presidencial y choque político.".to_string();
            self.state.president.vetoes_issued += 1;
            self.adjust_party_relation(&pres_party_id, &bill.proposer_party_id, -0.18);
            self.push_news(
                "Presidencia",
                format!("El Ejecutivo veta '{}'", bill.title),
                "Requiere mayoría calificada o reforma para volver a votarse.".to_string(),
            );
        }
    }

    fn enact_bill(&mut self, bill: &ActiveBill) {
        self.state.indicators.fiscal_balance_pct = (self.state.indicators.fiscal_balance_pct + bill.fiscal_impact_gdp_pct).clamp(-15.0, 10.0);
        self.state.indicators.gdp_growth = (self.state.indicators.gdp_growth + bill.growth_impact).clamp(-8.0, 12.0);
        self.state.indicators.equality_index = (self.state.indicators.equality_index + bill.equality_impact).clamp(15.0, 95.0);
        self.state.indicators.environment_index = (self.state.indicators.environment_index + bill.env_impact).clamp(15.0, 95.0);
        self.state.president.approval_rating = (self.state.president.approval_rating + bill.approval_impact * 0.45).clamp(12.0, 90.0);
        self.apply_national_support_delta(&bill.proposer_party_id, bill.approval_impact * 0.32);
        // Promulgar una ley refuerza alianzas afines y tensiona seriamente a la oposición ideológica.
        let enact_weight = if bill.law_type == LawType::Constitutional { 0.20 } else { 0.14 };
        self.shift_relations_by_ideology_event(&bill.proposer_party_id, &bill.ideology, enact_weight);

        if let Some(base_id) = &bill.base_law_id {
            if let Some(existing) = self.state.laws.iter_mut().find(|l| l.id == *base_id) {
                existing.version += 1;
                existing.title = bill.title.clone();
                existing.law_type = bill.law_type;
                existing.voting_threshold = bill.voting_threshold;
                existing.summary = bill.summary.clone();
                existing.author_party_id = bill.proposer_party_id.clone();
                existing.ideology = bill.ideology;
                existing.fiscal_impact_gdp_pct = bill.fiscal_impact_gdp_pct;
                existing.approval_impact = bill.approval_impact;
                existing.growth_impact = bill.growth_impact;
                existing.equality_impact = bill.equality_impact;
                existing.env_impact = bill.env_impact;
                existing.clauses = bill.clauses.clone();
            }
        } else {
            self.state.laws.push(Law {
                id: format!("LAW_{}", alloc_id(&mut self.state.next_id)),
                title: bill.title.clone(),
                category: bill.category.clone(),
                law_type: bill.law_type,
                voting_threshold: bill.voting_threshold,
                summary: bill.summary.clone(),
                version: 1,
                enacted_year: self.state.start_year + (self.state.day / 365) as u32,
                author_party_id: bill.proposer_party_id.clone(),
                ideology: bill.ideology,
                fiscal_impact_gdp_pct: bill.fiscal_impact_gdp_pct,
                approval_impact: bill.approval_impact,
                growth_impact: bill.growth_impact,
                equality_impact: bill.equality_impact,
                env_impact: bill.env_impact,
                clauses: bill.clauses.clone(),
            });
        }
        self.push_news(
            "Ley en vigor",
            format!("Promulgada ({}): {}", bill.law_type.label(), bill.title),
            format!("Fiscal {:+.2}% PIB | Crecimiento {:+.2}% | Aprobación {:+.1}%", bill.fiscal_impact_gdp_pct, bill.growth_impact, bill.approval_impact),
        );
    }

    pub(super) fn estimate_bill_support(&self, bill: &ActiveBill) -> f32 {
        let total_seats = self.state.parties.iter().map(|p| p.lower_seats).sum::<u32>().max(1) as f32;
        let mut yes_seats = 0.0_f32;
        for p in &self.state.parties {
            let aff = self.lua.ideology_affinity(&p.ideology, &bill.ideology);
            let same = p.id == bill.proposer_party_id;
            let rel = self.relation_between(&p.id, &bill.proposer_party_id);
            let coal = p.in_coalition && bill.proposer_party_id == self.state.player_party_id;
            let (choice, _) = self.lua.decide_vote(
                aff,
                0.85,
                rel,
                same,
                coal,
                bill.approval_impact,
                self.state.president.next_election_day as i64 - self.state.day as i64,
                0.0,
            );
            if choice == "yes" {
                yes_seats += p.lower_seats as f32;
            } else if choice == "abstain" {
                yes_seats += (p.lower_seats as f32) * 0.25;
            }
        }
        ((yes_seats / total_seats) * 100.0).clamp(0.0, 100.0)
    }

    fn run_parliament_roll_call(&self, bill: &ActiveBill) -> (u32, u32, u32, Vec<LegislatorVote>) {
        let mut rng = DetRng::new(self.state.seed ^ self.state.day.wrapping_mul(17) ^ bill.title.len() as u64);
        let mut yes_total = 0u32;
        let mut no_total = 0u32;
        let mut abs_total = 0u32;
        let mut sample_votes = Vec::new();
        let days_left = self.state.president.next_election_day as i64 - self.state.day as i64;

        // Voto ponderado exacto según escaños reales, afinidad ideológica y relación con el proponente.
        for p in &self.state.parties {
            let party_aff = self.lua.ideology_affinity(&p.ideology, &bill.ideology);
            let same = p.id == bill.proposer_party_id;
            let rel = self.relation_between(&p.id, &bill.proposer_party_id);
            let coal = p.in_coalition && bill.proposer_party_id == self.state.player_party_id;
            for seat_idx in 0..p.lower_seats {
                let noise = rng.range_f32(-0.08, 0.08);
                let loyalty = rng.range_f32(0.55, 0.98);
                let (choice, reason) = self.lua.decide_vote(
                    party_aff,
                    loyalty,
                    rel,
                    same,
                    coal,
                    bill.approval_impact,
                    days_left,
                    noise,
                );
                match choice.as_str() {
                    "yes" => yes_total += 1,
                    "no" => no_total += 1,
                    _ => abs_total += 1,
                }
                if seat_idx < 3 {
                    let party_legs: Vec<&Politician> = self
                        .state
                        .legislators
                        .iter()
                        .filter(|l| l.party_id == p.id)
                        .collect();
                    if let Some(leg) = party_legs.get(seat_idx as usize % party_legs.len().max(1)) {
                        sample_votes.push(LegislatorVote {
                            politician_id: leg.id,
                            politician_name: leg.full_name.clone(),
                            party_id: p.id.clone(),
                            state_id: leg.state_id.clone(),
                            choice,
                            reason,
                        });
                    }
                }
            }
        }
        (yes_total, no_total, abs_total, sample_votes)
    }

    #[allow(dead_code)]
    pub(super) fn seed_initial_bill(&mut self) {
        if let Some(first_law) = self.state.laws.first().cloned() {
            let mut clauses = first_law.clauses.clone();
            if let Some(c) = clauses.first_mut() {
                c.value = (c.value + c.step).min(c.max_value);
            }
            let _ = self.submit_bill(
                Some(first_law.id),
                &format!("Reforma parcial: {}", first_law.title),
                &first_law.category,
                "Actualización presupuestaria y normativa abierta al debate del pleno.",
                clauses,
                false,
            );
            // Asigna la autoría inicial al oficialismo y recalcula proyección sin conflicto de borrow
            if let Some(mut bill) = self.state.active_bills.pop() {
                bill.proposer_party_id = self.state.president.leader.party_id.clone();
                bill.projected_yes_pct = self.estimate_bill_support(&bill);
                self.state.active_bills.push(bill);
            }
        }
    }
}
