//! Campañas territoriales, discursos, negociación de coaliciones y elecciones nacionales.
//!
//! Propósito y lógica:
//! - Ejecuta la IA territorial periódica de partidos CPU evaluada con Lua 5.5.1.
//! - Gestiona campañas programadas, alocuciones públicas, alianzas/coaliciones y el
//!   cómputo presidencial con balotaje cuando corresponde.

use super::{PoliticalSimulation, alloc_id};
use crate::electoral::{
    normalize_state_support, ranked_national_results, recompute_national_support,
    recompute_parliament_seats,
};
use crate::models::*;
use crate::name_gen::DetRng;

impl PoliticalSimulation {
    pub(super) fn run_cpu_party_ai(&mut self, day: u64) {
        let mut rng = DetRng::new(self.state.seed ^ day.wrapping_mul(37));
        let player_id = self.state.player_party_id.clone();
        let cpu_indices: Vec<usize> = self
            .state
            .parties
            .iter()
            .enumerate()
            .filter(|(_, p)| p.id != player_id)
            .map(|(i, _)| i)
            .collect();

        // 1. Campañas territoriales diversificadas (mítines, TV, foros, puerta a puerta, giras).
        for &idx in &cpu_indices {
            if self.state.parties[idx].funds <= 180_000.0 || rng.next_f32() > 0.45 {
                continue;
            }
            let pid = self.state.parties[idx].id.clone();
            let pacr = self.state.parties[idx].acronym.clone();
            let funds = self.state.parties[idx].funds;

            let mut best_state: Option<(String, String, f32)> = None;
            let mut best_score = -1.0_f32;
            for st in &self.state.states {
                let my_sup = *self.state.parties[idx].state_support.get(&st.id).unwrap_or(&0.0);
                let leader_sup = self
                    .state
                    .parties
                    .iter()
                    .find(|p| p.id == st.leading_party_id)
                    .and_then(|p| p.state_support.get(&st.id).copied())
                    .unwrap_or(my_sup);
                let score = self.lua.campaign_state_score(
                    my_sup,
                    leader_sup,
                    st.registered_voters_k,
                    st.campaign_fatigue,
                );
                if score > best_score {
                    best_score = score;
                    best_state = Some((st.id.clone(), st.name.clone(), score));
                }
            }

            if let Some((sid, sname, _)) = best_state {
                let roll = rng.next_f32();
                let (kind, cost, base_boost, label, major) = if funds > 520_000.0 && roll < 0.16 {
                    (CampaignKind::StateTour, 420_000.0, 3.2, "Gira estatal", true)
                } else if funds > 440_000.0 && roll < 0.36 {
                    (CampaignKind::TvSpot, 340_000.0, 2.5, "Pauta en TV y radio", true)
                } else if funds > 320_000.0 && roll < 0.58 {
                    (CampaignKind::PublicDebate, 240_000.0, 2.1, "Foro abierto", false)
                } else if funds > 260_000.0 && roll < 0.80 {
                    (CampaignKind::Rally, 180_000.0, 1.7, "Acto territorial", false)
                } else {
                    (CampaignKind::DoorToDoor, 120_000.0, 1.3, "Puerta a puerta", false)
                };

                if funds >= cost + 50_000.0 {
                    let boost = (base_boost * rng.range_f32(0.75, 1.15)).max(0.6);
                    self.state.parties[idx].funds -= cost;
                    self.state.campaigns.push(CampaignEvent {
                        id: alloc_id(&mut self.state.next_id),
                        party_id: pid,
                        state_id: sid,
                        state_name: sname.clone(),
                        kind,
                        title: format!("{label} de {pacr} en {sname}"),
                        scheduled_day: day + 1 + (rng.next_u64() % 3),
                        cost,
                        expected_boost: boost,
                        completed: false,
                    });
                    if major {
                        self.push_news(
                            "Campaña Rival",
                            format!("{pacr} lanza {label} en {sname}"),
                            format!("Inversión de campaña estimada en ${:.0}k.", cost / 1000.0),
                        );
                    }
                }
            }
        }

        // 2. Discursos programados en medios por partidos CPU afines a su línea editorial.
        let outlets = media_outlets_catalog();
        let active_cpu_speeches = self
            .state
            .scheduled_speeches
            .iter()
            .filter(|s| !s.completed && s.party_id != player_id)
            .count();
        if !outlets.is_empty() && active_cpu_speeches < 4 {
            for &idx in &cpu_indices {
                if rng.next_f32() > 0.30 {
                    continue;
                }
                let pid = self.state.parties[idx].id.clone();
                let pacr = self.state.parties[idx].acronym.clone();
                let p_ideo = self.state.parties[idx].ideology;
                let funds = self.state.parties[idx].funds;

                let desired_leaning = if p_ideo.economic < -0.22 {
                    "izquierda"
                } else if p_ideo.economic > 0.22 {
                    "derecha"
                } else {
                    "centro"
                };
                let outlet = outlets
                    .iter()
                    .find(|o| o.audience_leaning == desired_leaning && funds >= o.cost + 80_000.0)
                    .or_else(|| outlets.iter().find(|o| funds >= o.cost + 80_000.0));
                let Some(outlet) = outlet else { continue };

                // Busca rival o aliado según relación/afinidad.
                let mut rival: Option<(String, String, f32)> = None;
                let mut ally: Option<(String, String, f32)> = None;
                for other in &self.state.parties {
                    if other.id == pid {
                        continue;
                    }
                    let rel = self.relation_between(&pid, &other.id);
                    if rival.as_ref().is_none_or(|r| rel < r.2) {
                        rival = Some((other.id.clone(), other.acronym.clone(), rel));
                    }
                    if ally.as_ref().is_none_or(|a| rel > a.2) {
                        ally = Some((other.id.clone(), other.acronym.clone(), rel));
                    }
                }

                let act_roll = rng.next_f32();
                let (action_kind, target_id, target_label, tone) = if act_roll < 0.38 {
                    if let Some((rid, racr, rel)) = rival {
                        if rel < 0.10 {
                            ("attack_party".to_string(), rid, racr, "crítico".to_string())
                        } else {
                            ("encourage_vote".to_string(), String::new(), "Base electoral".to_string(), "movilizador".to_string())
                        }
                    } else {
                        ("encourage_vote".to_string(), String::new(), "Base electoral".to_string(), "movilizador".to_string())
                    }
                } else if act_roll < 0.62 {
                    if let Some((aid, aacr, rel)) = ally {
                        if rel > 0.18 {
                            ("praise_party".to_string(), aid, aacr, "conciliador".to_string())
                        } else {
                            ("praise_ideology".to_string(), self.state.parties[idx].primary_ideology.clone(), "Programa propio".to_string(), "programático".to_string())
                        }
                    } else {
                        ("praise_ideology".to_string(), self.state.parties[idx].primary_ideology.clone(), "Programa propio".to_string(), "programático".to_string())
                    }
                } else {
                    ("encourage_vote".to_string(), String::new(), "Base electoral".to_string(), "movilizador".to_string())
                };

                self.state.parties[idx].funds -= outlet.cost;
                self.state.scheduled_speeches.push(ScheduledSpeech {
                    id: alloc_id(&mut self.state.next_id),
                    party_id: pid,
                    scheduled_day: day + 1 + (rng.next_u64() % 2),
                    outlet_id: outlet.id.clone(),
                    outlet_name: outlet.name.clone(),
                    channel: outlet.channel.clone(),
                    audience_leaning: outlet.audience_leaning.clone(),
                    action_kind,
                    target_id,
                    target_label,
                    tone,
                    cost: outlet.cost,
                    completed: false,
                    result_summary: String::new(),
                });
                if rng.next_f32() < 0.40 {
                    self.push_news(
                        "Medios",
                        format!("{pacr} agenda intervención en {}", outlet.name),
                        "La agenda pública nacional sigue en movimiento.".to_string(),
                    );
                }
                break;
            }
        }

        // 3. Diplomacia orgánica entre partidos CPU basada en afinidad ideológica.
        if cpu_indices.len() >= 2 && day % 10 == 0 {
            let i_a = cpu_indices[(rng.next_u64() as usize) % cpu_indices.len()];
            let mut i_b = cpu_indices[(rng.next_u64() as usize) % cpu_indices.len()];
            if i_a == i_b {
                i_b = cpu_indices[(cpu_indices.iter().position(|&x| x == i_a).unwrap_or(0) + 1) % cpu_indices.len()];
            }
            let id_a = self.state.parties[i_a].id.clone();
            let id_b = self.state.parties[i_b].id.clone();
            let ac_a = self.state.parties[i_a].acronym.clone();
            let ac_b = self.state.parties[i_b].acronym.clone();
            let ideo_a = self.state.parties[i_a].ideology;
            let ideo_b = self.state.parties[i_b].ideology;
            let aff = self.lua.ideology_affinity(&ideo_a, &ideo_b);
            let delta = (aff - 0.48) * 0.16;
            if delta.abs() > 0.015 {
                self.adjust_party_relation(&id_a, &id_b, delta);
                if delta > 0.045 {
                    self.push_news(
                        "Diplomacia",
                        format!("Acercamiento entre {ac_a} y {ac_b}"),
                        "Ambos partidos estrechan lazos por afinidad programática.".to_string(),
                    );
                } else if delta < -0.045 {
                    self.push_news(
                        "Diplomacia",
                        format!("Tensión política entre {ac_a} y {ac_b}"),
                        "Diferencias ideológicas enfrían el diálogo entre bancadas.".to_string(),
                    );
                }
            }
        }

        // 4. Iniciativas legislativas propias de partidos CPU cuando el Parlamento está constituido.
        if !self.state.parliament_dissolved && self.state.active_bills.len() < 3 && rng.next_f32() < 0.42 {
            let candidates: Vec<usize> = cpu_indices
                .iter()
                .copied()
                .filter(|&i| self.state.parties[i].lower_seats > 0)
                .collect();
            if !candidates.is_empty() {
                let idx = candidates[(rng.next_u64() as usize) % candidates.len()];
                let pid = self.state.parties[idx].id.clone();
                let pacr = self.state.parties[idx].acronym.clone();
                let p_ideo = self.state.parties[idx].ideology;
                let catalog = super::law_catalog::real_law_catalog();
                let mut best_law = None;
                let mut best_aff = -1.0_f32;
                for entry in catalog {
                    let already = self.state.active_bills.iter().any(|b| b.title == entry.title)
                        || self.state.laws.iter().any(|l| l.title == entry.title);
                    if already {
                        continue;
                    }
                    let aff = self.lua.ideology_affinity(&p_ideo, &entry.ideology) + rng.range_f32(-0.08, 0.08);
                    if aff > best_aff {
                        best_aff = aff;
                        best_law = Some(entry);
                    }
                }
                if let Some(entry) = best_law {
                    let bill_id = format!("CPU_BILL_{}", alloc_id(&mut self.state.next_id));
                    let mut bill = ActiveBill {
                        id: bill_id,
                        base_law_id: None,
                        title: entry.title.clone(),
                        category: entry.category.clone(),
                        law_type: entry.law_type,
                        voting_threshold: entry.voting_threshold,
                        summary: entry.summary.clone(),
                        proposer_party_id: pid.clone(),
                        stage: BillStage::Committee,
                        days_in_stage: 0,
                        supermajority_required: entry.voting_threshold.is_qualified()
                            || entry.law_type == LawType::Constitutional,
                        ideology: entry.ideology,
                        clauses: Vec::new(),
                        fiscal_impact_gdp_pct: entry.impacts.expense_pct_delta - entry.impacts.revenue_pct_delta,
                        approval_impact: entry.impacts.approval_delta,
                        growth_impact: entry.impacts.gdp_pct_delta,
                        equality_impact: entry.impacts.democracy_delta * 0.25,
                        env_impact: 0.0,
                        projected_yes_pct: 50.0,
                        votes_yes: 0,
                        votes_no: 0,
                        votes_abstain: 0,
                        chamber_target: self.state.country.lower_house_name.clone(),
                        legislator_votes: Vec::new(),
                        last_resolution_note: format!("Iniciativa parlamentaria presentada por {pacr}."),
                    };
                    bill.projected_yes_pct = self.estimate_bill_support(&bill);
                    let bill_ideo = bill.ideology;
                    let bill_title = bill.title.clone();
                    let yes_pct = bill.projected_yes_pct;
                    self.state.active_bills.push(bill);
                    self.shift_relations_by_ideology_event(&pid, &bill_ideo, 0.05);
                    self.push_news(
                        "Parlamento",
                        format!("{pacr} presenta proyecto: {bill_title}"),
                        format!("Apoyo inicial proyectado en cámara: {yes_pct:.0}%."),
                    );
                }
            }
        }
    }

