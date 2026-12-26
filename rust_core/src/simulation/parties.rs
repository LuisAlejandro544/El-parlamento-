//! Gestión de partidos políticos, secretarías y matriz de relaciones ideológicas.
//!
//! Propósito y lógica:
//! - Calcula y mantiene la matriz simétrica de afinidad/relación entre todos los partidos.
//! - Permite elegir partidos existentes, nombrar secretarios (miembro o persona custom),
//!   actualizar ideologías y fundar nuevos partidos personalizados.

use super::setup::{build_custom_politician, normalize_secondary_ideology, rebuild_legislators_sample};
use super::{PoliticalSimulation, alloc_id};
use crate::electoral::{
    normalize_state_support, recompute_national_support, recompute_parliament_seats,
};
use crate::models::*;
use crate::name_gen::{DetRng, generate_person_name};
use std::collections::HashMap;

impl PoliticalSimulation {
    /// Recalcula la matriz simétrica de relaciones entre todos los partidos según sus ideologías.
    /// Si `reset_to_ideology` es false, mezcla ligeramente la relación previa con la afinidad ideológica actual.
    pub fn recompute_all_party_relations(&mut self, reset_to_ideology: bool) {
        let count = self.state.parties.len();
        let snapshot: Vec<PoliticalParty> = self.state.parties.clone();
        for i in 0..count {
            for j in 0..count {
                if i == j {
                    continue;
                }
                let other_id = snapshot[j].id.clone();
                let ideo_rel = compute_ideological_relation(&snapshot[i], &snapshot[j]);
                let next_val = if reset_to_ideology {
                    ideo_rel
                } else {
                    let prev = snapshot[i].relations.get(&other_id).copied().unwrap_or(ideo_rel);
                    (prev * 0.45 + ideo_rel * 0.55).clamp(-1.0, 1.0)
                };
                self.state.parties[i].relations.insert(other_id, next_val);
            }
        }
        self.sync_player_relations();
    }

    /// Sincroniza el campo `relation_with_player` con la tabla `relations` respecto al jugador actual.
    pub(super) fn sync_player_relations(&mut self) {
        let player_id = self.state.player_party_id.clone();
        let player_rels = self
            .state
            .parties
            .iter()
            .find(|p| p.id == player_id)
            .map(|p| p.relations.clone())
            .unwrap_or_default();
        for p in &mut self.state.parties {
            if p.id == player_id {
                p.is_player = true;
                p.relation_with_player = 1.0;
                p.in_coalition = true;
            } else {
                p.is_player = false;
                let rel = player_rels.get(&p.id).copied().unwrap_or(p.relation_with_player);
                p.relation_with_player = rel.clamp(-1.0, 1.0);
                p.relations.insert(player_id.clone(), p.relation_with_player);
            }
        }
    }

    /// Ajusta simétricamente la relación entre dos partidos [-1.0..1.0].
    pub(super) fn adjust_party_relation(&mut self, a_id: &str, b_id: &str, delta: f32) {
        if a_id == b_id || delta.abs() < 0.0001 {
            return;
        }
        if let Some(a) = self.state.parties.iter_mut().find(|p| p.id == a_id) {
            let cur = a.relations.get(b_id).copied().unwrap_or(0.0);
            a.relations.insert(b_id.to_string(), (cur + delta).clamp(-1.0, 1.0));
        }
        if let Some(b) = self.state.parties.iter_mut().find(|p| p.id == b_id) {
            let cur = b.relations.get(a_id).copied().unwrap_or(0.0);
            b.relations.insert(a_id.to_string(), (cur + delta).clamp(-1.0, 1.0));
        }
        self.sync_player_relations();
    }

