#ifndef PULSO_FFI_H
#define PULSO_FFI_H

/*
 * Cabecera C ABI sincronizada con `rust_core/src/ffi/` (`engine`, `svg`, `map_gl`, `map_vk`, `chamber`).
 * Todas las cadenas devueltas (`char*`) deben liberarse con `pulso_free_string()`.
 */

#include <stdbool.h>
#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

typedef struct PulsoEngine PulsoEngine;

PulsoEngine* pulso_engine_create(void);
void pulso_set_cache_dir(PulsoEngine* engine, const char* cache_dir);
void pulso_engine_destroy(PulsoEngine* engine);
void pulso_free_string(char* str);
char* pulso_get_engine_info(void);

/* Simulación política y Lua 5.5.1 */
bool pulso_start_country(PulsoEngine* engine, const char* country_id, const char* country_json, int64_t seed);
bool pulso_tick(PulsoEngine* engine, float delta_sec);
void pulso_set_time_control(PulsoEngine* engine, bool paused, float speed);
char* pulso_get_summary_json(PulsoEngine* engine);
char* pulso_get_full_state_json(PulsoEngine* engine);
bool pulso_load_state_json(PulsoEngine* engine, const char* json);
char* pulso_get_ideology_catalog_json(void);
char* pulso_get_party_members_json(PulsoEngine* engine, const char* party_id);
char* pulso_get_party_relations_json(PulsoEngine* engine, const char* party_id);
char* pulso_select_party_with_member_json(PulsoEngine* engine, const char* payload_json);
char* pulso_found_custom_party_json(PulsoEngine* engine, const char* payload_json);
char* pulso_schedule_campaign(PulsoEngine* engine, const char* state_id, const char* kind, int64_t days_ahead);
char* pulso_deliver_speech(PulsoEngine* engine, const char* topic, const char* tone, const char* target_state_id);
char* pulso_get_media_outlets_json(void);
char* pulso_schedule_media_speech(
    PulsoEngine* engine,
    int64_t scheduled_day,
    const char* outlet_id,
    const char* action_kind,
    const char* target_id,
    const char* tone
);
char* pulso_cancel_scheduled_speech(PulsoEngine* engine, int64_t speech_id);
char* pulso_negotiate_coalition(PulsoEngine* engine, const char* target_party_id);
char* pulso_preview_law_json(PulsoEngine* engine, const char* category, const char* clauses_json);
char* pulso_submit_bill(
    PulsoEngine* engine,
    const char* base_law_id,
    const char* title,
    const char* category,
    const char* summary,
    const char* clauses_json,
    bool supermajority
);
char* pulso_get_voting_thresholds_json(void);
char* pulso_submit_bill_v2(
    PulsoEngine* engine,
    const char* base_law_id,
    const char* title,
    const char* category,
    const char* summary,
    const char* clauses_json,
    const char* law_type,
    const char* voting_threshold
);
char* pulso_force_advance_bill(PulsoEngine* engine, const char* bill_id);
char* pulso_presidential_decision(PulsoEngine* engine, const char* bill_id, bool sign);
int64_t pulso_reload_lua_scripts(PulsoEngine* engine, const char* dir_path);

/* Candidatos a diputados (elección parlamentaria manual o automática) */
char* pulso_get_deputy_slate_json(PulsoEngine* engine);
char* pulso_set_deputy_slate_mode(PulsoEngine* engine, const char* mode);
char* pulso_toggle_deputy_candidate(PulsoEngine* engine, int64_t candidate_id);
char* pulso_auto_fill_deputy_slate(PulsoEngine* engine, bool replace_all);
char* pulso_clear_deputy_slate(PulsoEngine* engine);

/* Fórmula presidencial (Presidente y Vicepresidente) */
char* pulso_get_presidential_ticket_json(PulsoEngine* engine);
char* pulso_set_presidential_candidate(PulsoEngine* engine, const char* role, int64_t candidate_id);
char* pulso_auto_fill_presidential_ticket(PulsoEngine* engine);

/* Leyes reales, redacción progresiva, comisiones y debate parlamentario (.txt) */
char* pulso_get_law_categories_json(void);
char* pulso_get_law_catalog_json(void);
void pulso_set_dialogue_txt(const char* category, const char* txt_content);
char* pulso_assign_law_draft(PulsoEngine* engine, const char* catalog_id, int64_t drafter_id);
char* pulso_assign_committee_holder(PulsoEngine* engine, const char* role_id, int64_t politician_id);
char* pulso_schedule_draft_presentation(PulsoEngine* engine, int64_t draft_id, int64_t scheduled_day, int64_t presenter_id);
char* pulso_start_law_discussion(PulsoEngine* engine, int64_t draft_id);
char* pulso_discussion_intervene(PulsoEngine* engine, const char* action_key);
void pulso_close_resolved_discussion(PulsoEngine* engine);
char* pulso_get_custom_law_options_json(const char* category);
char* pulso_create_custom_law_draft(PulsoEngine* engine, const char* payload_json);

/* Generadores SVG y nombres */
char* pulso_generate_portrait_svg(int64_t seed, const char* gender_key, int64_t age, const char* accent_hex, int64_t size);
char* pulso_generate_mini_person_svg(int64_t seed, const char* gender_key, int64_t age, const char* accent_hex, int64_t size);
char* pulso_generate_party_logo_svg(const char* color_hex, int64_t size);
char* pulso_generate_category_icon_svg(const char* category, int64_t size);
char* pulso_generate_random_name(int64_t seed, const char* country_id);

