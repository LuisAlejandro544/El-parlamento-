//! Funciones FFI del ciclo de vida del motor, simulación política, partidos, leyes y Lua 5.5.1.
//!
//! Propósito y lógica:
//! - Expone la API C ABI (`pulso_engine_*`, `pulso_start_country`, `pulso_tick`, campañas,
//!   discursos, coaliciones, proyectos de ley, despacho presidencial y recarga Lua).
//! - Intercambia estructuras complejas en JSON compacto para estabilidad ABI 32/64 bits.

use super::{cstr_to_string, emit_log, string_to_c, sync_overlay_colors, PulsoEngine};
use crate::chamber_common::ChamberLogicState;
use crate::map_renderer::MapLogicState;
use crate::models::{CampaignKind, LawClause, LawType, VotingThreshold};
use crate::simulation::PoliticalSimulation;
use std::ffi::CString;
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

#[unsafe(no_mangle)]
pub extern "C" fn pulso_engine_create() -> *mut PulsoEngine {
    catch_unwind(|| {
        let engine = PulsoEngine {
            sim: None,
            last_summary_json: "{}".to_string(),
            cache_dir: None,
            map_logic: MapLogicState::new(),
            #[cfg(feature = "gles_renderer")]
            map_gl: None,
            #[cfg(feature = "vulkan_renderer")]
            map_vk: None,
            chamber_logic: ChamberLogicState::new(),
            #[cfg(feature = "gles_renderer")]
            chamber_gl: None,
            #[cfg(feature = "vulkan_renderer")]
            chamber_vk: None,
        };
        emit_log(1, "Rust", "Motor PulsoEngine creado (Rust 1.101 + Lua 5.5.1).");
        Box::into_raw(Box::new(engine))
    })
    .unwrap_or(ptr::null_mut())
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_set_cache_dir(
    ptr_engine: *mut PulsoEngine,
    cache_dir: *const c_char,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let raw = cstr_to_string(cache_dir);
        let trimmed = raw.trim();
        let engine = &mut *ptr_engine;
        if trimmed.is_empty() {
            engine.cache_dir = None;
        } else {
            engine.cache_dir = Some(std::path::PathBuf::from(trimmed));
        }
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_engine_destroy(ptr_engine: *mut PulsoEngine) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        #[allow(unused_mut)]
        let mut boxed = Box::from_raw(ptr_engine);
        #[cfg(feature = "gles_renderer")]
        if let Some(mut gl) = boxed.map_gl.take() {
            gl.destroy();
        }
        #[cfg(feature = "vulkan_renderer")]
        if let Some(mut vk) = boxed.map_vk.take() {
            vk.destroy();
        }
        #[cfg(feature = "gles_renderer")]
        if let Some(mut gl) = boxed.chamber_gl.take() {
            gl.destroy();
        }
        #[cfg(feature = "vulkan_renderer")]
        if let Some(mut vk) = boxed.chamber_vk.take() {
            vk.destroy();
        }
        drop(boxed);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_free_string(ptr_str: *mut c_char) {
    if ptr_str.is_null() {
        return;
    }
    unsafe {
        let _ = CString::from_raw(ptr_str);
    }
}

#[unsafe(no_mangle)]
pub extern "C" fn pulso_get_engine_info() -> *mut c_char {
    string_to_c("Rust 1.101.0 + Lua 5.5.1 (mlua 0.12.3) + RmlUi 6.2 + gltf/glow GLES 3.0".to_string())
}

// ==========================================
// SIMULACIÓN POLÍTICA Y LUA 5.5.1
// ==========================================

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_start_country(
    ptr_engine: *mut PulsoEngine,
    country_id: *const c_char,
    country_json: *const c_char,
    seed: i64,
) -> bool {
    if ptr_engine.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let cid = cstr_to_string(country_id);
        let raw = cstr_to_string(country_json);
        let s = seed.max(1) as u64;
        match PoliticalSimulation::new_country(&cid, &raw, s) {
            Ok(sim) => {
                engine.last_summary_json =
                    serde_json::to_string(&sim.summary()).unwrap_or_else(|_| "{}".to_string());
                engine.map_logic.playable_country_id = cid.clone();
                engine.map_logic.selected_state_id.clear();
                engine.sim = Some(sim);
                sync_overlay_colors(engine);
                true
            }
            Err(_) => false,
        }
    }))
    .unwrap_or(false)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_tick(ptr_engine: *mut PulsoEngine, delta_sec: f32) -> bool {
    if ptr_engine.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let mut changed = false;
        if let Some(sim) = engine.sim.as_mut() {
            if sim.tick(delta_sec) {
                changed = true;
                engine.last_summary_json =
                    serde_json::to_string(&sim.summary()).unwrap_or_else(|_| "{}".to_string());
            }
        }
        if changed {
            sync_overlay_colors(engine);
        }
        changed
    }))
    .unwrap_or(false)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_set_time_control(
    ptr_engine: *mut PulsoEngine,
    paused: bool,
    speed: f32,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        if let Some(sim) = engine.sim.as_mut() {
            sim.set_time_control(paused, speed);
            engine.last_summary_json =
                serde_json::to_string(&sim.summary()).unwrap_or_else(|_| "{}".to_string());
        }
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_get_summary_json(ptr_engine: *mut PulsoEngine) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("{}".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &*ptr_engine;
        if let Some(sim) = engine.sim.as_ref() {
            if let Ok(s) = serde_json::to_string(&sim.summary()) {
                return string_to_c(s);
            }
        }
        string_to_c(engine.last_summary_json.clone())
    }))
    .unwrap_or_else(|_| string_to_c("{}".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_get_full_state_json(ptr_engine: *mut PulsoEngine) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("{}".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &*ptr_engine;
        if let Some(sim) = engine.sim.as_ref() {
            if let Ok(s) = sim.save_to_json() {
                return string_to_c(s);
            }
        }
        string_to_c("{}".to_string())
    }))
    .unwrap_or_else(|_| string_to_c("{}".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_load_state_json(
    ptr_engine: *mut PulsoEngine,
    json: *const c_char,
) -> bool {
    if ptr_engine.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        match PoliticalSimulation::load_from_json(&cstr_to_string(json)) {
            Ok(sim) => {
                engine.last_summary_json =
                    serde_json::to_string(&sim.summary()).unwrap_or_default();
                engine.map_logic.playable_country_id = sim.state.country.id.clone();
                engine.sim = Some(sim);
                sync_overlay_colors(engine);
                true
            }
            Err(_) => false,
        }
    }))
    .unwrap_or(false)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_get_ideology_catalog_json() -> *mut c_char {
    catch_unwind(|| {
        let list = crate::models::ideology_catalog();
        string_to_c(serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string()))
    })
    .unwrap_or_else(|_| string_to_c("[]".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_get_party_members_json(
    ptr_engine: *mut PulsoEngine,
    party_id: *const c_char,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("[]".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &*ptr_engine;
        if let Some(sim) = engine.sim.as_ref() {
            let members = sim.party_members(&cstr_to_string(party_id));
            return string_to_c(serde_json::to_string(&members).unwrap_or_else(|_| "[]".to_string()));
        }
        string_to_c("[]".to_string())
    }))
    .unwrap_or_else(|_| string_to_c("[]".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_get_party_relations_json(
    ptr_engine: *mut PulsoEngine,
    party_id: *const c_char,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("[]".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &*ptr_engine;
        if let Some(sim) = engine.sim.as_ref() {
            let rels = sim.get_party_relations(&cstr_to_string(party_id));
            return string_to_c(serde_json::to_string(&rels).unwrap_or_else(|_| "[]".to_string()));
        }
        string_to_c("[]".to_string())
    }))
    .unwrap_or_else(|_| string_to_c("[]".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_select_party_with_member_json(
    ptr_engine: *mut PulsoEngine,
    payload_json: *const c_char,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("ERR:Motor no inicializado".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let val: serde_json::Value = match serde_json::from_str(&cstr_to_string(payload_json)) {
            Ok(v) => v,
            Err(e) => return string_to_c(format!("ERR:Datos inválidos: {e}")),
        };
        let party_id = val["party_id"].as_str().unwrap_or("").trim().to_string();
        if party_id.is_empty() {
            return string_to_c("ERR:Partido no especificado.".to_string());
        }
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación activa".to_string());
        };
        let res = if let Some(cp_val) = val.get("custom_person").filter(|v| v.is_object()) {
            match serde_json::from_value::<crate::models::CustomPersonSpec>(cp_val.clone()) {
                Ok(spec) => sim.select_party_with_custom_secretary(&party_id, spec).map(|_| "OK".to_string()),
                Err(e) => Err(format!("Datos de secretario inválidos: {e}")),
            }
        } else if let Some(mid) = val["member_id"].as_u64() {
            sim.select_party_with_existing_member(&party_id, mid).map(|_| "OK".to_string())
        } else {
            sim.select_existing_party(&party_id).map(|_| "OK".to_string())
        };
        match res {
            Ok(ok) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                sync_overlay_colors(engine);
                string_to_c(ok)
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_found_custom_party_json(
    ptr_engine: *mut PulsoEngine,
    payload_json: *const c_char,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("ERR:Motor no inicializado".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let spec: crate::models::CustomPartySpec = match serde_json::from_str(&cstr_to_string(payload_json)) {
            Ok(s) => s,
            Err(e) => return string_to_c(format!("ERR:Datos de partido inválidos: {e}")),
        };
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación activa".to_string());
        };
        match sim.found_custom_party_v2(spec) {
            Ok(pid) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                sync_overlay_colors(engine);
                string_to_c(pid)
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_schedule_campaign(
    ptr_engine: *mut PulsoEngine,
    state_id: *const c_char,
    kind: *const c_char,
    days_ahead: i64,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("ERR:Sin simulación".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let ck = match cstr_to_string(kind).as_str() {
            "tv_spot" => CampaignKind::TvSpot,
            "door_to_door" => CampaignKind::DoorToDoor,
            "debate" => CampaignKind::PublicDebate,
            "tour" => CampaignKind::StateTour,
            _ => CampaignKind::Rally,
        };
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.schedule_campaign(&cstr_to_string(state_id), ck, days_ahead.max(1) as u64) {
            Ok(ev) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                string_to_c(serde_json::to_string(&ev).unwrap_or_default())
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_deliver_speech(
    ptr_engine: *mut PulsoEngine,
    topic: *const c_char,
    tone: *const c_char,
    target_state_id: *const c_char,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("ERR:Sin simulación".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let sid = cstr_to_string(target_state_id);
        let opt = if sid.trim().is_empty() { None } else { Some(sid.as_str()) };
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.deliver_speech(&cstr_to_string(topic), &cstr_to_string(tone), opt) {
            Ok(msg) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                sync_overlay_colors(engine);
                string_to_c(msg)
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub extern "C" fn pulso_get_media_outlets_json() -> *mut c_char {
    catch_unwind(|| {
        let list = crate::models::media_outlets_catalog();
        string_to_c(serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string()))
    })
    .unwrap_or_else(|_| string_to_c("[]".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_schedule_media_speech(
    ptr_engine: *mut PulsoEngine,
    scheduled_day: i64,
    outlet_id: *const c_char,
    action_kind: *const c_char,
    target_id: *const c_char,
    tone: *const c_char,
) -> *mut c_char {
    if ptr_engine.is_null() || scheduled_day < 0 {
        return string_to_c("ERR:Datos de agenda inválidos".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.schedule_media_speech(
            scheduled_day as u64,
            &cstr_to_string(outlet_id),
            &cstr_to_string(action_kind),
            &cstr_to_string(target_id),
            &cstr_to_string(tone),
        ) {
            Ok(sp) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                string_to_c(serde_json::to_string(&sp).unwrap_or_default())
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_cancel_scheduled_speech(
    ptr_engine: *mut PulsoEngine,
    speech_id: i64,
) -> *mut c_char {
    if ptr_engine.is_null() || speech_id <= 0 {
        return string_to_c("ERR:Discurso inválido".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.cancel_scheduled_speech(speech_id as u64) {
            Ok(msg) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                string_to_c(msg)
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_negotiate_coalition(
    ptr_engine: *mut PulsoEngine,
    target_party_id: *const c_char,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("ERR:Sin simulación".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.negotiate_coalition(&cstr_to_string(target_party_id)) {
            Ok(msg) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                string_to_c(msg)
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_preview_law_json(
    ptr_engine: *mut PulsoEngine,
    category: *const c_char,
    clauses_json: *const c_char,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("{}".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &*ptr_engine;
        let clauses: Vec<LawClause> = serde_json::from_str(&cstr_to_string(clauses_json)).unwrap_or_default();
        if let Some(sim) = engine.sim.as_ref() {
            let ev = sim.lua.evaluate_law(&cstr_to_string(category), &clauses);
            let out = serde_json::json!({
                "fiscal_impact_gdp_pct": ev.fiscal_impact_gdp_pct,
                "growth_impact": ev.growth_impact,
                "equality_impact": ev.equality_impact,
                "env_impact": ev.env_impact,
                "approval_impact": ev.approval_impact,
                "ideology": ev.ideology
            });
            return string_to_c(out.to_string());
        }
        string_to_c("{}".to_string())
    }))
    .unwrap_or_else(|_| string_to_c("{}".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_submit_bill(
    ptr_engine: *mut PulsoEngine,
    base_law_id: *const c_char,
    title: *const c_char,
    category: *const c_char,
    summary: *const c_char,
    clauses_json: *const c_char,
    supermajority: bool,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("ERR:Sin simulación".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let base_raw = cstr_to_string(base_law_id);
        let base_opt = if base_raw.trim().is_empty() { None } else { Some(base_raw) };
        let clauses: Vec<LawClause> = match serde_json::from_str(&cstr_to_string(clauses_json)) {
            Ok(c) => c,
            Err(e) => return string_to_c(format!("ERR:Cláusulas inválidas: {e}")),
        };
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.submit_bill(
            base_opt,
            &cstr_to_string(title),
            &cstr_to_string(category),
            &cstr_to_string(summary),
            clauses,
            supermajority,
        ) {
            Ok(bill) => string_to_c(serde_json::to_string(&bill).unwrap_or_default()),
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_force_advance_bill(
    ptr_engine: *mut PulsoEngine,
    bill_id: *const c_char,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("ERR:Sin simulación".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.force_advance_bill(&cstr_to_string(bill_id)) {
            Ok(b) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                string_to_c(serde_json::to_string(&b).unwrap_or_default())
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_presidential_decision(
    ptr_engine: *mut PulsoEngine,
    bill_id: *const c_char,
    sign: bool,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("ERR:Sin simulación".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.presidential_decision(&cstr_to_string(bill_id), sign) {
            Ok(msg) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                sync_overlay_colors(engine);
                string_to_c(msg)
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_reload_lua_scripts(
    ptr_engine: *mut PulsoEngine,
    dir_path: *const c_char,
) -> i64 {
    if ptr_engine.is_null() {
        return 0;
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &*ptr_engine;
        if let Some(sim) = engine.sim.as_ref() {
            if let Ok(count) = sim.reload_lua_dir(&cstr_to_string(dir_path)) {
                return count as i64;
            }
        }
        0
    }))
    .unwrap_or(0)
}

// ==========================================
// CANDIDATOS A DIPUTADOS (ELECCIÓN PARLAMENTARIA)
// ==========================================

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_get_deputy_slate_json(ptr_engine: *mut PulsoEngine) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("{}".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        if let Some(sim) = engine.sim.as_mut() {
            let slate = sim.get_deputy_slate();
            return string_to_c(serde_json::to_string(&slate).unwrap_or_else(|_| "{}".to_string()));
        }
        string_to_c("{}".to_string())
    }))
    .unwrap_or_else(|_| string_to_c("{}".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_set_deputy_slate_mode(
    ptr_engine: *mut PulsoEngine,
    mode: *const c_char,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("ERR:Sin simulación".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.set_deputy_slate_mode(&cstr_to_string(mode)) {
            Ok(slate) => string_to_c(serde_json::to_string(&slate).unwrap_or_else(|_| "{}".to_string())),
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_toggle_deputy_candidate(
    ptr_engine: *mut PulsoEngine,
    candidate_id: i64,
) -> *mut c_char {
    if ptr_engine.is_null() || candidate_id <= 0 {
        return string_to_c("ERR:Candidato inválido".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.toggle_deputy_candidate(candidate_id as u64) {
            Ok(slate) => string_to_c(serde_json::to_string(&slate).unwrap_or_else(|_| "{}".to_string())),
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_auto_fill_deputy_slate(
    ptr_engine: *mut PulsoEngine,
    replace_all: bool,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("ERR:Sin simulación".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.auto_fill_deputy_slate(replace_all) {
            Ok(slate) => string_to_c(serde_json::to_string(&slate).unwrap_or_else(|_| "{}".to_string())),
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_clear_deputy_slate(ptr_engine: *mut PulsoEngine) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("ERR:Sin simulación".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.clear_deputy_slate() {
            Ok(slate) => string_to_c(serde_json::to_string(&slate).unwrap_or_else(|_| "{}".to_string())),
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

// ==========================================
// LEYES NORMALES / CONSTITUCIONALES Y REGLAS DE VOTACIÓN
// ==========================================

#[unsafe(no_mangle)]
pub extern "C" fn pulso_get_voting_thresholds_json() -> *mut c_char {
    catch_unwind(|| {
        let list = crate::models::voting_threshold_catalog();
        string_to_c(serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string()))
    })
    .unwrap_or_else(|_| string_to_c("[]".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_submit_bill_v2(
    ptr_engine: *mut PulsoEngine,
    base_law_id: *const c_char,
    title: *const c_char,
    category: *const c_char,
    summary: *const c_char,
    clauses_json: *const c_char,
    law_type: *const c_char,
    voting_threshold: *const c_char,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("ERR:Sin simulación".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        let base_raw = cstr_to_string(base_law_id);
        let base_opt = if base_raw.trim().is_empty() {
            None
        } else {
            Some(base_raw)
        };
        let clauses: Vec<LawClause> =
            serde_json::from_str(&cstr_to_string(clauses_json)).unwrap_or_default();
        let lt = LawType::from_key(&cstr_to_string(law_type));
        let vt = VotingThreshold::from_key(&cstr_to_string(voting_threshold));
        match sim.submit_bill_v2(
            base_opt,
            &cstr_to_string(title),
            &cstr_to_string(category),
            &cstr_to_string(summary),
            clauses,
            lt,
            vt,
        ) {
            Ok(bill) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                string_to_c(serde_json::to_string(&bill).unwrap_or_default())
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

// ==========================================
// FÓRMULA PRESIDENCIAL (PRESIDENTE Y VICEPRESIDENTE)
// ==========================================

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_get_presidential_ticket_json(
    ptr_engine: *mut PulsoEngine,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("{}".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        if let Some(sim) = engine.sim.as_mut() {
            let ticket = sim.get_presidential_ticket();
            return string_to_c(serde_json::to_string(&ticket).unwrap_or_else(|_| "{}".to_string()));
        }
        string_to_c("{}".to_string())
    }))
    .unwrap_or_else(|_| string_to_c("{}".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_set_presidential_candidate(
    ptr_engine: *mut PulsoEngine,
    role: *const c_char,
    candidate_id: i64,
) -> *mut c_char {
    if ptr_engine.is_null() || candidate_id <= 0 {
        return string_to_c("ERR:Candidato inválido".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.set_presidential_candidate(&cstr_to_string(role), candidate_id as u64) {
            Ok(ticket) => string_to_c(serde_json::to_string(&ticket).unwrap_or_else(|_| "{}".to_string())),
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_auto_fill_presidential_ticket(
    ptr_engine: *mut PulsoEngine,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("ERR:Sin simulación".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.auto_fill_presidential_ticket() {
            Ok(ticket) => string_to_c(serde_json::to_string(&ticket).unwrap_or_else(|_| "{}".to_string())),
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

// ==========================================
// LEYES REALES, REDACCIÓN, COMISIONES Y DEBATE (.txt)
// ==========================================

#[unsafe(no_mangle)]
pub extern "C" fn pulso_get_law_categories_json() -> *mut c_char {
    catch_unwind(|| {
        let list = crate::models::law_category_catalog();
        string_to_c(serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string()))
    })
    .unwrap_or_else(|_| string_to_c("[]".to_string()))
}

#[unsafe(no_mangle)]
pub extern "C" fn pulso_get_law_catalog_json() -> *mut c_char {
    catch_unwind(|| {
        let list = crate::simulation::law_catalog::real_law_catalog();
        string_to_c(serde_json::to_string(&list).unwrap_or_else(|_| "[]".to_string()))
    })
    .unwrap_or_else(|_| string_to_c("[]".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_set_dialogue_txt(
    category: *const c_char,
    txt_content: *const c_char,
) {
    let _ = catch_unwind(|| {
        let cat = cstr_to_string(category);
        let txt = cstr_to_string(txt_content);
        crate::simulation::dialogues::set_dialogue_txt_override(&cat, &txt);
    });
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_assign_law_draft(
    ptr_engine: *mut PulsoEngine,
    catalog_id: *const c_char,
    drafter_id: i64,
) -> *mut c_char {
    if ptr_engine.is_null() || drafter_id <= 0 {
        return string_to_c("ERR:Redactor inválido".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.assign_law_draft(&cstr_to_string(catalog_id), drafter_id as u64) {
            Ok(task) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                string_to_c(serde_json::to_string(&task).unwrap_or_else(|_| "{}".to_string()))
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_assign_committee_holder(
    ptr_engine: *mut PulsoEngine,
    role_id: *const c_char,
    politician_id: i64,
) -> *mut c_char {
    if ptr_engine.is_null() || politician_id <= 0 {
        return string_to_c("ERR:Miembro inválido".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.assign_committee_holder(&cstr_to_string(role_id), politician_id as u64) {
            Ok(seats) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                string_to_c(serde_json::to_string(&seats).unwrap_or_else(|_| "[]".to_string()))
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_schedule_draft_presentation(
    ptr_engine: *mut PulsoEngine,
    draft_id: i64,
    scheduled_day: i64,
    presenter_id: i64,
) -> *mut c_char {
    if ptr_engine.is_null() || draft_id <= 0 || scheduled_day <= 0 || presenter_id <= 0 {
        return string_to_c("ERR:Parámetros de agenda inválidos".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.schedule_draft_presentation(
            draft_id as u64,
            scheduled_day as u64,
            presenter_id as u64,
        ) {
            Ok(task) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                string_to_c(serde_json::to_string(&task).unwrap_or_else(|_| "{}".to_string()))
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_start_law_discussion(
    ptr_engine: *mut PulsoEngine,
    draft_id: i64,
) -> *mut c_char {
    if ptr_engine.is_null() || draft_id <= 0 {
        return string_to_c("ERR:Borrador inválido".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.start_law_discussion(draft_id as u64) {
            Ok(session) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                string_to_c(serde_json::to_string(&session).unwrap_or_else(|_| "{}".to_string()))
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_discussion_intervene(
    ptr_engine: *mut PulsoEngine,
    action_key: *const c_char,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("ERR:Sin simulación".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        match sim.discussion_intervene(&cstr_to_string(action_key)) {
            Ok(session) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                string_to_c(serde_json::to_string(&session).unwrap_or_else(|_| "{}".to_string()))
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_close_resolved_discussion(ptr_engine: *mut PulsoEngine) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        if let Some(sim) = engine.sim.as_mut() {
            sim.close_resolved_discussion();
            engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
        }
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_get_custom_law_options_json(category: *const c_char) -> *mut c_char {
    catch_unwind(AssertUnwindSafe(|| {
        let cat = cstr_to_string(category);
        let opts = crate::simulation::custom_laws::custom_law_options_for_category(&cat);
        string_to_c(serde_json::to_string(&opts).unwrap_or_else(|_| "[]".to_string()))
    }))
    .unwrap_or_else(|_| string_to_c("[]".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_create_custom_law_draft(
    ptr_engine: *mut PulsoEngine,
    payload_json: *const c_char,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("ERR:Sin simulación".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let Some(sim) = engine.sim.as_mut() else {
            return string_to_c("ERR:Sin simulación".to_string());
        };
        let raw = cstr_to_string(payload_json);
        let spec: crate::models::CustomLawSpec = match serde_json::from_str(&raw) {
            Ok(v) => v,
            Err(e) => return string_to_c(format!("ERR:Datos de ley personalizada inválidos: {e}")),
        };
        match sim.create_custom_law_draft(spec) {
            Ok(task) => {
                engine.last_summary_json = serde_json::to_string(&sim.summary()).unwrap_or_default();
                string_to_c(serde_json::to_string(&task).unwrap_or_else(|_| "{}".to_string()))
            }
            Err(e) => string_to_c(format!("ERR:{e}")),
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción interna Rust".to_string()))
}

