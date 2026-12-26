//! Programación y ejecución de discursos en calendario a través de medios de comunicación.
//!
//! Propósito y lógica:
//! - Reemplaza los discursos por estado por discursos agendados en un día concreto del calendario
//!   mediante fuentes de comunicación reales (radio, TV o redes sociales).
//! - Cada medio tiene una audiencia con sesgo ideológico (izquierda, centro o derecha) y alcance
//!   propio que amplifica o penaliza el mensaje.
//! - Soporta hablar bien o mal de un partido, hablar bien o mal de una ideología, o dar un
//!   discurso sobre la importancia de votar (sube tu apoyo personal y ligeramente el del partido).

use super::{alloc_id, format_date, PoliticalSimulation};
use crate::electoral::{recompute_national_support, recompute_parliament_seats};
use crate::models::{find_ideology_preset, media_outlets_catalog, ScheduledSpeech};

impl PoliticalSimulation {
    /// Agenda un discurso en un medio (radio, TV o redes) para ejecutarse en `scheduled_day`.
    pub fn schedule_media_speech(
        &mut self,
        scheduled_day: u64,
        outlet_id: &str,
        action_kind: &str,
        target_id: &str,
        tone: &str,
    ) -> Result<ScheduledSpeech, String> {
        let min_day = self.state.day + 1;
        if scheduled_day < min_day {
            return Err("Elige un día futuro en el calendario.".to_string());
        }
        if scheduled_day > self.state.day + 365 {
            return Err("Solo puedes programar discursos hasta con 1 año de anticipación.".to_string());
        }

        let outlets = media_outlets_catalog();
        let outlet = outlets
            .into_iter()
            .find(|o| o.id == outlet_id.trim())
            .ok_or_else(|| "Fuente de comunicación no válida.".to_string())?;

        let action = match action_kind.trim() {
            "praise_party" | "attack_party" | "praise_ideology" | "attack_ideology"
            | "encourage_vote" => action_kind.trim().to_string(),
            _ => return Err("Tipo de discurso no válido.".to_string()),
        };

        let norm_tone = match tone.trim() {
            "moderado" | "firme" | "tecnico" | "emocional" => tone.trim().to_string(),
            _ => "moderado".to_string(),
        };

        let (resolved_target_id, target_label) = match action.as_str() {
            "praise_party" | "attack_party" => {
                let p = self
                    .state
                    .parties
                    .iter()
                    .find(|p| p.id == target_id.trim())
                    .ok_or_else(|| "Selecciona un partido válido.".to_string())?;
                (p.id.clone(), format!("{} ({})", p.name, p.acronym))
            }
            "praise_ideology" | "attack_ideology" => {
                let preset = find_ideology_preset(target_id.trim());
                (preset.id, preset.label)
            }
            _ => (String::new(), "Importancia de votar".to_string()),
        };

        let player_id = self.state.player_party_id.clone();
        let party = self
            .state
            .parties
            .iter_mut()
            .find(|p| p.id == player_id)
            .ok_or_else(|| "Partido del jugador no encontrado.".to_string())?;
        if party.funds < outlet.cost {
            return Err(format!(
                "Fondos insuficientes (${:.0} requeridos para {}).",
                outlet.cost, outlet.name
            ));
        }
        party.funds -= outlet.cost;

        let speech = ScheduledSpeech {
            id: alloc_id(&mut self.state.next_id),
            party_id: player_id,
            scheduled_day,
            outlet_id: outlet.id,
            outlet_name: outlet.name,
            channel: outlet.channel,
            audience_leaning: outlet.audience_leaning,
            action_kind: action,
            target_id: resolved_target_id,
            target_label,
            tone: norm_tone,
            cost: outlet.cost,
            completed: false,
            result_summary: String::new(),
        };
        self.state.scheduled_speeches.push(speech.clone());
        self.state
            .scheduled_speeches
            .sort_by_key(|s| (s.completed, s.scheduled_day, s.id));

        let date_str = format_date(self.state.start_year, scheduled_day);
        self.push_news(
            "Agenda",
            format!("Discurso agendado en {}", speech.outlet_name),
            format!("Programado para el {date_str} · Tema: {}.", speech.target_label),
        );
        Ok(speech)
    }

