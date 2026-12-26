//! Interfaz C ABI estable para conectar el núcleo Rust (`PoliticalSimulation` + Lua 5.5.1 +
//! renderizador 3D `.glb`) con la interfaz C++ `RmlUi` y el puente JNI de Android.
//!
//! Propósito y lógica:
//! - Ningún `panic` cruza la frontera FFI (`std::panic::catch_unwind`).
//! - Todas las cadenas devueltas por Rust se reservan con `CString::into_raw` y se liberan
//!   siempre con `pulso_free_string()`.
//! - Intercambia datos complejos mediante JSON compacto para máxima estabilidad ABI en
//!   Android de **32 bits (`armeabi-v7a`)** y **64 bits (`arm64-v8a`)**.

use crate::map_renderer::MapLogicState;
use crate::models::{CampaignKind, GenderPresentation, LawClause};
use crate::name_gen::generate_person_name;
use crate::simulation::PoliticalSimulation;
use crate::svg_portrait::{build_mini_person_svg, build_party_logo_svg, build_portrait_svg};
#[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
use std::collections::HashMap;
use std::ffi::{c_void, CStr, CString};
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};

#[cfg(feature = "gles_renderer")]
use crate::map_renderer::gl_backend::GlbMapRenderer;
#[cfg(feature = "vulkan_renderer")]
use crate::map_renderer_vk::vk_backend::GlbMapVulkanRenderer;

type LogCallbackFn = extern "C" fn(i32, *const c_char, *const c_char);
static LOG_CB_PTR: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());

/// Emite un mensaje hacia la consola de logs de C++ (niveles: 0=DEBUG, 1=INFO, 2=WARN, 3=ERROR).
pub fn emit_log(level: i32, tag: &str, msg: &str) {
    let raw = LOG_CB_PTR.load(Ordering::Relaxed);
    if raw.is_null() {
        return;
    }
    let cb: LogCallbackFn = unsafe { std::mem::transmute(raw) };
    if let (Ok(c_tag), Ok(c_msg)) = (
        CString::new(tag.replace('\0', "")),
        CString::new(msg.replace('\0', "")),
    ) {
        cb(level, c_tag.as_ptr(), c_msg.as_ptr());
    }
}

/// Registra el callback nativo para enviar logs y pánicos Rust hacia la consola en pantalla.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_set_log_callback(cb: Option<LogCallbackFn>) {
    let raw = match cb {
        Some(f) => f as *mut c_void,
        None => ptr::null_mut(),
    };
    LOG_CB_PTR.store(raw, Ordering::Relaxed);

    static HOOK_SET: std::sync::Once = std::sync::Once::new();
    HOOK_SET.call_once(|| {
        let prev = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            emit_log(3, "RustPanic", &format!("{info}"));
            prev(info);
        }));
    });
}

/// Estado opaco propiedad de C++ (`PulsoEngine*`).
pub struct PulsoEngine {
    sim: Option<PoliticalSimulation>,
    last_summary_json: String,
    map_logic: MapLogicState,
    #[cfg(feature = "gles_renderer")]
    map_gl: Option<GlbMapRenderer>,
    #[cfg(feature = "vulkan_renderer")]
    map_vk: Option<GlbMapVulkanRenderer>,
}

fn cstr_to_string(ptr: *const c_char) -> String {
    if ptr.is_null() {
        return String::new();
    }
    unsafe { CStr::from_ptr(ptr).to_string_lossy().into_owned() }
}

fn string_to_c(s: String) -> *mut c_char {
    // Reemplaza bytes nulos internos si aparecieran para garantizar CString válido.
    let sanitized = s.replace('\0', "");
    match CString::new(sanitized) {
        Ok(cs) => cs.into_raw(),
        Err(_) => CString::new("").unwrap().into_raw(),
    }
}

fn sync_overlay_colors(engine: &mut PulsoEngine) {
    #[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
    {
        let mut party_colors: HashMap<String, [f32; 3]> = HashMap::new();
        let mut state_leaders: HashMap<String, String> = HashMap::new();
        let mut player_support: HashMap<String, f32> = HashMap::new();

        if let Some(sim) = engine.sim.as_ref() {
            let player_id = sim.state.player_party_id.clone();
            for p in &sim.state.parties {
                party_colors.insert(
                    p.id.clone(),
                    crate::map_renderer::parse_hex_rgb(&p.color_hex, [0.39, 0.45, 0.51]),
                );
                if p.id == player_id {
                    for (k, v) in &p.state_support {
                        player_support.insert(k.clone(), *v);
                    }
                }
            }
            for st in &sim.state.states {
                state_leaders.insert(st.id.clone(), st.leading_party_id.clone());
            }
        }
        #[cfg(feature = "gles_renderer")]
        if let Some(gl) = engine.map_gl.as_mut() {
            gl.update_overlay(&engine.map_logic, &party_colors, &state_leaders, &player_support);
        }
        #[cfg(feature = "vulkan_renderer")]
        if let Some(vk) = engine.map_vk.as_mut() {
            vk.update_overlay(&engine.map_logic, &party_colors, &state_leaders, &player_support);
        }
    }
    #[cfg(not(any(feature = "gles_renderer", feature = "vulkan_renderer")))]
    let _ = engine;
}