    /// Programa una campaña del partido jugador en un estado real específico.
    pub fn schedule_campaign(
        &mut self,
        state_id: &str,
        kind: CampaignKind,
        days_from_now: u64,
    ) -> Result<CampaignEvent, String> {
        let (cost, base_boost, label) = match kind {
            CampaignKind::Rally => (180_000.0, 2.2, "Mitin ciudadano"),
            CampaignKind::TvSpot => (340_000.0, 3.1, "Pauta en TV y radio"),
            CampaignKind::DoorToDoor => (120_000.0, 1.7, "Recorrido puerta a puerta"),
            CampaignKind::PublicDebate => (240_000.0, 2.8, "Foro y debate abierto"),
            CampaignKind::StateTour => (420_000.0, 3.9, "Gira estatal intensiva"),
        };

        let st_idx = self
            .state
            .states
            .iter()
            .position(|s| s.id == state_id)
            .ok_or_else(|| "Estado no encontrado".to_string())?;
        let state_name = self.state.states[st_idx].name.clone();
        let fatigue = self.state.states[st_idx].campaign_fatigue;
        let player_id = self.state.player_party_id.clone();

        let party = self
            .state
            .parties
            .iter_mut()
            .find(|p| p.id == player_id)
            .ok_or_else(|| "Partido del jugador no encontrado".to_string())?;
        if party.funds < cost {
            return Err("Fondos insuficientes para financiar esta campaña.".to_string());
        }
        party.funds -= cost;
        let boost = (base_boost * (1.0 - fatigue * 0.45)).max(0.5);
        self.state.states[st_idx].campaign_fatigue = (fatigue + 0.25).min(0.85);

        let ev = CampaignEvent {
            id: alloc_id(&mut self.state.next_id),
            party_id: player_id,
            state_id: state_id.to_string(),
            state_name: state_name.clone(),
            kind,
            title: format!("{label} en {state_name}"),
            scheduled_day: self.state.day + days_from_now.max(1),
            cost,
            expected_boost: boost,
            completed: false,
        };
        self.state.campaigns.push(ev.clone());
        Ok(ev)
    }

