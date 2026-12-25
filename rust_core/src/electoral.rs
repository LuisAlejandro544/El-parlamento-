//! Cálculo electoral, asignación de escaños (D'Hondt y sistema mixto) y liderazgo estatal.
//!
//! Propósito y lógica:
//! - Convierte porcentajes de apoyo por estado/provincia en votos reales y escaños de
//!   Cámara Baja y Senado según las reglas de México, Argentina y Colombia.
//! - Recalcula el apoyo nacional ponderado por población votante registrada (`registered_voters_k`).
//! - Garantiza que la suma de porcentajes de apoyo por estado siempre equivalga al 100%.

use crate::models::{GameState, PoliticalParty, StateRegion};
use std::collections::HashMap;

/// Normaliza el apoyo porcentual de todos los partidos en cada estado para sumar exactamente 100%.
pub fn normalize_state_support(parties: &mut [PoliticalParty], states: &mut [StateRegion]) {
    for st in states.iter_mut() {
        let mut total = 0.0_f32;
        for p in parties.iter_mut() {
            let v = p.state_support.entry(st.id.clone()).or_insert(5.0);
            *v = (*v).max(0.2);
            total += *v;
        }
        if total <= 0.001 {
            let even = 100.0 / (parties.len().max(1) as f32);
            for p in parties.iter_mut() {
                p.state_support.insert(st.id.clone(), even);
            }
            total = 100.0;
        }
        let mut best_id = String::new();
        let mut best_val = -1.0_f32;
        for p in parties.iter_mut() {
            if let Some(val) = p.state_support.get_mut(&st.id) {
                *val = (*val / total) * 100.0;
                if *val > best_val {
                    best_val = *val;
                    best_id = p.id.clone();
                }
            }
        }
        st.leading_party_id = best_id;
    }
}

/// Recalcula el apoyo nacional ponderado por padrón electoral de cada estado.
pub fn recompute_national_support(parties: &mut [PoliticalParty], states: &[StateRegion]) {
    let total_voters: f64 = states.iter().map(|s| s.registered_voters_k as f64).sum();
    if total_voters <= 0.0 {
        return;
    }
    for p in parties.iter_mut() {
        let mut weighted_sum = 0.0_f64;
        for st in states {
            let s = *p.state_support.get(&st.id).unwrap_or(&0.0) as f64;
            weighted_sum += s * (st.registered_voters_k as f64);
        }
        p.national_support = (weighted_sum / total_voters) as f32;
    }
}

/// Método D'Hondt para repartir `seats` entre partidos según sus votos.
pub fn allocate_dhondt(votes: &HashMap<String, f64>, seats: u32, threshold_pct: f64) -> HashMap<String, u32> {
    let mut allocated: HashMap<String, u32> = votes.keys().map(|k| (k.clone(), 0)).collect();
    let total_votes: f64 = votes.values().sum();
    if total_votes <= 0.0 || seats == 0 {
        return allocated;
    }

    let eligible: Vec<(&String, f64)> = votes
        .iter()
        .filter(|(_, v)| (**v / total_votes) * 100.0 >= threshold_pct)
        .map(|(k, v)| (k, *v))
        .collect();

    if eligible.is_empty() {
        return allocated;
    }

    for _ in 0..seats {
        let mut best_party: Option<&String> = None;
        let mut best_quotient = -1.0_f64;
        for (party_id, v) in &eligible {
            let current = *allocated.get(*party_id).unwrap_or(&0) as f64;
            let q = *v / (current + 1.0);
            if q > best_quotient {
                best_quotient = q;
                best_party = Some(*party_id);
            }
        }
        if let Some(winner) = best_party {
            *allocated.entry(winner.clone()).or_insert(0) += 1;
        }
    }
    allocated
}

/// Calcula los escaños de Cámara Baja y Senado proyectados según las encuestas actuales.
pub fn recompute_parliament_seats(state: &mut GameState) {
    let mut lower_totals: HashMap<String, u32> = state.parties.iter().map(|p| (p.id.clone(), 0)).collect();
    let mut upper_totals: HashMap<String, u32> = state.parties.iter().map(|p| (p.id.clone(), 0)).collect();

    // Cámara Baja: asignación estatal/provincial por D'Hondt o mixta
    for st in &state.states {
        let mut state_votes: HashMap<String, f64> = HashMap::new();
        let turnout = st.turnout_rate as f64;
        for p in &state.parties {
            let pct = *p.state_support.get(&st.id).unwrap_or(&0.0) as f64;
            state_votes.insert(p.id.clone(), (pct / 100.0) * (st.registered_voters_k as f64) * turnout);
        }
        let dist = allocate_dhondt(&state_votes, st.lower_seats, 3.0);
        for (pid, s) in dist {
            *lower_totals.entry(pid).or_insert(0) += s;
        }
    }

    // Ajuste final para que la suma coincida exactamente con lower_house_seats del país
    let allocated_lower: u32 = lower_totals.values().sum();
    if allocated_lower < state.country.lower_house_seats {
        let rem = state.country.lower_house_seats - allocated_lower;
        let nat_votes: HashMap<String, f64> = state
            .parties
            .iter()
            .map(|p| (p.id.clone(), p.national_support as f64))
            .collect();
        let extra = allocate_dhondt(&nat_votes, rem, 3.0);
        for (pid, s) in extra {
            *lower_totals.entry(pid).or_insert(0) += s;
        }
    }

    // Senado: Colombia usa circunscripción nacional única; México y Argentina son por estado/provincia.
    if state.country.id == "COL" {
        let nat_votes: HashMap<String, f64> = state
            .parties
            .iter()
            .map(|p| (p.id.clone(), p.national_support as f64))
            .collect();
        upper_totals = allocate_dhondt(&nat_votes, state.country.upper_house_seats, 3.0);
    } else {
        for st in &state.states {
            let mut ranked: Vec<(&String, f32)> = state
                .parties
                .iter()
                .map(|p| (&p.id, *p.state_support.get(&st.id).unwrap_or(&0.0)))
                .collect();
            ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
            if let Some((first, _)) = ranked.first() {
                *upper_totals.entry((*first).clone()).or_insert(0) += 2;
            }
            if let Some((second, _)) = ranked.get(1) {
                *upper_totals.entry((*second).clone()).or_insert(0) += 1;
            }
        }
        let allocated_upper: u32 = upper_totals.values().sum();
        if allocated_upper < state.country.upper_house_seats {
            let rem = state.country.upper_house_seats - allocated_upper;
            let nat_votes: HashMap<String, f64> = state
                .parties
                .iter()
                .map(|p| (p.id.clone(), p.national_support as f64))
                .collect();
            let extra = allocate_dhondt(&nat_votes, rem, 3.0);
            for (pid, s) in extra {
                *upper_totals.entry(pid).or_insert(0) += s;
            }
        }
    }

    for p in &mut state.parties {
        p.lower_seats = *lower_totals.get(&p.id).unwrap_or(&0);
        p.upper_seats = *upper_totals.get(&p.id).unwrap_or(&0);
    }
}

/// Ordena los resultados porcentuales nacionales para elección presidencial o balotaje.
pub fn ranked_national_results(parties: &[PoliticalParty]) -> Vec<(String, f32)> {
    let mut res: Vec<(String, f32)> = parties
        .iter()
        .map(|p| (p.id.clone(), p.national_support))
        .collect();
    res.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
    res
}
