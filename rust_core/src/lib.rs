//! Punto de entrada de la biblioteca Rust 1.101.0 + Lua 5.5.1 para Godot 4.8 (GDExtension).
//!
//! Propósito y lógica:
//! - Expone la clase `PoliticalEngine` (heredando de `Node`) a GDScript.
//! - Mantiene la simulación protegida con `Arc<Mutex<...>>` para evitar bloquear la UI
//!   principal de Godot en teléfonos de gama media o baja (32 bits y 64 bits).
//! - Todos los intercambios complejos se transfieren como JSON compacto y las imágenes de
//!   personas se devuelven directamente como cadenas SVG XML válidas.

pub mod electoral;
pub mod lua_bridge;
pub mod models;
pub mod name_gen;
pub mod simulation;
pub mod svg_portrait;

#[cfg(test)]
mod tests;

#[cfg(feature = "godot_bridge")]
mod gd_bridge {
    use crate::models::{CampaignKind, GenderPresentation, IdeologyVector, LawClause};
    use crate::name_gen::generate_person_name;
    use crate::simulation::PoliticalSimulation;
    use crate::svg_portrait::build_portrait_svg;
    use godot::classes::{INode, Node};
    use godot::prelude::*;
    use std::sync::{Arc, Mutex};

    struct PulsoCivicoExtension;

    #[gdextension]
    unsafe impl ExtensionLibrary for PulsoCivicoExtension {}

    /// Nodo nativo en Rust que administra toda la lógica política y Lua 5.5.1.
    #[derive(GodotClass)]
    #[class(base = Node)]
    pub struct PoliticalEngine {
        base: Base<Node>,
        sim: Arc<Mutex<Option<PoliticalSimulation>>>,
        last_summary_json: String,
    }

    #[godot_api]
    impl INode for PoliticalEngine {
        fn init(base: Base<Node>) -> Self {
            Self {
                base,
                sim: Arc::new(Mutex::new(None)),
                last_summary_json: "{}".to_string(),
            }
        }

        fn process(&mut self, delta: f64) {
            let mut changed = false;
            let mut summary_json = None;
            if let Ok(mut guard) = self.sim.try_lock() {
                if let Some(sim) = guard.as_mut() {
                    if sim.tick(delta as f32) {
                        changed = true;
                        summary_json = serde_json::to_string(&sim.summary()).ok();
                    }
                }
            }
            if changed {
                if let Some(s) = summary_json {
                    self.last_summary_json = s;
                }
                self.base_mut().emit_signal("day_advanced", &[]);
            }
        }
    }

    #[godot_api]
    impl PoliticalEngine {
        #[signal]
        fn day_advanced();

        #[func]
        fn get_engine_info(&self) -> GString {
            GString::from("Rust 1.101.0 + Lua 5.5.1 (mlua 0.12.3 vendored) + gdext 0.5.6 (Godot 4.8)")
        }

        /// Inicia una nueva partida en MEX, ARG o COL usando el JSON simplificado del mapa.
        #[func]
        fn start_country(&mut self, country_id: GString, country_json: GString, seed: i64) -> bool {
            let cid = country_id.to_string();
            let raw = country_json.to_string();
            let s = seed.max(1) as u64;
            match PoliticalSimulation::new_country(&cid, &raw, s) {
                Ok(sim) => {
                    self.last_summary_json =
                        serde_json::to_string(&sim.summary()).unwrap_or_else(|_| "{}".to_string());
                    if let Ok(mut guard) = self.sim.lock() {
                        *guard = Some(sim);
                    }
                    true
                }
                Err(err) => {
                    godot_error!("Error iniciando país {}: {}", cid, err);
                    false
                }
            }
        }

        #[func]
        fn select_party(&mut self, party_id: GString) -> bool {
            let mut ok = false;
            if let Ok(mut guard) = self.sim.lock() {
                if let Some(sim) = guard.as_mut() {
                    ok = sim.select_existing_party(&party_id.to_string()).is_ok();
                    if ok {
                        self.last_summary_json =
                            serde_json::to_string(&sim.summary()).unwrap_or_default();
                    }
                }
            }
            ok
        }

