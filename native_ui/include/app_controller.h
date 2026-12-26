#ifndef APP_CONTROLLER_H
#define APP_CONTROLLER_H

/*
 * Controlador principal nativo (C++ / RmlUi 6.2 + Rust FFI) para Pulso Cívico.
 *
 * Propósito y lógica:
 * - Soporta ambos motores gráficos reales seleccionables desde Ajustes:
 *     1) OpenGL ES 3.0 (`RmlRenderGLES3` + Rust `glow`)
 *     2) Vulkan 1.1 (`VulkanContext` + `RmlRenderVK11` + Rust `ash 0.38` + Khronos Validation)
 * - Coordina las 12 pantallas `.rml` (10 del juego + `loading_screen.rml` + `console_screen.rml`),
 *   guardado/carga JSON, mods Lua/UI en caliente, mapa 3D, parlamento 3D y selección de candidatos.
 */

#include "pulso_ffi.h"
#include "rml_file_android.h"
#include "rml_render_gles3.h"
#include "rml_render_vk11.h"
#include "rml_system_android.h"
#include "vulkan_context.h"

#include <RmlUi/Core/Context.h>
#include <RmlUi/Core/ElementDocument.h>
#include <RmlUi/Core/EventListener.h>
#include <android/asset_manager.h>
#include <android/native_window.h>
#include <nlohmann/json.hpp>

#include <cstdint>
#include <functional>
#include <memory>
#include <string>
#include <vector>

class ActionListener final : public Rml::EventListener {
public:
    ActionListener(std::function<void(Rml::Event&)> fn, int* dispatch_depth)
        : m_fn(std::move(fn)), m_dispatch_depth(dispatch_depth) {}
    void Deactivate() { m_active = false; }
    void ProcessEvent(Rml::Event& event) override {
        if (!m_active || !m_fn) return;
        struct DepthGuard {
            int* depth;
            explicit DepthGuard(int* d) : depth(d) { if (depth) ++(*depth); }
            ~DepthGuard() { if (depth) --(*depth); }
        } guard(m_dispatch_depth);
        m_fn(event);
    }
private:
    std::function<void(Rml::Event&)> m_fn;
    int* m_dispatch_depth = nullptr;
    bool m_active = true;
};

class AppController {
public:
    using KeyboardCallback = std::function<void(bool visible)>;
    using FpsLimitCallback = std::function<void(int fps)>;
    using CopyTextCallback = std::function<void(const std::string& text)>;
    using RestartCallback = std::function<void()>;
    using FatalErrorCallback = std::function<void(const std::string& title, const std::string& details)>;

    AppController();
    ~AppController();

    void SetKeyboardCallback(KeyboardCallback cb);
    void SetFpsLimitCallback(FpsLimitCallback cb);
    void SetCopyTextCallback(CopyTextCallback cb);
    void SetRestartCallback(RestartCallback cb);
    void SetFatalErrorCallback(FatalErrorCallback cb);

    // Ciclo de vida motor y backends gráficos
    void InitEngine(AAssetManager* asset_mgr, const std::string& files_dir, const std::string& cache_dir);
    bool InitGL(int width, int height);
    bool InitVulkan(ANativeWindow* window, int width, int height);
    void Resize(int width, int height);
    void ResizeVulkan(int width, int height);
    void DestroyGL();
    void DestroyVulkan();
    void Shutdown();

    void RenderFrame(float delta_sec);
    void RenderFrameVulkan(float delta_sec);

    // Entrada táctil y teclado
    void OnTouchDown(int pointer_id, float x, float y);
    void OnTouchMove(int pointer_id, float x, float y);
    void OnTouchUp(int pointer_id, float x, float y);
    void OnPinchZoom(float scale_factor, float focus_x, float focus_y);
    void OnTextInput(const std::string& utf8_text);
    void OnKeyDown(int rml_key_id, int key_modifiers);
    bool OnBackPressed();

    // Consultas para Kotlin
    int GetFpsLimit() const { return m_fps_limit; }
    std::string GetPreferredRenderer() const { return m_preferred_renderer; }
    bool IsVulkanValidationEnabled() const { return m_vulkan_validation; }

private:
    struct ClauseState {
        std::string key;
        std::string label;
        double value = 0.0;
        double min_value = 0.0;
        double max_value = 100.0;
        double step = 1.0;
        std::string unit;
    };