    /// Ejecuta un discurso público del jugador afectando ideología y apoyo porcentual.
    pub fn deliver_speech(
        &mut self,
        topic: &str,
        tone: &str,
        target_state_id: Option<&str>,
    ) -> Result<String, String> {
        let player_id = self.state.player_party_id.clone();
        let party_idx = self
            .state
            .parties
            .iter()
            .position(|p| p.id == player_id)
            .ok_or_else(|| "Partido no encontrado".to_string())?;

        let tone_mult = match tone {
            "moderado" => 1.0,
            "firme" => 1.25,
            "tecnico" => 0.9,
            "emocional" => 1.35,
            _ => 1.0,
        };

        // Ligero ajuste ideológico según el tema
        {
            let ideo = &mut self.state.parties[party_idx].ideology;
            match topic {
                "economia" => ideo.economic = (ideo.economic + 0.04).clamp(-1.0, 1.0),
                "social" => ideo.economic = (ideo.economic - 0.04).clamp(-1.0, 1.0),
                "seguridad" => ideo.social = (ideo.social - 0.03).clamp(-1.0, 1.0),
                "ambiente" => ideo.environmental = (ideo.environmental + 0.05).clamp(-1.0, 1.0),
                "derechos" => ideo.social = (ideo.social + 0.04).clamp(-1.0, 1.0),
                "federalismo" => ideo.institutional = (ideo.institutional - 0.04).clamp(-1.0, 1.0),
                _ => {}
            }
        }

        let charisma = self.state.parties[party_idx].leader.charisma;
        let speech_ideo = self.state.parties[party_idx].ideology;
        let boost = (0.75 + charisma * 1.1) * tone_mult;
        let summary = if let Some(sid) = target_state_id.filter(|s| !s.is_empty()) {
            self.apply_state_support_delta(&player_id, sid, boost * 1.8);
            let sname = self
                .state
                .states
                .iter()
                .find(|s| s.id == sid)
                .map(|s| s.name.clone())
                .unwrap_or_else(|| sid.to_string());
            format!("Discurso sobre {topic} ({tone}) en {sname}: +{:.1}% de apoyo local.", boost * 1.8)
        } else {
            self.apply_national_support_delta(&player_id, boost * 0.65);
            format!("Mensaje nacional sobre {topic} ({tone}): +{:.1}% de impulso en encuestas.", boost * 0.65)
        };

        // El discurso acerca a partidos afines y aleja a quienes chocan ideológicamente.
        let rel_weight = match tone {
            "firme" => 0.08,
            "emocional" => 0.07,
            "moderado" => 0.04,
            _ => 0.05,
        };
        self.shift_relations_by_ideology_event(&player_id, &speech_ideo, rel_weight);

        recompute_national_support(&mut self.state.parties, &self.state.states);
        if !self.state.parliament_dissolved {
            recompute_parliament_seats(&mut self.state);
        }
        self.push_news("Discurso", format!("Alocución pública: {topic}"), summary.clone());
        Ok(summary)
    }

