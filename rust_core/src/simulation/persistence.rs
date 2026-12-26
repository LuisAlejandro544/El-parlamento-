//! Serialización y deserialización JSON del estado completo de la simulación.
//!
//! Propósito y lógica:
//! - Guarda y restaura `GameState` asegurando que partidas previas sin matriz de
//!   relaciones reciban valores iniciales consistentes.

use super::PoliticalSimulation;
use crate::lua_bridge::LuaRulesEngine;
use crate::models::GameState;

impl PoliticalSimulation {
    pub fn save_to_json(&self) -> Result<String, String> {
        serde_json::to_string(&self.state)
            .map_err(|e| format!("Error al serializar partida: {e}"))
    }

    pub fn load_from_json(json: &str) -> Result<Self, String> {
        let state: GameState = serde_json::from_str(json)
            .map_err(|e| format!("Error al cargar partida guardada: {e}"))?;
        let lua = LuaRulesEngine::new()?;
        let missing_rels = state.parties.iter().any(|p| p.relations.is_empty());
        let mut sim = Self { state, lua, day_accumulator: 0.0 };
        if missing_rels {
            sim.recompute_all_party_relations(true);
        } else {
            sim.sync_player_relations();
        }
        Ok(sim)
    }
}