    struct MapRect {
        int x = 0;
        int y = 0;
        int w = 0;
        int h = 0;
        bool valid = false;
    };

    struct LoadingStep {
        std::string stage_text;
        std::string detail_text;
        int progress_pct = 0;
        std::function<void()> work;
    };

    bool SetupRmlContext(Rml::RenderInterface* iface, int width, int height);
    void ApplyUiScale();
    void ApplyFontSizeClass();
    static float FontScaleFactor(const std::string& size_key);
    static std::string FontSizeDisplayName(const std::string& size_key);
    bool LoadAssetsAndFonts();
    bool LoadMapAssetsIntoRust(bool for_vulkan);
    bool LoadMapGlbStage(bool for_vulkan);
    void LoadMapWorldCountriesStage();
    void LoadMapPlayableStage(const std::string& cid);
    bool LoadShellDocument();
    void LoadLoadingOverlay();
    void BeginLoading(
        const std::string& title,
        const std::string& subtitle,
        const std::string& tip,
        std::vector<LoadingStep> steps,
        std::function<void()> on_done = nullptr
    );
    void UpdateLoadingOverlay(int pct, const std::string& stage, const std::string& detail);
    void HideLoadingOverlay();
    void TickLoading(float delta_sec);
    void QueueStartupLoading(bool for_vulkan);
    void NavigateWithLoading(
        const std::string& screen_id,
        bool push_history,
        const std::string& title,
        const std::string& stage,
        const std::string& tip
    );
    void NavigateTo(const std::string& screen_id, bool push_history = true);
    void MountScreenTemplate(const std::string& screen_id, bool push_history);
    void ReloadUiFromDisk();
    void UpdateChromeBars();
    void UpdateTopBarStats();
    void BindShellEvents();
    void BindScreenEvents(const std::string& screen_id);
    void ClearScreenListeners();
    void RetireListeners(std::vector<std::unique_ptr<ActionListener>>& vec);
    void FlushDeferredUiOps();
    void OnClick(const std::string& id, std::function<void(Rml::Event&)> fn);
    void OnChange(const std::string& id, std::function<void(Rml::Event&)> fn);
    void OnElementClick(Rml::Element* el, std::function<void(Rml::Event&)> fn);
    void OnElementChange(Rml::Element* el, std::function<void(Rml::Event&)> fn);
    void ReportFatalError(const std::string& title, const std::string& details);

    // Pantallas
    void RefreshActiveScreen();
    void RefreshTitleScreen();
    void RefreshNewGameScreen();
    void RefreshWorldMapScreen();
    void RefreshPartySetupScreen();
    void RefreshPartyScreen();
    void RefreshCalendarScreen();
    void RefreshParliamentScreen();
    void RefreshCandidatesScreen();
    void RefreshPresidentialTicketScreen();
    void RefreshLawsScreen();
    void RefreshCustomLawScreen();
    void RefreshLawDraftsScreen();
    void RefreshLawDiscussionScreen();
    void RefreshPresidencyScreen();
    void RefreshSettingsScreen();
    void RefreshConsoleScreen();

    // Helpers de dominio
    void PopulateIdeologySelects();
    void RebuildPartySetupPartiesList();
    void RebuildPartySetupMembersList();
    void UpdatePartySetupPreviews();
    void RandomizeCustomMember();
    void RandomizeNewPartyFounder();
    void SelectPartySwatch(int idx);
    void ConfirmCustomMember();
    void FoundCustomParty();
    void StartCountryAndOpenSetup(const std::string& country_id);
    void EnterNewGameWorld(const std::string& tip);
    void UpdateWorldMapInspector(const nlohmann::json& pick_obj);
    void PopulateCalendarSpeechTargets();
    void SyncChamberFromEngine();
    void UpdateChamberSeatInspector(const nlohmann::json& pick_obj);

    // Mapa 3D y Parlamento 3D
    MapRect GetMapViewportRect() const;
    bool IsPointInMapSlot(float x, float y) const;
    void RenderMapLayerGL();
    void RenderMapLayerVulkan(VkCommandBuffer cmd);
    bool EnsureChamberGlbLoaded(const std::string& layout_key, bool for_vulkan);
    bool EnsureDeputyGlbLoaded(bool for_vulkan);
    MapRect GetChamberViewportRect() const;
    bool IsPointInChamberSlot(float x, float y) const;
    void RenderChamberLayerGL();
    void RenderChamberLayerVulkan(VkCommandBuffer cmd);