    /// Mueve las relaciones entre `actor_id` y el resto de partidos según afinidad ideológica con un evento.
    pub(super) fn shift_relations_by_ideology_event(
        &mut self,
        actor_id: &str,
        event_ideo: &IdeologyVector,
        weight: f32,
    ) {
        let targets: Vec<(String, f32)> = self
            .state
            .parties
            .iter()
            .filter(|p| p.id != actor_id)
            .map(|p| {
                let aff = self.lua.ideology_affinity(&p.ideology, event_ideo);
                // aff > 0.55 mejora relación; aff < 0.45 la empeora.
                let delta = (aff - 0.50) * 2.0 * weight;
                (p.id.clone(), delta)
            })
            .collect();
        for (tid, delta) in targets {
            self.adjust_party_relation(actor_id, &tid, delta);
        }
    }

    /// Devuelve la relación actual entre dos partidos [-1.0..1.0].
    pub(super) fn relation_between(&self, a_id: &str, b_id: &str) -> f32 {
        if a_id == b_id {
            return 1.0;
        }
        self.state
            .parties
            .iter()
            .find(|p| p.id == a_id)
            .and_then(|p| p.relations.get(b_id).copied())
            .unwrap_or_else(|| {
                let pa = self.state.parties.iter().find(|p| p.id == a_id);
                let pb = self.state.parties.iter().find(|p| p.id == b_id);
                match (pa, pb) {
                    (Some(x), Some(y)) => compute_ideological_relation(x, y),
                    _ => 0.0,
                }
            })
    }

    /// Devuelve el listado detallado de relaciones diplomáticas/ideológicas de un partido.
    pub fn get_party_relations(&self, party_id: &str) -> Vec<PartyRelationInfo> {
        let Some(me) = self.state.parties.iter().find(|p| p.id == party_id) else {
            return Vec::new();
        };
        let mut out: Vec<PartyRelationInfo> = self
            .state
            .parties
            .iter()
            .filter(|p| p.id != party_id)
            .map(|other| {
                let rel = me
                    .relations
                    .get(&other.id)
                    .copied()
                    .unwrap_or_else(|| compute_ideological_relation(me, other));
                let aff = self.lua.ideology_affinity(&me.ideology, &other.ideology);
                PartyRelationInfo {
                    party_id: other.id.clone(),
                    name: other.name.clone(),
                    acronym: other.acronym.clone(),
                    color_hex: other.color_hex.clone(),
                    primary_ideology: other.primary_ideology.clone(),
                    secondary_ideology: other.secondary_ideology.clone(),
                    relation: rel,
                    affinity: aff,
                    tier: relation_tier(rel).to_string(),
                    in_coalition: other.in_coalition,
                }
            })
            .collect();
        out.sort_by(|a, b| b.relation.partial_cmp(&a.relation).unwrap_or(std::cmp::Ordering::Equal));
        out
    }

    pub fn select_existing_party(&mut self, party_id: &str) -> Result<(), String> {
        if !self.state.parties.iter().any(|p| p.id == party_id) {
            return Err(format!("No existe el partido {party_id}"));
        }
        self.state.player_party_id = party_id.to_string();
        for p in &mut self.state.parties {
            p.in_coalition = p.id == party_id;
        }
        self.recompute_all_party_relations(true);
        Ok(())
    }

    /// Devuelve la lista de miembros disponibles de un partido (líder + legisladores).
    pub fn party_members(&self, party_id: &str) -> Vec<Politician> {
        let mut out = Vec::new();
        if let Some(p) = self.state.parties.iter().find(|x| x.id == party_id) {
            out.push(p.leader.clone());
            if let Some(sec) = &p.secretary {
                if sec.id != p.leader.id {
                    out.push(sec.clone());
                }
            }
        }
        for leg in &self.state.legislators {
            if leg.party_id == party_id && !out.iter().any(|x| x.id == leg.id) {
                out.push(leg.clone());
            }
        }
        out
    }

