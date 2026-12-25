//! Puente seguro entre Rust 1.101.0 y Lua 5.5.1 (`mlua 0.12.3` con feature `vendored`).
//!
//! Propósito y lógica:
//! - Inicializa un entorno Lua 5.5.1 aislado (sin acceso a `io`, `os.execute` ni `package.loadlib`).
//! - Carga los 4 módulos de reglas políticas (`ideologies.lua`, `law_effects.lua`,
//!   `ai_strategy.lua`, `events.lua`) embebidos por defecto desde `godot_project/lua_scripts/`
//!   y permite recargarlos en caliente si existen archivos modificados en disco.
//! - Expone funciones tipadas de Rust para evaluar afinidad ideológica, impacto de leyes,
//!   decisiones de voto de la IA, puntuación de campañas y eventos en tiempo real.

use crate::models::{IdeologyVector, LawClause};
use mlua::{Lua, StdLib, Table, Value};
use std::path::Path;

const DEFAULT_IDEOLOGIES_LUA: &str = include_str!("../../godot_project/lua_scripts/ideologies.lua");
const DEFAULT_LAW_EFFECTS_LUA: &str = include_str!("../../godot_project/lua_scripts/law_effects.lua");
const DEFAULT_AI_STRATEGY_LUA: &str = include_str!("../../godot_project/lua_scripts/ai_strategy.lua");
const DEFAULT_EVENTS_LUA: &str = include_str!("../../godot_project/lua_scripts/events.lua");

#[derive(Debug, Clone)]
pub struct LawEvaluationResult {
    pub fiscal_impact_gdp_pct: f32,
    pub growth_impact: f32,
    pub equality_impact: f32,
    pub env_impact: f32,
    pub approval_impact: f32,
    pub ideology: IdeologyVector,
}

#[derive(Debug, Clone)]
pub struct RandomEventData {
    pub category: String,
    pub headline: String,
    pub impact_summary: String,
    pub inflation: f32,
    pub gdp_growth: f32,
    pub approval: f32,
    pub equality: f32,
    pub environment: f32,
}

/// Motor Lua 5.5.1 administrado por Rust.
pub struct LuaRulesEngine {
    lua: Lua,
    version_string: String,
}

impl LuaRulesEngine {
    /// Crea la VM Lua 5.5.1 en modo sandbox seguro y carga los scripts embebidos.
    pub fn new() -> Result<Self, String> {
        // Solo bibliotecas seguras (math, string, table, utf8) — sin acceso a red/archivos/shell.
        let libs = StdLib::TABLE | StdLib::STRING | StdLib::MATH | StdLib::UTF8;
        let lua = Lua::new_with(libs, mlua::LuaOptions::default())
            .map_err(|e| format!("No se pudo iniciar Lua 5.5.1: {e}"))?;

        let version_string: String = lua
            .globals()
            .get::<String>("_VERSION")
            .unwrap_or_else(|_| "Lua 5.5".to_string());

        let engine = Self { lua, version_string };
        engine.load_sources(
            DEFAULT_IDEOLOGIES_LUA,
            DEFAULT_LAW_EFFECTS_LUA,
            DEFAULT_AI_STRATEGY_LUA,
            DEFAULT_EVENTS_LUA,
        )?;
        Ok(engine)
    }

    pub fn version(&self) -> &str {
        &self.version_string
    }

    /// Recarga los 4 módulos Lua desde un directorio externo si existen.
    pub fn reload_from_dir(&self, dir: &Path) -> Result<usize, String> {
        let read_or = |name: &str, fallback: &str| -> (String, bool) {
            let p = dir.join(name);
            if p.is_file() {
                if let Ok(content) = std::fs::read_to_string(&p) {
                    return (content, true);
                }
            }
            (fallback.to_string(), false)
        };
        let (ideo, c1) = read_or("ideologies.lua", DEFAULT_IDEOLOGIES_LUA);
        let (laws, c2) = read_or("law_effects.lua", DEFAULT_LAW_EFFECTS_LUA);
        let (ai, c3) = read_or("ai_strategy.lua", DEFAULT_AI_STRATEGY_LUA);
        let (ev, c4) = read_or("events.lua", DEFAULT_EVENTS_LUA);
        self.load_sources(&ideo, &laws, &ai, &ev)?;
        Ok([c1, c2, c3, c4].into_iter().filter(|x| *x).count())
    }