    // Persistencia y utilidades
    void LoadGraphicsPrefs();
    void SaveGraphicsPrefs();
    bool SaveGameToDisk();
    bool LoadGameFromDisk();
    bool HasSaveFile() const;
    std::string ReadAssetText(const std::string& rel_path) const;
    std::vector<uint8_t> ReadAssetBytes(const std::string& rel_path) const;
    std::vector<uint8_t> ReadRawAssetBytes(const std::string& rel_path) const;
    bool EnsurePackOpen(const std::string& pack_asset_path, PulsoPack*& slot, bool& attempted) const;
    std::vector<uint8_t> ReadPackEntryBytes(PulsoPack* pack, const std::string& rel_path) const;
    std::vector<uint8_t> ReadZstdAssetBytes(const std::string& zst_rel_path) const;
    void CloseAssetPacks();
    void RefreshSummaryCache();
    void LoadDialogueTxtOverrides();
    void AdvanceSimulationTick(float delta_sec);

    Rml::Element* El(const std::string& id) const;
    void SetText(const std::string& id, const std::string& text);
    void SetInnerRml(const std::string& id, const std::string& rml);
    void SetVisible(const std::string& id, bool visible);
    void SetImageSrc(const std::string& id, const std::string& uri);
    std::string GetInputValue(const std::string& id) const;
    void SetInputValue(const std::string& id, const std::string& val);
    std::string GetSelectValue(const std::string& id) const;
    bool IsCheckboxChecked(const std::string& id) const;
    void SetCheckboxChecked(const std::string& id, bool checked);
    void SetButtonClass(const std::string& id, const std::string& active_cls, const std::string& inactive_cls, bool active);
    static std::string TakeRustString(char* ptr);
    static std::string EscapeXml(const std::string& s);
    static std::string UrlEncodeHash(const std::string& hex);
    static std::string FormatMoney(double amount);

    AAssetManager* m_asset_mgr = nullptr;
    mutable PulsoPack* m_data_pack = nullptr;
    mutable bool m_data_pack_attempted = false;
    mutable PulsoPack* m_parliament_pack = nullptr;
    mutable bool m_parliament_pack_attempted = false;
    std::string m_files_dir;
    std::string m_cache_dir;
    int m_width = 1280;
    int m_height = 720;
    float m_base_dp_ratio = 1.0f;
    float m_dp_ratio = 1.0f;
    std::string m_font_size = "medium";
    std::string m_selected_font_size = "medium";
    bool m_using_vulkan = false;
    bool m_render_ready = false;
    bool m_rml_initialized = false;
    bool m_map_assets_gl_loaded = false;
    bool m_map_assets_vk_loaded = false;
    bool m_map_gl_initialized = false;
    bool m_map_vk_initialized = false;
    bool m_chamber_gl_initialized = false;
    bool m_chamber_vk_initialized = false;
    std::string m_chamber_loaded_layout_gl;
    std::string m_chamber_loaded_layout_vk;
    std::string m_deputy_glb_state_gl;
    std::string m_deputy_glb_state_vk;
    bool m_in_game = false;
    bool m_paused = true;
    float m_speed = 1.0f;
    int m_fps_limit = 60;
    int m_selected_fps = 60;
    std::string m_preferred_renderer = "gles3";
    std::string m_selected_renderer = "gles3";
    bool m_vulkan_validation = true;
    bool m_selected_vk_validation = true;
    float m_tick_accum = 0.0f;
    int m_console_filter = -1;
    uint64_t m_last_log_version = 0;

    PulsoEngine* m_engine = nullptr;
    std::unique_ptr<RmlSystemAndroid> m_system_iface;
    std::unique_ptr<RmlFileAndroid> m_file_iface;
    std::unique_ptr<RmlRenderGLES3> m_render_gl;
    std::unique_ptr<VulkanContext> m_vk_ctx;
    std::unique_ptr<RmlRenderVK11> m_render_vk;
    Rml::Context* m_context = nullptr;
    Rml::ElementDocument* m_shell_doc = nullptr;