/* Renderizador 3D .glb en Rust (OpenGL ES 3.0) */
bool pulso_map_init_gl(PulsoEngine* engine);
char* pulso_map_load_glb(PulsoEngine* engine, const uint8_t* bytes, size_t len);
void pulso_map_load_world_countries_json(PulsoEngine* engine, const char* json);
void pulso_map_append_playable_json(PulsoEngine* engine, const char* json);
void pulso_map_set_preview_mode(PulsoEngine* engine, bool preview);
void pulso_map_set_preview_highlight(PulsoEngine* engine, const char* country_id);
void pulso_map_set_overlay_mode(PulsoEngine* engine, const char* mode);
void pulso_map_focus_country(PulsoEngine* engine, const char* country_id);
void pulso_map_focus_active_country(PulsoEngine* engine);
void pulso_map_focus_americas(PulsoEngine* engine);
void pulso_map_focus_world(PulsoEngine* engine);
bool pulso_map_toggle_tilt(PulsoEngine* engine);
void pulso_map_zoom_by(PulsoEngine* engine, float factor);
void pulso_map_pan(PulsoEngine* engine, float dx, float dy);
char* pulso_map_pick_json(PulsoEngine* engine, float px, float py, float vp_w, float vp_h);
void pulso_map_render(PulsoEngine* engine, int32_t vp_x, int32_t vp_y, int32_t vp_w, int32_t vp_h);

/* Callback de logs y pánicos Rust -> Consola nativa */
typedef void (*PulsoLogCallback)(int32_t level, const char* tag, const char* message);
void pulso_set_log_callback(PulsoLogCallback cb);

/* Renderizador 3D .glb en Rust (Vulkan 1.1 / ash 0.38) */
char* pulso_map_init_vk(
    PulsoEngine* engine,
    const void* get_instance_proc_addr,
    uint64_t instance_raw,
    uint64_t phys_raw,
    uint64_t device_raw,
    uint64_t render_pass_raw,
    uint64_t pipeline_cache_raw,
    const uint8_t* vert_spv,
    size_t vert_len,
    const uint8_t* frag_spv,
    size_t frag_len
);
char* pulso_map_load_glb_vk(PulsoEngine* engine, const uint8_t* bytes, size_t len);
void pulso_map_render_vk(PulsoEngine* engine, uint64_t cmd_raw, int32_t vp_x, int32_t vp_y, int32_t vp_w, int32_t vp_h);
void pulso_map_destroy_vk(PulsoEngine* engine);

/* Parlamento 3D en Rust (OpenGL ES 3.0 y Vulkan 1.1 / ash 0.38) */
bool pulso_chamber_init_gl(PulsoEngine* engine);
char* pulso_chamber_init_vk(
    PulsoEngine* engine,
    const void* get_instance_proc_addr,
    uint64_t instance_raw,
    uint64_t phys_raw,
    uint64_t device_raw,
    uint64_t render_pass_raw,
    uint64_t pipeline_cache_raw,
    const uint8_t* vert_spv,
    size_t vert_len,
    const uint8_t* frag_spv,
    size_t frag_len
);
char* pulso_chamber_load_glb(PulsoEngine* engine, const char* layout_key, const uint8_t* bytes, size_t len);
char* pulso_chamber_load_glb_vk(PulsoEngine* engine, const char* layout_key, const uint8_t* bytes, size_t len);
char* pulso_chamber_load_deputy_glb(PulsoEngine* engine, const uint8_t* bytes, size_t len);
char* pulso_chamber_load_deputy_glb_vk(PulsoEngine* engine, const uint8_t* bytes, size_t len);
char* pulso_chamber_sync_state(PulsoEngine* engine, const char* chamber_kind, const char* bill_id);
char* pulso_chamber_set_layout(PulsoEngine* engine, const char* layout_key);
void pulso_chamber_focus_default(PulsoEngine* engine);
bool pulso_chamber_toggle_tilt(PulsoEngine* engine);
void pulso_chamber_zoom_by(PulsoEngine* engine, float factor);
void pulso_chamber_orbit(PulsoEngine* engine, float dx, float dy);
char* pulso_chamber_pick_json(PulsoEngine* engine, float px, float py, float vp_w, float vp_h);
void pulso_chamber_render(PulsoEngine* engine, int32_t vp_x, int32_t vp_y, int32_t vp_w, int32_t vp_h);
void pulso_chamber_render_vk(PulsoEngine* engine, uint64_t cmd_raw, int32_t vp_x, int32_t vp_y, int32_t vp_w, int32_t vp_h);
void pulso_chamber_destroy_vk(PulsoEngine* engine);

/* Paquetes comprimidos Zstandard (.glb.zst y .tar.zst) en Rust puro */
typedef struct PulsoPack PulsoPack;
bool pulso_zstd_decompress(const uint8_t* src, size_t src_len, uint8_t** out_ptr, size_t* out_len);
void pulso_buffer_free(uint8_t* ptr, size_t len);
PulsoPack* pulso_tar_zst_open(const uint8_t* src, size_t src_len);
bool pulso_tar_zst_read(const PulsoPack* pack, const char* entry_path, const uint8_t** out_ptr, size_t* out_len);
void pulso_tar_zst_close(PulsoPack* pack);

#ifdef __cplusplus
}
#endif

#endif /* PULSO_FFI_H */