    fn load_sources(&self, ideo: &str, laws: &str, ai: &str, events: &str) -> Result<(), String> {
        let globals = self.lua.globals();
        let mod_ideo: Table = self
            .lua
            .load(ideo)
            .set_name("ideologies.lua")
            .eval()
            .map_err(|e| format!("Error cargando ideologies.lua: {e}"))?;
        let mod_laws: Table = self
            .lua
            .load(laws)
            .set_name("law_effects.lua")
            .eval()
            .map_err(|e| format!("Error cargando law_effects.lua: {e}"))?;
        let mod_ai: Table = self
            .lua
            .load(ai)
            .set_name("ai_strategy.lua")
            .eval()
            .map_err(|e| format!("Error cargando ai_strategy.lua: {e}"))?;
        let mod_events: Table = self
            .lua
            .load(events)
            .set_name("events.lua")
            .eval()
            .map_err(|e| format!("Error cargando events.lua: {e}"))?;

        globals.set("Ideologies", mod_ideo).map_err(|e| e.to_string())?;
        globals.set("LawEffects", mod_laws).map_err(|e| e.to_string())?;
        globals.set("AiStrategy", mod_ai).map_err(|e| e.to_string())?;
        globals.set("EventsPool", mod_events).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn to_lua_ideology(&self, v: &IdeologyVector) -> Result<Table, String> {
        let t = self.lua.create_table().map_err(|e| e.to_string())?;
        t.set("economic", v.economic).map_err(|e| e.to_string())?;
        t.set("social", v.social).map_err(|e| e.to_string())?;
        t.set("institutional", v.institutional).map_err(|e| e.to_string())?;
        t.set("environmental", v.environmental).map_err(|e| e.to_string())?;
        t.set("trade", v.trade).map_err(|e| e.to_string())?;
        Ok(t)
    }

    /// Calcula afinidad ideológica (0.0..1.0) ejecutando `Ideologies.affinity` en Lua 5.5.
    pub fn ideology_affinity(&self, a: &IdeologyVector, b: &IdeologyVector) -> f32 {
        let result: Result<f32, String> = (|| {
            let mod_t: Table = self.lua.globals().get("Ideologies").map_err(|e| e.to_string())?;
            let func: mlua::Function = mod_t.get("affinity").map_err(|e| e.to_string())?;
            let ta = self.to_lua_ideology(a)?;
            let tb = self.to_lua_ideology(b)?;
            func.call::<f32>((ta, tb)).map_err(|e| e.to_string())
        })();
        result.unwrap_or_else(|_| 1.0 - a.distance(b))
    }

    /// Calcula afinidad entre un partido y un estado usando `Ideologies.state_resonance`.
    pub fn state_resonance(
        &self,
        party: &IdeologyVector,
        econ_bias: f32,
        social_bias: f32,
        urbanization: f32,
    ) -> f32 {
        let result: Result<f32, String> = (|| {
            let mod_t: Table = self.lua.globals().get("Ideologies").map_err(|e| e.to_string())?;
            let func: mlua::Function = mod_t.get("state_resonance").map_err(|e| e.to_string())?;
            let tp = self.to_lua_ideology(party)?;
            func.call::<f32>((tp, econ_bias, social_bias, urbanization))
                .map_err(|e| e.to_string())
        })();
        result.unwrap_or(1.0)
    }

    /// Evalúa una ley/reforma usando `LawEffects.evaluate_law` en Lua 5.5.
    pub fn evaluate_law(&self, category: &str, clauses: &[LawClause]) -> LawEvaluationResult {
        let result: Result<LawEvaluationResult, String> = (|| {
            let mod_t: Table = self.lua.globals().get("LawEffects").map_err(|e| e.to_string())?;
            let func: mlua::Function = mod_t.get("evaluate_law").map_err(|e| e.to_string())?;
            let c_table = self.lua.create_table().map_err(|e| e.to_string())?;
            for c in clauses {
                c_table.set(c.key.as_str(), c.value).map_err(|e| e.to_string())?;
            }
            let out: Table = func.call((category, c_table)).map_err(|e| e.to_string())?;
            Ok(LawEvaluationResult {
                fiscal_impact_gdp_pct: out.get("fiscal_impact_gdp_pct").unwrap_or(0.0),
                growth_impact: out.get("growth_impact").unwrap_or(0.0),
                equality_impact: out.get("equality_impact").unwrap_or(0.0),
                env_impact: out.get("env_impact").unwrap_or(0.0),
                approval_impact: out.get("approval_impact").unwrap_or(0.0),
                ideology: IdeologyVector {
                    economic: out.get("ideology_economic").unwrap_or(0.0),
                    social: out.get("ideology_social").unwrap_or(0.0),
                    institutional: out.get("ideology_institutional").unwrap_or(0.0),
                    environmental: out.get("ideology_environmental").unwrap_or(0.0),
                    trade: out.get("ideology_trade").unwrap_or(0.0),
                },
            })
        })();
        result.unwrap_or(LawEvaluationResult {
            fiscal_impact_gdp_pct: 0.0,
            growth_impact: 0.0,
            equality_impact: 0.0,
            env_impact: 0.0,
            approval_impact: 0.0,
            ideology: IdeologyVector {
                economic: 0.0,
                social: 0.0,
                institutional: 0.0,
                environmental: 0.0,
                trade: 0.0,
            },
        })
    }

    /// Decide el voto de un legislador en el parlamento usando `AiStrategy.decide_vote`.
    #[allow(clippy::too_many_arguments)]
    pub fn decide_vote(
        &self,
        affinity: f32,
        loyalty: f32,
        party_relation: f32,
        is_same_party: bool,
        is_coalition: bool,
        bill_approval: f32,
        days_to_election: i64,
        noise: f32,
    ) -> (String, String) {
        let result: Result<(String, String), String> = (|| {
            let mod_t: Table = self.lua.globals().get("AiStrategy").map_err(|e| e.to_string())?;
            let func: mlua::Function = mod_t.get("decide_vote").map_err(|e| e.to_string())?;
            let (choice, reason): (String, String) = func
                .call((
                    affinity,
                    loyalty,
                    party_relation,
                    is_same_party,
                    is_coalition,
                    bill_approval,
                    days_to_election,
                    noise,
                ))
                .map_err(|e| e.to_string())?;
            Ok((choice, reason))
        })();
        result.unwrap_or_else(|_| {
            if is_same_party || affinity >= 0.58 {
                ("yes".to_string(), "Afinidad ideológica".to_string())
            } else {
                ("no".to_string(), "Diferencia programática".to_string())
            }
        })
    }

    /// Evalúa la prioridad estratégica de un estado para campañas CPU.
    pub fn campaign_state_score(
        &self,
        my_support: f32,
        leader_support: f32,
        voters_k: u32,
        fatigue: f32,
    ) -> f32 {
        let result: Result<f32, String> = (|| {
            let mod_t: Table = self.lua.globals().get("AiStrategy").map_err(|e| e.to_string())?;
            let func: mlua::Function = mod_t.get("campaign_state_score").map_err(|e| e.to_string())?;
            func.call::<f32>((my_support, leader_support, voters_k, fatigue))
                .map_err(|e| e.to_string())
        })();
        result.unwrap_or(0.5)
    }

    /// Obtiene un evento coyuntural desde `EventsPool.pick_event`.
    pub fn pick_event(&self, seed_index: u64) -> Option<RandomEventData> {
        let mod_t: Table = self.lua.globals().get("EventsPool").ok()?;
        let func: mlua::Function = mod_t.get("pick_event").ok()?;
        let idx = ((seed_index % 1000) + 1) as i64;
        let val: Value = func.call(idx).ok()?;
        let table = match val {
            Value::Table(t) => t,
            _ => return None,
        };
        Some(RandomEventData {
            category: table.get("category").unwrap_or_default(),
            headline: table.get("headline").unwrap_or_default(),
            impact_summary: table.get("impact_summary").unwrap_or_default(),
            inflation: table.get("inflation").unwrap_or(0.0),
            gdp_growth: table.get("gdp_growth").unwrap_or(0.0),
            approval: table.get("approval").unwrap_or(0.0),
            equality: table.get("equality").unwrap_or(0.0),
            environment: table.get("environment").unwrap_or(0.0),
        })
    }
}