#[unsafe(no_mangle)]
pub extern "C" fn pulso_engine_create() -> *mut PulsoEngine {
    catch_unwind(|| {
        let engine = PulsoEngine {
            sim: None,
            last_summary_json: "{}".to_string(),
            map_logic: MapLogicState::new(),
            #[cfg(feature = "gles_renderer")]
            map_gl: None,
            #[cfg(feature = "vulkan_renderer")]
            map_vk: None,
        };
        emit_log(1, "Rust", "Motor PulsoEngine creado (Rust 1.101 + Lua 5.5.1).");
        Box::into_raw(Box::new(engine))
    })
    .unwrap_or(ptr::null_mut())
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
// GENERADORES SVG Y NOMBRES
// ==========================================

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_generate_portrait_svg(
    seed: i64,
    gender_key: *const c_char,
    age: i64,
    accent_hex: *const c_char,
    size: i64,
) -> *mut c_char {
    catch_unwind(|| {
        let g = match cstr_to_string(gender_key).as_str() {
            "Feminine" | "f" => GenderPresentation::Feminine,
            "Neutral" | "n" => GenderPresentation::Neutral,
            _ => GenderPresentation::Masculine,
        };
        string_to_c(build_portrait_svg(
            seed.max(1) as u64,
            g,
            age.clamp(22, 85) as u8,
            &cstr_to_string(accent_hex),
            size.clamp(48, 512) as u32,
        ))
    })
    .unwrap_or_else(|_| string_to_c(String::new()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_generate_mini_person_svg(
    seed: i64,
    gender_key: *const c_char,
    age: i64,
    accent_hex: *const c_char,
    size: i64,
) -> *mut c_char {
    catch_unwind(|| {
        let g = match cstr_to_string(gender_key).as_str() {
            "Feminine" | "f" => GenderPresentation::Feminine,
            "Neutral" | "n" => GenderPresentation::Neutral,
            _ => GenderPresentation::Masculine,
        };
        string_to_c(build_mini_person_svg(
            seed.max(1) as u64,
            g,
            age.clamp(22, 85) as u8,
            &cstr_to_string(accent_hex),
            size.clamp(32, 256) as u32,
        ))
    })
    .unwrap_or_else(|_| string_to_c(String::new()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_generate_party_logo_svg(
    color_hex: *const c_char,
    size: i64,
) -> *mut c_char {
    catch_unwind(|| {
        string_to_c(build_party_logo_svg(
            &cstr_to_string(color_hex),
            size.clamp(32, 256) as u32,
        ))
    })
    .unwrap_or_else(|_| string_to_c(String::new()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_generate_random_name(
    seed: i64,
    country_id: *const c_char,
) -> *mut c_char {
    catch_unwind(|| {
        let (name, gender) = generate_person_name(seed.max(1) as u64, &cstr_to_string(country_id));
        let g = match gender {
            GenderPresentation::Feminine => "Feminine",
            GenderPresentation::Masculine => "Masculine",
            GenderPresentation::Neutral => "Neutral",
        };
        string_to_c(format!("{name}|{g}"))
    })
    .unwrap_or_else(|_| string_to_c("Ciudadano|Masculine".to_string()))
}

// ==========================================
// RENDERIZADOR 3D .GLB EN RUST (GLES 3.0)
// ==========================================

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_init_gl(ptr_engine: *mut PulsoEngine) -> bool {
    if ptr_engine.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "gles_renderer")]
        unsafe {
            let engine = &mut *ptr_engine;
            if let Some(mut old) = engine.map_gl.take() {
                old.destroy();
            }
            match GlbMapRenderer::new_from_egl() {
                Ok(gl) => {
                    engine.map_gl = Some(gl);
                    true
                }
                Err(_) => false,
            }
        }
        #[cfg(not(feature = "gles_renderer"))]
        {
            false
        }
    }))
    .unwrap_or(false)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_load_glb(
    ptr_engine: *mut PulsoEngine,
    bytes: *const u8,
    len: usize,
) -> *mut c_char {
    if ptr_engine.is_null() || bytes.is_null() || len == 0 {
        return string_to_c("ERR:Archivo .glb vacío o inválido".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "gles_renderer")]
        unsafe {
            let engine = &mut *ptr_engine;
            let slice = std::slice::from_raw_parts(bytes, len);
            let Some(gl) = engine.map_gl.as_mut() else {
                return string_to_c("ERR:Contexto OpenGL ES 3.0 no iniciado".to_string());
            };
            match gl.load_glb_bytes(slice) {
                Ok((countries, states)) => {
                    sync_overlay_colors(engine);
                    string_to_c(format!("Mapa 3D Rust listo ({countries} países · {states} estados jugables)."))
                }
                Err(e) => string_to_c(format!("ERR:{e}")),
            }
        }
        #[cfg(not(feature = "gles_renderer"))]
        {
            string_to_c("ERR:Compilado sin gles_renderer".to_string())
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción cargando .glb".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_load_world_countries_json(
    ptr_engine: *mut PulsoEngine,
    json: *const c_char,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).map_logic.load_world_countries_json(&cstr_to_string(json));
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_append_playable_json(
    ptr_engine: *mut PulsoEngine,
    json: *const c_char,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).map_logic.append_playable_country_json(&cstr_to_string(json));
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_set_preview_mode(ptr_engine: *mut PulsoEngine, preview: bool) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        engine.map_logic.preview_mode = preview;
        if preview {
            engine.map_logic.camera.focus_americas();
        } else {
            let cid = engine.map_logic.playable_country_id.clone();
            engine.map_logic.camera.focus_country(&cid);
        }
        sync_overlay_colors(engine);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_set_preview_highlight(
    ptr_engine: *mut PulsoEngine,
    country_id: *const c_char,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        engine.map_logic.preview_highlight_country = cstr_to_string(country_id);
        sync_overlay_colors(engine);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_set_overlay_mode(
    ptr_engine: *mut PulsoEngine,
    mode: *const c_char,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        engine.map_logic.overlay_mode = cstr_to_string(mode);
        sync_overlay_colors(engine);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_focus_country(
    ptr_engine: *mut PulsoEngine,
    country_id: *const c_char,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).map_logic.camera.focus_country(&cstr_to_string(country_id));
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_focus_active_country(ptr_engine: *mut PulsoEngine) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let cid = engine.map_logic.playable_country_id.clone();
        engine.map_logic.camera.focus_country(&cid);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_focus_americas(ptr_engine: *mut PulsoEngine) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).map_logic.camera.focus_americas();
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_focus_world(ptr_engine: *mut PulsoEngine) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).map_logic.camera.focus_world();
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_toggle_tilt(ptr_engine: *mut PulsoEngine) -> bool {
    if ptr_engine.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).map_logic.camera.toggle_tilt()
    }))
    .unwrap_or(false)
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_zoom_by(ptr_engine: *mut PulsoEngine, factor: f32) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).map_logic.camera.zoom_by(factor);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_pan(ptr_engine: *mut PulsoEngine, dx: f32, dy: f32) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        (*ptr_engine).map_logic.camera.pan_pixels(dx, dy);
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_pick_json(
    ptr_engine: *mut PulsoEngine,
    px: f32,
    py: f32,
    vp_w: f32,
    vp_h: f32,
) -> *mut c_char {
    if ptr_engine.is_null() {
        return string_to_c("{\"kind\":\"none\",\"id\":\"\",\"name\":\"\"}".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| unsafe {
        let engine = &mut *ptr_engine;
        let res = engine.map_logic.pick_at(px, py, vp_w, vp_h);
        sync_overlay_colors(engine);
        string_to_c(serde_json::to_string(&res).unwrap_or_else(|_| "{\"kind\":\"none\",\"id\":\"\",\"name\":\"\"}".to_string()))
    }))
    .unwrap_or_else(|_| string_to_c("{\"kind\":\"none\",\"id\":\"\",\"name\":\"\"}".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_render(
    ptr_engine: *mut PulsoEngine,
    vp_x: i32,
    vp_y: i32,
    vp_w: i32,
    vp_h: i32,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "gles_renderer")]
        unsafe {
            let engine = &*ptr_engine;
            if let Some(gl) = engine.map_gl.as_ref() {
                gl.render(&engine.map_logic.camera, vp_x, vp_y, vp_w, vp_h);
            }
        }
        #[cfg(not(feature = "gles_renderer"))]
        {
            let _ = (vp_x, vp_y, vp_w, vp_h);
        }
    }));
}

// ==========================================
// RENDERIZADOR 3D .GLB EN RUST (VULKAN 1.1)
// ==========================================

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_init_vk(
    ptr_engine: *mut PulsoEngine,
    get_instance_proc_addr: *const c_void,
    instance_raw: u64,
    phys_raw: u64,
    device_raw: u64,
    render_pass_raw: u64,
    vert_spv: *const u8,
    vert_len: usize,
    frag_spv: *const u8,
    frag_len: usize,
) -> *mut c_char {
    if ptr_engine.is_null() || vert_spv.is_null() || frag_spv.is_null() {
        return string_to_c("ERR:Parámetros Vulkan 1.1 nulos".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "vulkan_renderer")]
        unsafe {
            let engine = &mut *ptr_engine;
            if let Some(mut old) = engine.map_vk.take() {
                old.destroy();
            }
            let v_bytes = std::slice::from_raw_parts(vert_spv, vert_len);
            let f_bytes = std::slice::from_raw_parts(frag_spv, frag_len);
            match GlbMapVulkanRenderer::new_borrowed(
                get_instance_proc_addr,
                instance_raw,
                phys_raw,
                device_raw,
                render_pass_raw,
                v_bytes,
                f_bytes,
            ) {
                Ok(vk) => {
                    engine.map_vk = Some(vk);
                    emit_log(1, "RustVK", "Pipeline Vulkan 1.1 (ash 0.38) inicializado correctamente.");
                    string_to_c("OK".to_string())
                }
                Err(e) => {
                    emit_log(3, "RustVK", &e);
                    string_to_c(format!("ERR:{e}"))
                }
            }
        }
        #[cfg(not(feature = "vulkan_renderer"))]
        {
            let _ = (get_instance_proc_addr, instance_raw, phys_raw, device_raw, render_pass_raw, vert_len, frag_len);
            string_to_c("ERR:Compilado sin vulkan_renderer".to_string())
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción inicializando Vulkan 1.1 en Rust".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_load_glb_vk(
    ptr_engine: *mut PulsoEngine,
    bytes: *const u8,
    len: usize,
) -> *mut c_char {
    if ptr_engine.is_null() || bytes.is_null() || len == 0 {
        return string_to_c("ERR:Archivo .glb vacío o inválido (Vulkan)".to_string());
    }
    catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "vulkan_renderer")]
        unsafe {
            let engine = &mut *ptr_engine;
            let slice = std::slice::from_raw_parts(bytes, len);
            let Some(vk) = engine.map_vk.as_mut() else {
                return string_to_c("ERR:Pipeline Vulkan 1.1 no iniciado".to_string());
            };
            match vk.load_glb_bytes(slice) {
                Ok((countries, states)) => {
                    sync_overlay_colors(engine);
                    let msg = format!("Mapa 3D Rust Vulkan listo ({countries} países · {states} estados).");
                    emit_log(1, "RustVK", &msg);
                    string_to_c(msg)
                }
                Err(e) => {
                    emit_log(3, "RustVK", &e);
                    string_to_c(format!("ERR:{e}"))
                }
            }
        }
        #[cfg(not(feature = "vulkan_renderer"))]
        {
            string_to_c("ERR:Compilado sin vulkan_renderer".to_string())
        }
    }))
    .unwrap_or_else(|_| string_to_c("ERR:Excepción cargando .glb en Vulkan 1.1".to_string()))
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_render_vk(
    ptr_engine: *mut PulsoEngine,
    cmd_raw: u64,
    vp_x: i32,
    vp_y: i32,
    vp_w: i32,
    vp_h: i32,
) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "vulkan_renderer")]
        unsafe {
            let engine = &*ptr_engine;
            if let Some(vk) = engine.map_vk.as_ref() {
                vk.render_cmd(cmd_raw, &engine.map_logic.camera, vp_x, vp_y, vp_w, vp_h);
            }
        }
        #[cfg(not(feature = "vulkan_renderer"))]
        {
            let _ = (cmd_raw, vp_x, vp_y, vp_w, vp_h);
        }
    }));
}

#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_map_destroy_vk(ptr_engine: *mut PulsoEngine) {
    if ptr_engine.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| {
        #[cfg(feature = "vulkan_renderer")]
        unsafe {
            if let Some(mut vk) = (*ptr_engine).map_vk.take() {
                vk.destroy();
            }
        }
    }));
}