    /// Selecciona un partido existente y promueve a un miembro de ese mismo partido como Secretario General.
    pub fn select_party_with_existing_member(
        &mut self,
        party_id: &str,
        member_id: u64,
    ) -> Result<(), String> {
        let member_opt = self
            .party_members(party_id)
            .into_iter()
            .find(|m| m.id == member_id);
        let mut chosen = member_opt.ok_or_else(|| "Persona no encontrada en ese partido.".to_string())?;
        chosen.role = "Secretario General".to_string();
        if let Some(p) = self.state.parties.iter_mut().find(|p| p.id == party_id) {
            p.secretary = Some(chosen.clone());
        }
        self.select_existing_party(party_id)?;
        self.push_news(
            "Partidos",
            format!("{} asume la Secretaría General", chosen.full_name),
            format!("Profesión: {} · Salario mensual: ${:.0}.", chosen.occupation, chosen.monthly_salary),
        );
        Ok(())
    }

    /// Selecciona un partido existente, crea una persona personalizada y la designa como Secretario General.
    pub fn select_party_with_custom_secretary(
        &mut self,
        party_id: &str,
        spec: CustomPersonSpec,
    ) -> Result<Politician, String> {
        let party_color = self
            .state
            .parties
            .iter()
            .find(|p| p.id == party_id)
            .map(|p| p.color_hex.clone())
            .ok_or_else(|| format!("No existe el partido {party_id}"))?;
        let home_state = self
            .state
            .states
            .first()
            .map(|s| s.id.clone())
            .unwrap_or_else(|| "NAT".to_string());
        let person = build_custom_politician(
            alloc_id(&mut self.state.next_id),
            party_id,
            &home_state,
            &party_color,
            "Secretario General",
            &spec,
        )?;
        if let Some(p) = self.state.parties.iter_mut().find(|p| p.id == party_id) {
            p.secretary = Some(person.clone());
        }
        self.state.legislators.push(person.clone());
        self.select_existing_party(party_id)?;
        self.push_news(
            "Partidos",
            format!("{} es nombrado Secretario General", person.full_name),
            format!("{} ({} años) · Sueldo ${:.0}/mes.", person.occupation, person.age, person.monthly_salary),
        );
        Ok(person)
    }

    /// Actualiza las 1 o 2 ideologías declaradas de un partido y recalcula su vector de 5 ejes.
    pub fn update_party_ideologies(
        &mut self,
        party_id: &str,
        primary: &str,
        secondary: Option<&str>,
    ) -> Result<(), String> {
        let clean_primary = find_ideology_preset(primary).id;
        let clean_secondary = normalize_secondary_ideology(&clean_primary, secondary);
        let new_vec = combine_ideologies(&clean_primary, clean_secondary.as_deref());
        let p = self
            .state
            .parties
            .iter_mut()
            .find(|x| x.id == party_id)
            .ok_or_else(|| "Partido no encontrado.".to_string())?;
        p.primary_ideology = clean_primary;
        p.secondary_ideology = clean_secondary;
        p.ideology = new_vec;
        self.recompute_all_party_relations(false);
        Ok(())
    }

    /// Funda un nuevo partido político personalizado desde cero para el jugador.
    pub fn found_custom_party(
        &mut self,
        name: &str,
        acronym: &str,
        color_hex: &str,
        mut ideology: IdeologyVector,
        leader_seed: u64,
        leader_name_override: Option<&str>,
    ) -> Result<String, String> {
        ideology.clamp_all();
        let (gen_name, gender) = generate_person_name(leader_seed, &self.state.country.id);
        let full_name = leader_name_override
            .map(str::trim)
            .filter(|s| s.len() >= 3)
            .unwrap_or(&gen_name)
            .to_string();
        let g_str = match gender {
            GenderPresentation::Feminine => "Feminine",
            GenderPresentation::Masculine => "Masculine",
            GenderPresentation::Neutral => "Neutral",
        };
        self.found_custom_party_v2(CustomPartySpec {
            name: name.to_string(),
            acronym: acronym.to_string(),
            color_hex: color_hex.to_string(),
            primary_ideology: "centrismo".to_string(),
            secondary_ideology: None,
            ideology_override: Some(ideology),
            leader: CustomPersonSpec {
                full_name,
                age: 34 + (leader_seed % 26) as u8,
                gender: g_str.to_string(),
                occupation: "Dirigente Político".to_string(),
                monthly_salary: 65_000.0,
                ideology_primary: "centrismo".to_string(),
                ideology_secondary: None,
                seed: leader_seed,
            },
        })
    }