    /// Negocia apoyo político con otro partido para coalición o votación legislativa.
    /// Las relaciones ideológicas determinan si acepta, exige fondos diplomáticos o rechaza.
    pub fn negotiate_coalition(&mut self, target_party_id: &str) -> Result<String, String> {
        let player_id = self.state.player_party_id.clone();
        if target_party_id == player_id {
            return Err("No puedes formar coalición con tu propio partido.".to_string());
        }
        let player_ideo = self.player_ideology();
        let (target_name, target_ideo, already_in, prev_rel) = {
            let p = self
                .state
                .parties
                .iter()
                .find(|p| p.id == target_party_id)
                .ok_or_else(|| "Partido objetivo no encontrado".to_string())?;
            (p.name.clone(), p.ideology, p.in_coalition, self.relation_between(&player_id, target_party_id))
        };
        let affinity = self.lua.ideology_affinity(&player_ideo, &target_ideo);

        // Si ya existe coalición, la negociación refuerza la confianza mutua.
        if already_in {
            self.adjust_party_relation(&player_id, target_party_id, 0.08);
            let new_rel = self.relation_between(&player_id, target_party_id);
            return Ok(format!(
                "Alianza reforzada con {} ({} · {:.0}%).",
                target_name,
                relation_tier(new_rel),
                new_rel * 100.0
            ));
        }

        // Rivales ideológicos fuertes rechazan pactos o exigen fuerte inversión diplomática.
        if prev_rel <= -0.45 && affinity < 0.40 {
            let cost = 150_000.0;
            let player_funds = self
                .state
                .parties
                .iter()
                .find(|p| p.id == player_id)
                .map(|p| p.funds)
                .unwrap_or(0.0);
            if player_funds < cost {
                return Ok(format!(
                    "{} rechaza negociar: rivalidad ideológica ({} · {:.0}%). Se requieren $150k para abrir diálogo.",
                    target_name,
                    relation_tier(prev_rel),
                    prev_rel * 100.0
                ));
            }
            if let Some(pl) = self.state.parties.iter_mut().find(|p| p.id == player_id) {
                pl.funds -= cost;
            }
            self.adjust_party_relation(&player_id, target_party_id, 0.07);
            let new_rel = self.relation_between(&player_id, target_party_id);
            return Ok(format!(
                "{} acepta una tregua temporal (-$150k). Relación actual: {} ({:.0}%).",
                target_name,
                relation_tier(new_rel),
                new_rel * 100.0
            ));
        }

        // Ganancia proporcional a la afinidad ideológica entre ambos partidos.
        let gain = 0.05 + affinity * 0.17;
        self.adjust_party_relation(&player_id, target_party_id, gain);
        let new_rel = self.relation_between(&player_id, target_party_id);
        let tier = relation_tier(new_rel);

        if (affinity >= 0.48 && new_rel >= 0.28) || new_rel >= 0.55 {
            if let Some(p) = self.state.parties.iter_mut().find(|p| p.id == target_party_id) {
                p.in_coalition = true;
            }
            let msg = format!(
                "{} se une a tu coalición ({} · relación {:.0}%).",
                target_name,
                tier,
                new_rel * 100.0
            );
            self.push_news("Coalición", msg.clone(), "Mayor respaldo proyectado en votaciones del Congreso.".to_string());
            Ok(msg)
        } else {
            Ok(format!(
                "Diálogo con {}: {} (afinidad {:.0}%, relación {:.0}%).",
                target_name,
                tier,
                affinity * 100.0,
                new_rel * 100.0
            ))
        }
    }