    /// Cancela un discurso pendiente y reembolsa el 50% del costo de pauta mediática.
    pub fn cancel_scheduled_speech(&mut self, speech_id: u64) -> Result<String, String> {
        let Some(pos) = self
            .state
            .scheduled_speeches
            .iter()
            .position(|s| s.id == speech_id && !s.completed)
        else {
            return Err("No se encontró un discurso pendiente con ese ID.".to_string());
        };
        let removed = self.state.scheduled_speeches.remove(pos);
        let refund = (removed.cost * 0.5).round();
        if let Some(p) = self
            .state
            .parties
            .iter_mut()
            .find(|p| p.id == removed.party_id)
        {
            p.funds += refund;
        }
        Ok(format!(
            "Discurso en {} cancelado. Reembolso: ${:.0}.",
            removed.outlet_name, refund
        ))
    }

    /// Ejecuta todos los discursos agendados cuya fecha haya llegado.
    pub(super) fn execute_due_speeches(&mut self, day: u64) {
        let due_indices: Vec<usize> = self
            .state
            .scheduled_speeches
            .iter()
            .enumerate()
            .filter(|(_, s)| !s.completed && s.scheduled_day <= day)
            .map(|(idx, _)| idx)
            .collect();

        if due_indices.is_empty() {
            return;
        }

        let outlets = media_outlets_catalog();
        let mut any_executed = false;

        for idx in due_indices {
            let speech = self.state.scheduled_speeches[idx].clone();
            let outlet = outlets.iter().find(|o| o.id == speech.outlet_id);
            let leaning_val = outlet.map(|o| o.leaning_value).unwrap_or(0.0);
            let reach = outlet.map(|o| o.reach).unwrap_or(1.0);
            let tone_mult = match speech.tone.as_str() {
                "firme" => 1.20_f32,
                "emocional" => 1.28_f32,
                "tecnico" => 0.92_f32,
                _ => 1.0_f32,
            };
            let charisma = self
                .state
                .parties
                .iter()
                .find(|p| p.id == speech.party_id)
                .map(|p| p.leader.charisma)
                .unwrap_or(0.65);

            // Afinidad de audiencia [-1..1]: +1 cuando el mensaje encaja con el público del medio.
            let summary = match speech.action_kind.as_str() {
                "encourage_vote" => {
                    let center_bonus = if leaning_val.abs() < 0.2 { 1.15 } else { 1.0 };
                    let social_bonus = if speech.channel == "social" { 1.18 } else { 1.0 };
                    let personal_gain =
                        (1.8 + charisma * 1.4) * reach * center_bonus * social_bonus * 0.85;
                    let party_gain = (0.45 + charisma * 0.35) * reach * center_bonus * 0.85;
                    self.state.leader_personal_support =
                        (self.state.leader_personal_support + personal_gain).clamp(5.0, 98.0);
                    self.apply_national_support_delta(&speech.party_id, party_gain);
                    for st in &mut self.state.states {
                        st.turnout_rate = (st.turnout_rate + 0.004 * reach).clamp(0.45, 0.92);
                    }
                    format!(
                        "Llamado al voto en {}: apoyo personal +{personal_gain:.1} pts, partido +{party_gain:.1}%.",
                        speech.outlet_name
                    )
                }
                "praise_party" => {
                    let target_econ = self
                        .state
                        .parties
                        .iter()
                        .find(|p| p.id == speech.target_id)
                        .map(|p| p.ideology.economic)
                        .unwrap_or(0.0);
                    let align = audience_alignment(leaning_val, target_econ);
                    let rel_delta = if speech.target_id == speech.party_id {
                        0.0
                    } else {
                        0.12 * tone_mult
                    };
                    if rel_delta > 0.0 {
                        self.adjust_party_relation(&speech.party_id, &speech.target_id, rel_delta);
                    }
                    let target_boost = (0.85 + charisma * 0.45) * reach * (0.75 + align * 0.45);
                    let self_boost = (0.35 + align * 0.95) * reach * tone_mult * 0.7;
                    self.apply_national_support_delta(&speech.target_id, target_boost);
                    if speech.target_id != speech.party_id {
                        self.apply_national_support_delta(&speech.party_id, self_boost);
                    }
                    self.state.leader_personal_support =
                        (self.state.leader_personal_support + align * 1.1 * reach).clamp(5.0, 98.0);
                    format!(
                        "Elogio a {} en {}: tu partido {:+.1}%, apoyo objetivo +{target_boost:.1}% (sintonía audiencia {}).",
                        speech.target_label,
                        speech.outlet_name,
                        if speech.target_id == speech.party_id { target_boost } else { self_boost },
                        alignment_label(align)
                    )
                }
                "attack_party" => {
                    let target_econ = self
                        .state
                        .parties
                        .iter()
                        .find(|p| p.id == speech.target_id)
                        .map(|p| p.ideology.economic)
                        .unwrap_or(0.0);
                    // Al atacar, conviene que la audiencia del medio sea OPUESTA al partido atacado.
                    let align = audience_alignment(leaning_val, -target_econ);
                    if speech.target_id != speech.party_id {
                        self.adjust_party_relation(
                            &speech.party_id,
                            &speech.target_id,
                            -0.16 * tone_mult,
                        );
                    }
                    let target_drop = (0.55 + charisma * 0.6) * reach * tone_mult * (0.5 + (align + 1.0) * 0.45);
                    let self_delta = align * (0.95 + charisma * 0.55) * reach * tone_mult * 0.75;
                    self.apply_national_support_delta(&speech.target_id, -target_drop);
                    if speech.target_id != speech.party_id {
                        self.apply_national_support_delta(&speech.party_id, self_delta);
                    }
                    self.state.leader_personal_support =
                        (self.state.leader_personal_support + align * 1.5 * reach).clamp(5.0, 98.0);
                    format!(
                        "Crítica a {} en {}: objetivo -{target_drop:.1}%, tu partido {:+.1}% (sintonía audiencia {}).",
                        speech.target_label,
                        speech.outlet_name,
                        if speech.target_id == speech.party_id { -target_drop } else { self_delta },
                        alignment_label(align)
                    )
                }
                "praise_ideology" => {
                    let preset = find_ideology_preset(&speech.target_id);
                    let align = audience_alignment(leaning_val, preset.vector.economic);
                    self.shift_relations_by_ideology_event(
                        &speech.party_id,
                        &preset.vector,
                        0.08 * tone_mult,
                    );
                    let self_delta = (0.35 + align * 1.25) * reach * tone_mult * 0.8;
                    self.apply_national_support_delta(&speech.party_id, self_delta);
                    self.state.leader_personal_support =
                        (self.state.leader_personal_support + align * 1.2 * reach).clamp(5.0, 98.0);
                    format!(
                        "Defensa de {} en {}: tu partido {:+.1}% (sintonía audiencia {}).",
                        speech.target_label,
                        speech.outlet_name,
                        self_delta,
                        alignment_label(align)
                    )
                }
                _ => {
                    // attack_ideology
                    let preset = find_ideology_preset(&speech.target_id);
                    let align = audience_alignment(leaning_val, -preset.vector.economic);
                    self.shift_relations_by_ideology_event(
                        &speech.party_id,
                        &preset.vector,
                        -0.08 * tone_mult,
                    );
                    let self_delta = align * (0.9 + charisma * 0.5) * reach * tone_mult * 0.8;
                    self.apply_national_support_delta(&speech.party_id, self_delta);
                    self.state.leader_personal_support =
                        (self.state.leader_personal_support + align * 1.4 * reach).clamp(5.0, 98.0);
                    format!(
                        "Crítica a {} en {}: tu partido {:+.1}% (sintonía audiencia {}).",
                        speech.target_label,
                        speech.outlet_name,
                        self_delta,
                        alignment_label(align)
                    )
                }
            };

            self.state.scheduled_speeches[idx].completed = true;
            self.state.scheduled_speeches[idx].result_summary = summary.clone();
            self.push_news(
                "Discurso",
                format!("Emitido en {} ({})", speech.outlet_name, speech.channel),
                summary,
            );
            any_executed = true;
        }

        if any_executed {
            recompute_national_support(&mut self.state.parties, &self.state.states);
            if !self.state.parliament_dissolved {
                recompute_parliament_seats(&mut self.state);
            }
        }
    }
}

/// Calcula qué tanto coincide la audiencia del medio con el eje económico del mensaje [-1.0..1.0].
fn audience_alignment(outlet_leaning: f32, message_economic: f32) -> f32 {
    if outlet_leaning.abs() < 0.15 {
        // Audiencia de centro premia moderación y penaliza extremos suaves.
        (0.55 - message_economic.abs() * 0.45).clamp(-0.35, 0.70)
    } else {
        (outlet_leaning * message_economic * 1.35 + 0.10).clamp(-0.90, 1.0)
    }
}

fn alignment_label(align: f32) -> &'static str {
    if align >= 0.45 {
        "Alta"
    } else if align >= 0.05 {
        "Media"
    } else {
        "Adversa"
    }
}