        /// Funda un nuevo partido desde cero con ideología personalizada y líder procedural.
        #[func]
        #[allow(clippy::too_many_arguments)]
        fn found_custom_party(
            &mut self,
            name: GString,
            acronym: GString,
            color_hex: GString,
            economic: f32,
            social: f32,
            institutional: f32,
            environmental: f32,
            trade: f32,
            leader_seed: i64,
            leader_name: GString,
        ) -> GString {
            let ideo = IdeologyVector { economic, social, institutional, environmental, trade };
            let override_name = leader_name.to_string();
            let name_opt = if override_name.trim().is_empty() {
                None
            } else {
                Some(override_name.as_str())
            };
            if let Ok(mut guard) = self.sim.lock() {
                if let Some(sim) = guard.as_mut() {
                    match sim.found_custom_party(
                        &name.to_string(),
                        &acronym.to_string(),
                        &color_hex.to_string(),
                        ideo,
                        leader_seed.max(1) as u64,
                        name_opt,
                    ) {
                        Ok(pid) => {
                            self.last_summary_json =
                                serde_json::to_string(&sim.summary()).unwrap_or_default();
                            return GString::from(&pid);
                        }
                        Err(err) => {
                            return GString::from(&format!("ERR:{err}"));
                        }
                    }
                }
            }
            GString::from("ERR:Sin simulación activa")
        }

        #[func]
        fn set_time_control(&self, paused: bool, speed: f32) {
            if let Ok(mut guard) = self.sim.lock() {
                if let Some(sim) = guard.as_mut() {
                    sim.set_time_control(paused, speed);
                }
            }
        }

        #[func]
        fn get_summary_json(&self) -> GString {
            if let Ok(guard) = self.sim.try_lock() {
                if let Some(sim) = guard.as_ref() {
                    if let Ok(s) = serde_json::to_string(&sim.summary()) {
                        return GString::from(&s);
                    }
                }
            }
            GString::from(&self.last_summary_json)
        }

        #[func]
        fn get_full_state_json(&self) -> GString {
            if let Ok(guard) = self.sim.lock() {
                if let Some(sim) = guard.as_ref() {
                    if let Ok(s) = sim.save_to_json() {
                        return GString::from(&s);
                    }
                }
            }
            GString::from("{}")
        }

        #[func]
        fn load_state_json(&mut self, json: GString) -> bool {
            match PoliticalSimulation::load_from_json(&json.to_string()) {
                Ok(sim) => {
                    self.last_summary_json =
                        serde_json::to_string(&sim.summary()).unwrap_or_default();
                    if let Ok(mut guard) = self.sim.lock() {
                        *guard = Some(sim);
                    }
                    true
                }
                Err(err) => {
                    godot_error!("Error cargando partida: {}", err);
                    false
                }
            }
        }

        #[func]
        fn schedule_campaign(&self, state_id: GString, kind: GString, days_ahead: i64) -> GString {
            let ck = match kind.to_string().as_str() {
                "tv_spot" => CampaignKind::TvSpot,
                "door_to_door" => CampaignKind::DoorToDoor,
                "debate" => CampaignKind::PublicDebate,
                "tour" => CampaignKind::StateTour,
                _ => CampaignKind::Rally,
            };
            if let Ok(mut guard) = self.sim.lock() {
                if let Some(sim) = guard.as_mut() {
                    return match sim.schedule_campaign(&state_id.to_string(), ck, days_ahead.max(1) as u64) {
                        Ok(ev) => GString::from(&serde_json::to_string(&ev).unwrap_or_default()),
                        Err(e) => GString::from(&format!("ERR:{e}")),
                    };
                }
            }
            GString::from("ERR:Sin simulación")
        }

        #[func]
        fn deliver_speech(&self, topic: GString, tone: GString, target_state_id: GString) -> GString {
            let sid = target_state_id.to_string();
            let opt = if sid.trim().is_empty() { None } else { Some(sid.as_str()) };
            if let Ok(mut guard) = self.sim.lock() {
                if let Some(sim) = guard.as_mut() {
                    return match sim.deliver_speech(&topic.to_string(), &tone.to_string(), opt) {
                        Ok(msg) => GString::from(&msg),
                        Err(e) => GString::from(&format!("ERR:{e}")),
                    };
                }
            }
            GString::from("ERR:Sin simulación")
        }

        #[func]
        fn negotiate_coalition(&self, target_party_id: GString) -> GString {
            if let Ok(mut guard) = self.sim.lock() {
                if let Some(sim) = guard.as_mut() {
                    return match sim.negotiate_coalition(&target_party_id.to_string()) {
                        Ok(msg) => GString::from(&msg),
                        Err(e) => GString::from(&format!("ERR:{e}")),
                    };
                }
            }
            GString::from("ERR:Sin simulación")
        }