    pub(super) fn hold_parliamentary_election(&mut self) {
        let was_dissolved = self.state.parliament_dissolved;
        self.state.parliament_dissolved = false;
        normalize_state_support(&mut self.state.parties, &mut self.state.states);
        recompute_national_support(&mut self.state.parties, &self.state.states);
        recompute_parliament_seats(&mut self.state);
        self.apply_elected_deputies_after_election();
        self.ensure_committees();

        let term_days = (self.state.country.presidential_term_years as u64) * 365;
        let next_parl = self.state.day + term_days;
        self.state.president.next_election_day = next_parl;
        self.state.president.parliament_election_start_day =
            next_parl.saturating_sub(super::elections::PARLIAMENT_ELECTION_WINDOW_DAYS as u64);

        if was_dissolved {
            self.push_news(
                "Parlamento",
                "Se constituye el nuevo Parlamento".to_string(),
                "Los diputados y senadores electos asumen sus curules tras la jornada electoral.".to_string(),
            );
        }
    }

    pub(super) fn hold_presidential_election(&mut self) {
        normalize_state_support(&mut self.state.parties, &mut self.state.states);
        recompute_national_support(&mut self.state.parties, &self.state.states);
        let ranked = ranked_national_results(&self.state.parties);
        self.state.president.last_election_results = ranked.iter().cloned().collect();

        if let Some((winner_id, winner_pct)) = ranked.first().cloned() {
            let needs_runoff =
                self.state.country.runoff_required && winner_pct < 45.0 && ranked.len() >= 2;
            let final_winner_id = if needs_runoff {
                let second_id = ranked[1].0.clone();
                self.state.president.runoff_pending = false;
                self.state.president.runoff_candidates = vec![winner_id.clone(), second_id.clone()];
                let w1_ideo = self
                    .state
                    .parties
                    .iter()
                    .find(|p| p.id == winner_id)
                    .map(|p| p.ideology)
                    .unwrap_or(self.player_ideology());
                let w2_ideo = self
                    .state
                    .parties
                    .iter()
                    .find(|p| p.id == second_id)
                    .map(|p| p.ideology)
                    .unwrap_or(self.player_ideology());
                let mut v1 = 0.0_f32;
                let mut v2 = 0.0_f32;
                for p in &self.state.parties {
                    let s1 = self.lua.ideology_affinity(&p.ideology, &w1_ideo) * 0.65
                        + (self.relation_between(&p.id, &winner_id) + 1.0) * 0.175;
                    let s2 = self.lua.ideology_affinity(&p.ideology, &w2_ideo) * 0.65
                        + (self.relation_between(&p.id, &second_id) + 1.0) * 0.175;
                    if s1 >= s2 {
                        v1 += p.national_support;
                    } else {
                        v2 += p.national_support;
                    }
                }
                if v1 >= v2 {
                    winner_id
                } else {
                    second_id
                }
            } else {
                winner_id
            };

            let win_meta = self.state.parties.iter().find(|p| p.id == final_winner_id).map(|p| {
                (
                    p.leader.clone(),
                    p.secretary.clone(),
                    p.color_hex.clone(),
                    p.national_support,
                    p.name.clone(),
                )
            });

            if let Some((fallback_leader, fallback_sec, color_hex, win_support, win_party_name)) =
                win_meta
            {
                let (pres_pol, vp_pol) = if final_winner_id == self.state.player_party_id {
                    self.resolve_player_presidential_ticket(&color_hex, &fallback_leader)
                } else {
                    let vp = if self.state.country.has_vice_president {
                        fallback_sec.or_else(|| {
                            self.state
                                .legislators
                                .iter()
                                .find(|l| l.party_id == final_winner_id && l.id != fallback_leader.id)
                                .cloned()
                        })
                    } else {
                        None
                    };
                    (fallback_leader, vp)
                };

                let pres_name = pres_pol.full_name.clone();
                let vp_note = vp_pol
                    .as_ref()
                    .map(|v| format!(" · Vicepresidencia: {}", v.full_name))
                    .unwrap_or_default();
                let country_name = self.state.country.name.clone();
                let term_days = (self.state.country.presidential_term_years as u64) * 365;
                self.state.president.leader = pres_pol;
                self.state.president.vice_president = vp_pol;
                self.state.president.approval_rating = (win_support + 14.0).clamp(38.0, 74.0);
                self.state.president.term_start_day = self.state.day;
                self.state.president.term_end_day = self.state.day + term_days;
                self.state.president.presidential_election_day = self.state.day + term_days;
                self.state.presidential_ticket.election_active = false;
                self.state.presidential_ticket.pool.clear();

                self.push_news(
                    "Elecciones",
                    format!("{} gana la presidencia de {}", win_party_name, country_name),
                    format!(
                        "Asume {} con {:.1}% de respaldo nacional{vp_note}.",
                        pres_name, winner_pct
                    ),
                );
            }
        }
    }

    #[allow(dead_code)]
    pub(super) fn hold_national_election(&mut self) {
        self.hold_parliamentary_election();
        self.hold_presidential_election();
    }
}