    /// Funda un partido personalizado completo con 1 o 2 ideologías y Secretario General editable.
    pub fn found_custom_party_v2(&mut self, spec: CustomPartySpec) -> Result<String, String> {
        let clean_name = spec.name.trim();
        let clean_acronym = spec.acronym.trim().to_uppercase();
        if clean_name.len() < 3 {
            return Err("El nombre del partido debe tener al menos 3 caracteres.".to_string());
        }
        if clean_acronym.len() < 2 || clean_acronym.len() > 6 {
            return Err("Las siglas deben tener entre 2 y 6 caracteres.".to_string());
        }
        let primary_id = find_ideology_preset(&spec.primary_ideology).id;
        let secondary_id = normalize_secondary_ideology(&primary_id, spec.secondary_ideology.as_deref());
        let mut ideology = spec
            .ideology_override
            .unwrap_or_else(|| combine_ideologies(&primary_id, secondary_id.as_deref()));
        ideology.clamp_all();

        let pid = format!("CUSTOM_{}", alloc_id(&mut self.state.next_id));
        let home_state = self
            .state
            .states
            .first()
            .map(|s| s.id.clone())
            .unwrap_or_else(|| "NAT".to_string());
        let leader_seed = spec.leader.seed.max(1);
        let leader = build_custom_politician(
            alloc_id(&mut self.state.next_id),
            &pid,
            &home_state,
            spec.color_hex.trim(),
            "Secretario General",
            &spec.leader,
        )?;

        let mut state_support = HashMap::new();
        for st in &self.state.states {
            let res = self.lua.state_resonance(&ideology, st.econ_bias, st.social_bias, st.urbanization);
            state_support.insert(st.id.clone(), (8.5 * res).clamp(3.0, 15.0));
        }

        for p in &mut self.state.parties {
            p.is_player = false;
            p.in_coalition = false;
        }

        let party = PoliticalParty {
            id: pid.clone(),
            name: clean_name.to_string(),
            acronym: clean_acronym,
            color_hex: spec.color_hex.trim().to_string(),
            primary_ideology: primary_id,
            secondary_ideology: secondary_id,
            ideology,
            is_player: true,
            is_custom: true,
            funds: 2_800_000.0,
            monthly_income: 420_000.0,
            momentum: 0.35,
            national_support: 0.0,
            lower_seats: 0,
            upper_seats: 0,
            leader: leader.clone(),
            secretary: Some(leader),
            state_support,
            support_history: Vec::new(),
            relation_with_player: 1.0,
            relations: HashMap::new(),
            in_coalition: true,
        };

        self.state.parties.push(party);
        self.state.player_party_id = pid.clone();
        self.recompute_all_party_relations(true);
        normalize_state_support(&mut self.state.parties, &mut self.state.states);
        recompute_national_support(&mut self.state.parties, &self.state.states);
        if !self.state.parliament_dissolved {
            recompute_parliament_seats(&mut self.state);
        }

        if let Some(p) = self.state.parties.iter_mut().find(|p| p.id == pid) {
            p.support_history.push(p.national_support);
        }
        let mut rng = DetRng::new(self.state.seed ^ leader_seed);
        rebuild_legislators_sample(&mut self.state, &mut rng);

        self.push_news(
            "Partidos",
            format!("Se funda {clean_name} en {}", self.state.country.name),
            "Nueva fuerza política entra en la disputa parlamentaria.".to_string(),
        );
        Ok(pid)
    }
}