        #[func]
        fn preview_law_json(&self, category: GString, clauses_json: GString) -> GString {
            let clauses: Vec<LawClause> =
                serde_json::from_str(&clauses_json.to_string()).unwrap_or_default();
            if let Ok(guard) = self.sim.lock() {
                if let Some(sim) = guard.as_ref() {
                    let ev = sim.lua.evaluate_law(&category.to_string(), &clauses);
                    let out = serde_json::json!({
                        "fiscal_impact_gdp_pct": ev.fiscal_impact_gdp_pct,
                        "growth_impact": ev.growth_impact,
                        "equality_impact": ev.equality_impact,
                        "env_impact": ev.env_impact,
                        "approval_impact": ev.approval_impact,
                        "ideology": ev.ideology
                    });
                    return GString::from(&out.to_string());
                }
            }
            GString::from("{}")
        }

        #[func]
        fn submit_bill(
            &self,
            base_law_id: GString,
            title: GString,
            category: GString,
            summary: GString,
            clauses_json: GString,
            supermajority: bool,
        ) -> GString {
            let base_raw = base_law_id.to_string();
            let base_opt = if base_raw.trim().is_empty() { None } else { Some(base_raw) };
            let clauses: Vec<LawClause> = match serde_json::from_str(&clauses_json.to_string()) {
                Ok(c) => c,
                Err(e) => return GString::from(&format!("ERR:Cláusulas inválidas: {e}")),
            };
            if let Ok(mut guard) = self.sim.lock() {
                if let Some(sim) = guard.as_mut() {
                    return match sim.submit_bill(
                        base_opt,
                        &title.to_string(),
                        &category.to_string(),
                        &summary.to_string(),
                        clauses,
                        supermajority,
                    ) {
                        Ok(bill) => GString::from(&serde_json::to_string(&bill).unwrap_or_default()),
                        Err(e) => GString::from(&format!("ERR:{e}")),
                    };
                }
            }
            GString::from("ERR:Sin simulación")
        }

        #[func]
        fn force_advance_bill(&self, bill_id: GString) -> GString {
            if let Ok(mut guard) = self.sim.lock() {
                if let Some(sim) = guard.as_mut() {
                    return match sim.force_advance_bill(&bill_id.to_string()) {
                        Ok(b) => GString::from(&serde_json::to_string(&b).unwrap_or_default()),
                        Err(e) => GString::from(&format!("ERR:{e}")),
                    };
                }
            }
            GString::from("ERR:Sin simulación")
        }

        #[func]
        fn presidential_decision(&self, bill_id: GString, sign: bool) -> GString {
            if let Ok(mut guard) = self.sim.lock() {
                if let Some(sim) = guard.as_mut() {
                    return match sim.presidential_decision(&bill_id.to_string(), sign) {
                        Ok(msg) => GString::from(&msg),
                        Err(e) => GString::from(&format!("ERR:{e}")),
                    };
                }
            }
            GString::from("ERR:Sin simulación")
        }

        #[func]
        fn generate_portrait_svg(
            &self,
            seed: i64,
            gender_key: GString,
            age: i64,
            accent_hex: GString,
            size: i64,
        ) -> GString {
            let gender = match gender_key.to_string().as_str() {
                "Feminine" | "f" => GenderPresentation::Feminine,
                "Neutral" | "n" => GenderPresentation::Neutral,
                _ => GenderPresentation::Masculine,
            };
            let svg = build_portrait_svg(
                seed.max(1) as u64,
                gender,
                age.clamp(22, 85) as u8,
                &accent_hex.to_string(),
                size.clamp(64, 512) as u32,
            );
            GString::from(&svg)
        }

        #[func]
        fn generate_random_name(&self, seed: i64, country_id: GString) -> GString {
            let (name, gender) = generate_person_name(seed.max(1) as u64, &country_id.to_string());
            let g = match gender {
                GenderPresentation::Feminine => "Feminine",
                GenderPresentation::Masculine => "Masculine",
                GenderPresentation::Neutral => "Neutral",
            };
            GString::from(&format!("{name}|{g}"))
        }

        #[func]
        fn reload_lua_scripts(&self, dir_path: GString) -> i64 {
            if let Ok(guard) = self.sim.lock() {
                if let Some(sim) = guard.as_ref() {
                    if let Ok(count) = sim.reload_lua_dir(&dir_path.to_string()) {
                        return count as i64;
                    }
                }
            }
            0
        }
    }
}