    std::vector<std::unique_ptr<ActionListener>> m_shell_listeners;
    std::vector<std::unique_ptr<ActionListener>> m_screen_listeners;
    std::vector<std::unique_ptr<ActionListener>> m_retired_listeners;
    std::vector<std::unique_ptr<std::vector<Rml::byte>>> m_font_buffers;
    int m_event_dispatch_depth = 0;
    bool m_has_pending_nav = false;
    std::string m_pending_nav_screen;
    bool m_pending_nav_push_history = false;
    bool m_pending_reload_ui = false;

    KeyboardCallback m_keyboard_cb;
    FpsLimitCallback m_fps_cb;
    CopyTextCallback m_copy_cb;
    RestartCallback m_restart_cb;
    FatalErrorCallback m_fatal_cb;

    std::string m_current_screen = "title";
    std::vector<std::string> m_history;
    std::string m_active_country_id = "MEX";
    std::string m_preview_country_id;
    std::string m_overlay_mode = "leader";
    std::string m_selected_state_id;
    nlohmann::json m_summary = nlohmann::json::object();
    nlohmann::json m_ideologies = nlohmann::json::array();
    nlohmann::json m_media_outlets = nlohmann::json::array();
    nlohmann::json m_voting_thresholds = nlohmann::json::array();
    nlohmann::json m_law_categories = nlohmann::json::array();
    nlohmann::json m_law_catalog = nlohmann::json::array();
    nlohmann::json m_playable_jsons = nlohmann::json::object();

    // Estado del calendario y discursos en medios
    int64_t m_calendar_month_offset = 0;
    uint64_t m_calendar_selected_day = 1;
    bool m_calendar_day_initialized = false;
    std::string m_calendar_action_kind = "encourage_vote";

    std::string m_setup_selected_party_id;
    int m_setup_custom_seed = 40271;
    int m_setup_founder_seed = 80519;
    std::string m_setup_new_color_hex = "#2B6E5B";
    bool m_setup_mode_create = false;
    bool m_setup_sub_custom = false;

    std::string m_editing_base_law_id;
    std::string m_editing_category = "economia";
    std::string m_editing_law_type = "normal";
    std::string m_editing_voting_threshold = "absolute_majority";
    std::vector<ClauseState> m_editing_clauses;
    bool m_updating_law_form = false;
    std::string m_selected_law_category = "all";
    int64_t m_selected_drafter_id = 0;
    int64_t m_selected_committee_member_id = 0;
    int64_t m_selected_presenter_id = 0;
    bool m_last_discussion_active = false;

    // Constructor de leyes personalizadas con sacrificio obligatorio
    nlohmann::json m_custom_law_options = nlohmann::json::array();
    std::string m_custom_law_category = "robo";
    std::string m_custom_law_type = "normal";
    std::string m_custom_law_threshold = "absolute_majority";
    std::string m_custom_law_title;
    std::string m_custom_law_summary;
    int64_t m_custom_law_drafter_id = 0;
    std::vector<std::string> m_custom_law_benefits;
    std::vector<std::string> m_custom_law_sacrifices;

    int m_map_pointer_id = -1;
    float m_map_down_x = 0.0f;
    float m_map_down_y = 0.0f;
    float m_map_last_x = 0.0f;
    float m_map_last_y = 0.0f;
    bool m_map_dragging = false;

    // Estado y gestos del Parlamento 3D
    std::string m_chamber_kind = "lower";
    std::string m_chamber_layout_override;
    std::string m_chamber_current_layout = "semicircle";
    std::string m_chamber_selected_bill_id;
    int m_chamber_selected_seat = -1;
    int m_chamber_pointer_id = -1;
    float m_chamber_down_x = 0.0f;
    float m_chamber_down_y = 0.0f;
    float m_chamber_last_x = 0.0f;
    float m_chamber_last_y = 0.0f;
    bool m_chamber_dragging = false;

    // Estado de la pantalla de carga por etapas (evita picos de CPU/calor en móvil)
    bool m_loading_active = false;
    bool m_loading_frame_shown = false;
    float m_loading_cooldown = 0.0f;
    std::vector<LoadingStep> m_loading_steps;
    size_t m_loading_index = 0;
    std::function<void()> m_loading_on_done;
    std::string m_loading_title;
    std::string m_loading_subtitle;
    std::string m_loading_tip;
    std::string m_loading_stage_text;
    std::string m_loading_detail_text;
    int m_loading_pct = 0;
};

#endif // APP_CONTROLLER_H
