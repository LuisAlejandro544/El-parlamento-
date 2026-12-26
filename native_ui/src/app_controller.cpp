/*
 * Implementación del núcleo del controlador nativo (C++ / RmlUi 6.2 + Rust FFI) para Pulso Cívico.
 *
 * Propósito y lógica:
 * - Administra ambos backends gráficos reales seleccionables desde Ajustes:
 *     1) OpenGL ES 3.0 (`RmlRenderGLES3` + Rust `glow`)
 *     2) Vulkan 1.1 (`VulkanContext` + `RmlRenderVK11` + Rust `ash 0.38` + Khronos Validation)
 * - Gestiona el shell RmlUi, navegación segura entre las 12 pantallas `.rml`, diferimiento de
 *   eventos (`RetireListeners` / `FlushDeferredUiOps`), ciclo de render y entrada táctil/teclado.
 * - La lógica específica se delega en:
 *     - `app_fonts_storage.cpp`: fuentes, carga `.glb`, guardado/carga y helpers DOM.
 *     - `app_screens_lobby.cpp`: título, nuevo juego, setup de partido, ajustes y consola.
 *     - `app_screens_game.cpp`: mapa, partido, parlamento 3D, candidatos, leyes y presidencia.
 */

#include "app_controller.h"
#include "app_internal.h"
#include "crash_guard.h"
#include "generated_spv.h"
#include "log_manager.h"

#include <GLES3/gl3.h>
#include <RmlUi/Core/Core.h>
#include <RmlUi/Core/Element.h>
#include <RmlUi/Core/Factory.h>
#include <RmlUi/Core/Input.h>
#include <RmlUi/Core/Types.h>

#include <algorithm>
#include <cmath>
#include <cstdlib>

using namespace app_internal;

AppController::AppController() = default;

AppController::~AppController() {
    Shutdown();
}

void AppController::SetKeyboardCallback(KeyboardCallback cb) {
    m_keyboard_cb = std::move(cb);
    if (m_system_iface) {
        m_system_iface->SetKeyboardCallback(m_keyboard_cb);
    }
}

void AppController::SetFpsLimitCallback(FpsLimitCallback cb) {
    m_fps_cb = std::move(cb);
}

void AppController::SetCopyTextCallback(CopyTextCallback cb) {
    m_copy_cb = std::move(cb);
}

void AppController::SetRestartCallback(RestartCallback cb) {
    m_restart_cb = std::move(cb);
}

void AppController::SetFatalErrorCallback(FatalErrorCallback cb) {
    m_fatal_cb = std::move(cb);
}

void AppController::ReportFatalError(const std::string& title, const std::string& details) {
    LogManager::Instance().Log(LogLevel::Error, "Fatal", title + ": " + details);
    std::string full_details = details + "\n\n--- Últimos registros ---\n" + LogManager::Instance().ExportPlainText(120);
    if (!m_files_dir.empty()) {
        CrashGuard::WriteReport(m_files_dir, title, full_details);
    }
    if (m_fatal_cb) {
        m_fatal_cb(title, full_details);
    }
}

void AppController::InitEngine(AAssetManager* asset_mgr, const std::string& files_dir, const std::string& cache_dir) {
    m_asset_mgr = asset_mgr;
    m_files_dir = files_dir;
    m_cache_dir = cache_dir;

    EnsureDir(m_files_dir + "/saves");
    EnsureDir(m_files_dir + "/mods");
    EnsureDir(m_files_dir + "/mods/lua_scripts");
    EnsureDir(m_files_dir + "/mods/ui");
    EnsureDir(m_files_dir + "/mods/dialogues");
    if (!m_cache_dir.empty()) {
        EnsureDir(m_cache_dir + "/vulkan");
        EnsureDir(m_cache_dir + "/gles_shaders");
        EnsureDir(m_cache_dir + "/map_cache");
    }

    pulso_set_log_callback(&RustLogBridge);

    if (!m_engine) {
        m_engine = pulso_engine_create();
        std::string info = TakeRustString(pulso_get_engine_info());
        LogManager::Instance().Log(LogLevel::Info, "Controller", "Motor Rust iniciado: " + info);
    }
    if (m_engine) {
        pulso_set_cache_dir(m_engine, m_cache_dir.c_str());
    }

    if (m_ideologies.empty()) {
        std::string cat = TakeRustString(pulso_get_ideology_catalog_json());
        m_ideologies = ParseJsonSafe(cat, nlohmann::json::array());
    }
    LoadDialogueTxtOverrides();

    LoadGraphicsPrefs();

    if (!m_system_iface) {
        m_system_iface = std::make_unique<RmlSystemAndroid>();
        m_system_iface->SetKeyboardCallback(m_keyboard_cb);
    }
    if (!m_file_iface) {
        m_file_iface = std::make_unique<RmlFileAndroid>(m_asset_mgr, m_files_dir);
    } else {
        m_file_iface->SetAssetManager(m_asset_mgr);
        m_file_iface->SetInternalFilesDir(m_files_dir);
    }
    if (!m_render_gl) {
        m_render_gl = std::make_unique<RmlRenderGLES3>();
    }
    m_render_gl->SetCacheDir(m_cache_dir);
    if (!m_vk_ctx) {
        m_vk_ctx = std::make_unique<VulkanContext>();
    }
    m_vk_ctx->SetCacheDir(m_cache_dir);
    if (!m_render_vk) {
        m_render_vk = std::make_unique<RmlRenderVK11>();
    }

    // Precarga los JSON de países jugables desde assets para iniciar partidas al instante.
    if (m_playable_jsons.empty() && m_asset_mgr) {
        for (const char* cid : kPlayableIds) {
            std::string rel = std::string("data/map/playable/") + cid + ".json";
            std::string txt = ReadAssetText(rel);
            if (!txt.empty()) {
                m_playable_jsons[cid] = txt;
            }
        }
    }
}

float AppController::FontScaleFactor(const std::string& size_key) {
    if (size_key == "small") return 0.96f;
    if (size_key == "large") return 1.04f;
    return 1.0f;
}

std::string AppController::FontSizeDisplayName(const std::string& size_key) {
    if (size_key == "small") return "Pequeño";
    if (size_key == "large") return "Grande";
    return "Mediano";
}

void AppController::ApplyFontSizeClass() {
    if (auto* root = El("shell-root")) {
        root->SetClass("font-sm", m_font_size == "small");
        root->SetClass("font-md", m_font_size != "small" && m_font_size != "large");
        root->SetClass("font-lg", m_font_size == "large");
    }
}

void AppController::ApplyUiScale() {
    m_base_dp_ratio = std::max(
        0.75f,
        std::min(static_cast<float>(m_width) / 1280.0f, static_cast<float>(m_height) / 720.0f)
    );
    // La geometría se mantiene estable y el selector Pequeño/Mediano/Grande
    // ajusta principalmente las clases tipográficas (.font-sm/.font-md/.font-lg).
    m_dp_ratio = m_base_dp_ratio;
    if (m_context) {
        m_context->SetDimensions(Rml::Vector2i(m_width, m_height));
        m_context->SetDensityIndependentPixelRatio(m_dp_ratio);
    }
    ApplyFontSizeClass();
}

bool AppController::SetupRmlContext(Rml::RenderInterface* iface, int width, int height) {
    m_width = std::max(1, width);
    m_height = std::max(1, height);

    if (m_rml_initialized) {
        ClearScreenListeners();
        RetireListeners(m_shell_listeners);
        if (m_shell_doc) {
            m_shell_doc->Close();
            m_shell_doc = nullptr;
        }
        if (m_context) {
            Rml::RemoveContext(m_context->GetName());
            m_context = nullptr;
        }
        Rml::Shutdown();
        m_rml_initialized = false;
        m_retired_listeners.clear();
        m_font_buffers.clear();
    }

    Rml::SetSystemInterface(m_system_iface.get());
    Rml::SetFileInterface(m_file_iface.get());
    Rml::SetRenderInterface(iface);

    if (!Rml::Initialise()) {
        LogManager::Instance().Log(LogLevel::Error, "RmlUi", "Fallo en Rml::Initialise()");
        return false;
    }
    m_rml_initialized = true;

    LoadAssetsAndFonts();

    m_context = Rml::CreateContext("main", Rml::Vector2i(m_width, m_height));
    if (!m_context) {
        LogManager::Instance().Log(LogLevel::Error, "RmlUi", "Fallo creando contexto principal RmlUi.");
        return false;
    }
    ApplyUiScale();
    return true;
}

bool AppController::InitGL(int width, int height) {
    CrashGuard::SetBreadcrumb("InitGL");
    m_using_vulkan = false;
    m_render_ready = false;

    m_render_gl->SetCacheDir(m_cache_dir);
    if (!m_render_gl->InitGL()) {
        ReportFatalError("Error inicializando OpenGL ES 3.0", "No se pudo inicializar RmlRenderGLES3 en el contexto EGL.");
        return false;
    }
    m_render_gl->SetViewport(std::max(1, width), std::max(1, height));
    m_render_gl->RegisterCustomSvg(
        "chevron_down",
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"32\" height=\"32\" viewBox=\"0 0 32 32\">"
        "<path d=\"M9 12.5L16 19.5L23 12.5\" fill=\"none\" stroke=\"#1F3448\" stroke-width=\"2.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>"
        "</svg>"
    );
    m_render_gl->RegisterCustomSvg(
        "check_white",
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"32\" height=\"32\" viewBox=\"0 0 32 32\">"
        "<path d=\"M7 16.5L13 22.5L25 10\" fill=\"none\" stroke=\"#FFFFFF\" stroke-width=\"3.2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>"
        "</svg>"
    );

    if (!SetupRmlContext(m_render_gl.get(), width, height)) {
        ReportFatalError("Error inicializando RmlUi 6.2 (GLES3)", "Fallo al crear el contexto RmlUi sobre OpenGL ES 3.0.");
        return false;
    }

    // Inicializa el renderizador OpenGL ES 3.0 en Rust (glow) sobre el mismo contexto EGL.
    if (m_engine) {
        m_map_gl_initialized = pulso_map_init_gl(m_engine);
        if (!m_map_gl_initialized) {
            LogManager::Instance().Log(LogLevel::Warn, "Controller", "pulso_map_init_gl devolvió false; el mapa 3D podría no renderizar.");
        } else {
            m_map_assets_gl_loaded = false;
        }
        m_chamber_gl_initialized = pulso_chamber_init_gl(m_engine);
        m_chamber_loaded_layout_gl.clear();
        m_deputy_glb_state_gl.clear();
        if (!m_chamber_gl_initialized) {
            LogManager::Instance().Log(LogLevel::Warn, "Controller", "pulso_chamber_init_gl devolvió false; la sala 3D podría no renderizar.");
        }
    }

    m_render_ready = true;
    LogManager::Instance().Log(LogLevel::Info, "Controller", "Backend activo: OpenGL ES 3.0 (Rust glow + RmlUi 6.2).");
    LoadShellDocument();
    QueueStartupLoading(false);
    return true;
}

bool AppController::InitVulkan(ANativeWindow* window, int width, int height) {
    CrashGuard::SetBreadcrumb("InitVulkan");
    m_using_vulkan = true;
    m_render_ready = false;
    DestroyVulkan();

    m_width = std::max(1, width);
    m_height = std::max(1, height);

    m_vk_ctx->SetCacheDir(m_cache_dir);
    std::string err;
    if (!m_vk_ctx->Init(window, m_vulkan_validation, err)) {
        ReportFatalError(
            "Error inicializando Vulkan 1.1",
            err.empty() ? "No se pudo crear la instancia o el dispositivo Vulkan 1.1." : err
        );
        return false;
    }

    if (!m_render_vk->Init(m_vk_ctx.get(), err)) {
        ReportFatalError("Error inicializando RmlUi 6.2 (Vulkan 1.1)", err);
        DestroyVulkan();
        return false;
    }
    m_render_vk->RegisterCustomSvg(
        "chevron_down",
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"32\" height=\"32\" viewBox=\"0 0 32 32\">"
        "<path d=\"M9 12.5L16 19.5L23 12.5\" fill=\"none\" stroke=\"#1F3448\" stroke-width=\"2.8\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>"
        "</svg>"
    );
    m_render_vk->RegisterCustomSvg(
        "check_white",
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"32\" height=\"32\" viewBox=\"0 0 32 32\">"
        "<path d=\"M7 16.5L13 22.5L25 10\" fill=\"none\" stroke=\"#FFFFFF\" stroke-width=\"3.2\" stroke-linecap=\"round\" stroke-linejoin=\"round\"/>"
        "</svg>"
    );
    m_render_vk->SetViewport(
        static_cast<int>(m_vk_ctx->GetExtent().width),
        static_cast<int>(m_vk_ctx->GetExtent().height)
    );

    if (!SetupRmlContext(
        m_render_vk.get(),
        static_cast<int>(m_vk_ctx->GetExtent().width),
        static_cast<int>(m_vk_ctx->GetExtent().height)
    )) {
        ReportFatalError("Error creando contexto RmlUi (Vulkan 1.1)", "Fallo en SetupRmlContext para Vulkan 1.1.");
        DestroyVulkan();
        return false;
    }

    // Inicializa el renderizador Vulkan 1.1 en Rust (ash 0.38) compartiendo handles C++.
    if (m_engine) {
        std::string vk_res = TakeRustString(pulso_map_init_vk(
            m_engine,
            reinterpret_cast<const void*>(m_vk_ctx->GetInstanceProcAddrFn()),
            static_cast<uint64_t>(reinterpret_cast<uintptr_t>(m_vk_ctx->GetInstance())),
            static_cast<uint64_t>(reinterpret_cast<uintptr_t>(m_vk_ctx->GetPhysicalDevice())),
            static_cast<uint64_t>(reinterpret_cast<uintptr_t>(m_vk_ctx->GetDevice())),
            VkHandleToU64(m_vk_ctx->GetRenderPass()),
            VkHandleToU64(m_vk_ctx->GetPipelineCache()),
            kSpvMapGlbVert,
            kSpvMapGlbVertSize,
            kSpvMapGlbFrag,
            kSpvMapGlbFragSize
        ));
        if (vk_res == "OK") {
            m_map_vk_initialized = true;
            m_map_assets_vk_loaded = false;
        } else {
            m_map_vk_initialized = false;
            LogManager::Instance().Log(LogLevel::Error, "RustVK", "Fallo inicializando mapa Vulkan: " + vk_res);
            ReportFatalError("Error inicializando mapa 3D en Rust (Vulkan 1.1)", vk_res);
            DestroyVulkan();
            return false;
        }

        std::string ch_res = TakeRustString(pulso_chamber_init_vk(
            m_engine,
            reinterpret_cast<const void*>(m_vk_ctx->GetInstanceProcAddrFn()),
            static_cast<uint64_t>(reinterpret_cast<uintptr_t>(m_vk_ctx->GetInstance())),
            static_cast<uint64_t>(reinterpret_cast<uintptr_t>(m_vk_ctx->GetPhysicalDevice())),
            static_cast<uint64_t>(reinterpret_cast<uintptr_t>(m_vk_ctx->GetDevice())),
            VkHandleToU64(m_vk_ctx->GetRenderPass()),
            VkHandleToU64(m_vk_ctx->GetPipelineCache()),
            kSpvMapGlbVert,
            kSpvMapGlbVertSize,
            kSpvMapGlbFrag,
            kSpvMapGlbFragSize
        ));
        if (ch_res == "OK") {
            m_chamber_vk_initialized = true;
            m_chamber_loaded_layout_vk.clear();
            m_deputy_glb_state_vk.clear();
        } else {
            m_chamber_vk_initialized = false;
            LogManager::Instance().Log(LogLevel::Error, "RustVK", "Fallo inicializando parlamento 3D Vulkan: " + ch_res);
            ReportFatalError("Error inicializando parlamento 3D en Rust (Vulkan 1.1)", ch_res);
            DestroyVulkan();
            return false;
        }
    }

    m_render_ready = true;
    LogManager::Instance().Log(
        LogLevel::Vulkan,
        "Controller",
        "Backend activo: Vulkan 1.1 (" + m_vk_ctx->GetGpuName() +
        (m_vk_ctx->IsValidationActive() ? ", Khronos Validation ACTIVA)" : ", Khronos Validation inactiva)")
    );
    LoadShellDocument();
    QueueStartupLoading(true);
    return true;
}

void AppController::Resize(int width, int height) {
    m_width = std::max(1, width);
    m_height = std::max(1, height);
    if (m_render_gl) m_render_gl->SetViewport(m_width, m_height);
    ApplyUiScale();
}

void AppController::ResizeVulkan(int width, int height) {
    if (!m_vk_ctx || !m_vk_ctx->IsReady()) return;
    std::string err;
    if (!m_vk_ctx->RecreateSwapchain(width, height, err)) {
        LogManager::Instance().Log(LogLevel::Warn, "Vulkan11", "Fallo recreando swapchain: " + err);
        return;
    }
    m_width = static_cast<int>(m_vk_ctx->GetExtent().width);
    m_height = static_cast<int>(m_vk_ctx->GetExtent().height);
    if (m_render_vk) m_render_vk->SetViewport(m_width, m_height);
    ApplyUiScale();
}

void AppController::DestroyGL() {
    if (!m_using_vulkan) {
        m_render_ready = false;
    }
    m_map_gl_initialized = false;
    m_map_assets_gl_loaded = false;
    m_chamber_gl_initialized = false;
    m_chamber_loaded_layout_gl.clear();
    m_deputy_glb_state_gl.clear();
    if (m_render_gl) {
        m_render_gl->DestroyGL();
    }
}

void AppController::DestroyVulkan() {
    if (m_using_vulkan) {
        m_render_ready = false;
    }
    m_map_vk_initialized = false;
    m_map_assets_vk_loaded = false;
    m_chamber_vk_initialized = false;
    m_chamber_loaded_layout_vk.clear();
    m_deputy_glb_state_vk.clear();
    if (m_vk_ctx && m_vk_ctx->IsReady()) {
        m_vk_ctx->WaitIdle();
    }
    if (m_rml_initialized && m_using_vulkan) {
        ClearScreenListeners();
        RetireListeners(m_shell_listeners);
        if (m_shell_doc) {
            m_shell_doc->Close();
            m_shell_doc = nullptr;
        }
        if (m_context) {
            Rml::RemoveContext(m_context->GetName());
            m_context = nullptr;
        }
        Rml::Shutdown();
        m_rml_initialized = false;
        m_retired_listeners.clear();
        m_font_buffers.clear();
    }
    if (m_engine) {
        pulso_chamber_destroy_vk(m_engine);
        pulso_map_destroy_vk(m_engine);
    }
    if (m_render_vk) {
        m_render_vk->Destroy();
    }
    if (m_vk_ctx) {
        m_vk_ctx->Destroy();
    }
}

void AppController::Shutdown() {
    m_render_ready = false;
    ClearScreenListeners();
    RetireListeners(m_shell_listeners);
    if (m_shell_doc) {
        m_shell_doc->Close();
        m_shell_doc = nullptr;
    }
    if (m_context) {
        Rml::RemoveContext(m_context->GetName());
        m_context = nullptr;
    }
    if (m_rml_initialized) {
        Rml::Shutdown();
        m_rml_initialized = false;
    }
    m_retired_listeners.clear();
    m_font_buffers.clear();
    if (m_engine) {
        pulso_chamber_destroy_vk(m_engine);
        pulso_map_destroy_vk(m_engine);
    }
    if (m_render_vk) {
        m_render_vk->Destroy();
    }
    if (m_vk_ctx) {
        m_vk_ctx->Destroy();
    }
    if (m_render_gl) {
        m_render_gl->DestroyGL();
    }
    CloseAssetPacks();
    if (m_engine) {
        pulso_engine_destroy(m_engine);
        m_engine = nullptr;
    }
}

bool AppController::LoadShellDocument() {
    if (!m_context) return false;
    ClearScreenListeners();
    RetireListeners(m_shell_listeners);
    if (m_shell_doc) {
        m_shell_doc->Close();
        m_shell_doc = nullptr;
    }

    m_shell_doc = m_context->LoadDocument("shell.rml");
    if (!m_shell_doc) {
        LogManager::Instance().Log(LogLevel::Error, "RmlUi", "No se pudo cargar shell.rml");
        return false;
    }
    m_shell_doc->Show();
    ApplyFontSizeClass();
    LoadLoadingOverlay();
    BindShellEvents();
    return true;
}

void AppController::LoadLoadingOverlay() {
    if (!m_shell_doc) return;
    std::string rel = "screens/loading_screen.rml";
    std::string rml_body;
    if (!m_files_dir.empty()) {
        rml_body = ReadDiskFile(m_files_dir + "/mods/ui/" + rel);
    }
    if (rml_body.empty()) {
        rml_body = ReadAssetText("ui/" + rel);
    }
    if (!rml_body.empty()) {
        SetInnerRml("loading-overlay", rml_body);
    }
}

void AppController::UpdateLoadingOverlay(int pct, const std::string& stage, const std::string& detail) {
    int clamped = std::clamp(pct, 2, 100);
    m_loading_pct = clamped;
    m_loading_stage_text = stage;
    m_loading_detail_text = detail;
    SetText("ld-title", m_loading_title);
    SetText("ld-subtitle", m_loading_subtitle);
    SetText("ld-stage", stage);
    SetText("ld-detail", detail);
    SetText("ld-tip", m_loading_tip);
    SetText("ld-pct", std::to_string(clamped) + "%");
    if (auto* fill = El("ld-fill")) {
        fill->SetAttribute("style", "width: " + std::to_string(clamped) + "%;");
    }
}

void AppController::HideLoadingOverlay() {
    m_loading_active = false;
    m_loading_frame_shown = false;
    m_loading_cooldown = 0.0f;
    m_loading_steps.clear();
    m_loading_index = 0;
    m_loading_on_done = nullptr;
    SetVisible("loading-overlay", false);
}

void AppController::BeginLoading(
    const std::string& title,
    const std::string& subtitle,
    const std::string& tip,
    std::vector<LoadingStep> steps,
    std::function<void()> on_done
) {
    m_loading_title = title.empty() ? "PULSO CÍVICO" : title;
    m_loading_subtitle = subtitle.empty() ? "Carga progresiva optimizada para móvil" : subtitle;
    m_loading_tip = tip.empty()
        ? "Consejo: ajusta el tamaño de letra y el límite de FPS en Ajustes."
        : tip;
    m_loading_steps = std::move(steps);
    m_loading_index = 0;
    m_loading_on_done = std::move(on_done);
    m_loading_active = true;
    m_loading_frame_shown = false;
    m_loading_cooldown = 0.03f;
    m_map_pointer_id = -1;
    m_map_dragging = false;
    m_chamber_pointer_id = -1;
    m_chamber_dragging = false;

    SetVisible("loading-overlay", true);
    if (!m_loading_steps.empty()) {
        const auto& first = m_loading_steps.front();
        UpdateLoadingOverlay(first.progress_pct, first.stage_text, first.detail_text);
    } else {
        UpdateLoadingOverlay(100, "Listo", "Abriendo pantalla...");
    }
}

void AppController::TickLoading(float delta_sec) {
    if (!m_loading_active) return;

    // Permite dibujar primero la pantalla de carga antes de ejecutar el siguiente paso pesado.
    if (!m_loading_frame_shown) {
        m_loading_frame_shown = true;
        return;
    }

    if (m_loading_cooldown > 0.0f) {
        m_loading_cooldown -= std::min(delta_sec, 0.05f);
        return;
    }

    if (m_loading_index < m_loading_steps.size()) {
        auto step = m_loading_steps[m_loading_index];
        UpdateLoadingOverlay(step.progress_pct, step.stage_text, step.detail_text);
        if (step.work) {
            step.work();
        }
        ++m_loading_index;
        m_loading_cooldown = 0.05f;
        m_loading_frame_shown = false;
        return;
    }

    auto done_cb = std::move(m_loading_on_done);
    HideLoadingOverlay();
    if (done_cb) {
        done_cb();
    }
}

void AppController::QueueStartupLoading(bool for_vulkan) {
    std::string target_screen = m_current_screen.empty() ? "title" : m_current_screen;
    std::string backend_label = for_vulkan ? "Vulkan 1.1" : "OpenGL ES 3.0";
    std::vector<LoadingStep> steps;

    steps.push_back({
        "Iniciando motor gráfico (" + backend_label + ")",
        "Preparando contexto, fuentes y cachés locales...",
        15,
        nullptr
    });

    if (m_engine && ((for_vulkan && m_map_vk_initialized) || (!for_vulkan && m_map_gl_initialized))) {
        steps.push_back({
            "Cargando caché del mapa 3D (.glb)",
            "Construyendo mallas base de continentes y países",
            36,
            [this, for_vulkan]() { LoadMapGlbStage(for_vulkan); }
        });
        steps.push_back({
            "Cargando fronteras mundiales",
            "Preparando índice táctil del mapa",
            58,
            [this]() { LoadMapWorldCountriesStage(); }
        });
        steps.push_back({
            "Cargando caché de países jugables",
            "Límites de México, Argentina y Colombia (sin generar personas)",
            76,
            [this]() {
                for (const char* cid : kPlayableIds) {
                    LoadMapPlayableStage(cid);
                }
            }
        });
    }

    if (for_vulkan) {
        steps.push_back({
            "Guardando caché de shaders Vulkan",
            "Acelera los próximos arranques en este dispositivo",
            88,
            [this]() {
                if (m_vk_ctx) m_vk_ctx->SavePipelineCache();
            }
        });
    }

    steps.push_back({
        "Preparando menú principal",
        "Montando interfaz y aplicando tipografía",
        96,
        [this, target_screen]() {
            MountScreenTemplate(target_screen, false);
            RefreshActiveScreen();
        }
    });

    steps.push_back({
        "Motor y cachés listos",
        "Abriendo menú principal...",
        100,
        nullptr
    });

    BeginLoading(
        "PULSO CÍVICO",
        "Iniciando motor y cachés locales",
        "Consejo: las personas, partidos y candidatos se generan al iniciar una nueva partida.",
        std::move(steps)
    );
}

void AppController::NavigateWithLoading(
    const std::string& screen_id,
    bool push_history,
    const std::string& title,
    const std::string& stage,
    const std::string& tip
) {
    if (!m_shell_doc) return;
    if (screen_id == m_current_screen && !m_loading_active) return;

    std::vector<LoadingStep> steps = {
        {
            stage,
            "Montando diseño de pantalla...",
            42,
            [this, screen_id, push_history]() { MountScreenTemplate(screen_id, push_history); }
        },
        {
            "Actualizando datos y gráficos",
            "Sincronizando estado con Rust y Lua 5.5.1",
            88,
            [this]() { RefreshActiveScreen(); }
        }
    };

    BeginLoading(
        title.empty() ? "PULSO CÍVICO" : title,
        "Carga progresiva optimizada para móvil",
        tip,
        std::move(steps)
    );
}

void AppController::ReloadUiFromDisk() {
    if (!m_context) return;
    if (m_event_dispatch_depth > 0) {
        m_pending_reload_ui = true;
        return;
    }
    Rml::Factory::ClearStyleSheetCache();
    Rml::Factory::ClearTemplateCache();
    LoadDialogueTxtOverrides();
    LoadShellDocument();
    NavigateTo(m_current_screen, false);
    if (m_current_screen == "settings") {
        SetText("st-status", "UI RmlUi recargada desde mods/ui (o assets base).");
    }
    LogManager::Instance().Log(LogLevel::Info, "ModsUI", "Interfaz RmlUi recargada desde disco/assets.");
}

void AppController::RetireListeners(std::vector<std::unique_ptr<ActionListener>>& vec) {
    for (auto& listener : vec) {
        if (listener) {
            listener->Deactivate();
            m_retired_listeners.push_back(std::move(listener));
        }
    }
    vec.clear();
}

void AppController::ClearScreenListeners() {
    RetireListeners(m_screen_listeners);
}

void AppController::FlushDeferredUiOps() {
    if (m_event_dispatch_depth > 0) return;

    if (m_pending_reload_ui) {
        m_pending_reload_ui = false;
        m_has_pending_nav = false;
        ReloadUiFromDisk();
    } else if (m_has_pending_nav) {
        m_has_pending_nav = false;
        std::string target = std::move(m_pending_nav_screen);
        bool push = m_pending_nav_push_history;
        m_pending_nav_screen.clear();
        NavigateTo(target, push);
    }

    if (m_event_dispatch_depth == 0) {
        m_retired_listeners.clear();
    }
}

void AppController::OnElementClick(Rml::Element* el, std::function<void(Rml::Event&)> fn) {
    if (!el) return;
    std::string id = el->GetId();
    auto wrapped = [cb = std::move(fn), id](Rml::Event& ev) {
        std::string crumb = id.empty() ? "click:elemento" : ("click:" + id);
        CrashGuard::SetBreadcrumb(crumb.c_str());
        cb(ev);
    };
    auto listener = std::make_unique<ActionListener>(std::move(wrapped), &m_event_dispatch_depth);
    el->AddEventListener(Rml::EventId::Click, listener.get());
    m_screen_listeners.push_back(std::move(listener));
}

void AppController::OnElementChange(Rml::Element* el, std::function<void(Rml::Event&)> fn) {
    if (!el) return;
    auto listener = std::make_unique<ActionListener>(std::move(fn), &m_event_dispatch_depth);
    el->AddEventListener(Rml::EventId::Change, listener.get());
    m_screen_listeners.push_back(std::move(listener));
}

void AppController::OnClick(const std::string& id, std::function<void(Rml::Event&)> fn) {
    OnElementClick(El(id), std::move(fn));
}

void AppController::OnChange(const std::string& id, std::function<void(Rml::Event&)> fn) {
    OnElementChange(El(id), std::move(fn));
}

void AppController::BindShellEvents() {
    auto add_shell_click = [this](const std::string& id, std::function<void(Rml::Event&)> fn) {
        if (Rml::Element* el = El(id)) {
            auto listener = std::make_unique<ActionListener>(std::move(fn), &m_event_dispatch_depth);
            el->AddEventListener(Rml::EventId::Click, listener.get());
            m_shell_listeners.push_back(std::move(listener));
        }
    };

    add_shell_click("lbl-date", [this](Rml::Event&) {
        m_paused = true;
        if (m_engine) pulso_set_time_control(m_engine, true, m_speed);
        UpdateTopBarStats();
    });
    add_shell_click("btn-pause", [this](Rml::Event&) {
        m_paused = true;
        if (m_engine) pulso_set_time_control(m_engine, m_paused, m_speed);
        UpdateTopBarStats();
    });
    add_shell_click("btn-1x", [this](Rml::Event&) {
        m_paused = false;
        m_speed = 1.0f;
        if (m_engine) pulso_set_time_control(m_engine, m_paused, m_speed);
        UpdateTopBarStats();
    });
    add_shell_click("btn-2x", [this](Rml::Event&) {
        m_paused = false;
        m_speed = 2.0f;
        if (m_engine) pulso_set_time_control(m_engine, m_paused, m_speed);
        UpdateTopBarStats();
    });
    add_shell_click("btn-5x", [this](Rml::Event&) {
        m_paused = false;
        m_speed = 5.0f;
        if (m_engine) pulso_set_time_control(m_engine, m_paused, m_speed);
        UpdateTopBarStats();
    });

    const char* tabs[7] = { "world_map", "party", "calendar", "parliament", "laws", "presidency", "settings" };
    for (const char* tab : tabs) {
        std::string tab_id(tab);
        add_shell_click("nav-" + tab_id, [this, tab_id](Rml::Event&) {
            NavigateTo(tab_id, true);
        });
    }
}

void AppController::MountScreenTemplate(const std::string& screen_id, bool push_history) {
    if (!m_shell_doc) return;
    if (push_history && screen_id != m_current_screen && !m_current_screen.empty()) {
        m_history.push_back(m_current_screen);
        if (m_history.size() > 24) m_history.erase(m_history.begin());
    }
    m_current_screen = screen_id;
    std::string nav_crumb = "screen:" + screen_id;
    CrashGuard::SetBreadcrumb(nav_crumb.c_str());

    ClearScreenListeners();
    m_map_pointer_id = -1;
    m_map_dragging = false;
    m_chamber_pointer_id = -1;
    m_chamber_dragging = false;

    std::string rel = ScreenFilePath(screen_id);
    std::string rml_body;

    if (!m_files_dir.empty()) {
        rml_body = ReadDiskFile(m_files_dir + "/mods/ui/" + rel);
    }
    if (rml_body.empty()) {
        rml_body = ReadAssetText("ui/" + rel);
    }

    SetInnerRml("content-host", rml_body);
    ApplyFontSizeClass();
    UpdateChromeBars();
    BindScreenEvents(screen_id);

    if (m_engine) {
        if (screen_id == "new_game") {
            pulso_map_set_preview_mode(m_engine, true);
            if (!m_preview_country_id.empty()) {
                pulso_map_set_preview_highlight(m_engine, m_preview_country_id.c_str());
            } else {
                pulso_map_focus_americas(m_engine);
            }
        } else if (screen_id == "world_map") {
            pulso_map_set_preview_mode(m_engine, false);
            pulso_map_set_overlay_mode(m_engine, m_overlay_mode.c_str());
            pulso_map_focus_active_country(m_engine);
        }
    }
}

void AppController::NavigateTo(const std::string& screen_id, bool push_history) {
    if (!m_shell_doc) return;
    if (m_event_dispatch_depth > 0) {
        m_has_pending_nav = true;
        m_pending_nav_screen = screen_id;
        m_pending_nav_push_history = push_history;
        return;
    }
    MountScreenTemplate(screen_id, push_history);
    RefreshActiveScreen();
    if (m_event_dispatch_depth == 0) {
        m_retired_listeners.clear();
    }
}

void AppController::UpdateChromeBars() {
    bool show_bars = m_in_game &&
        (m_current_screen == "world_map" ||
         m_current_screen == "party" ||
         m_current_screen == "calendar" ||
         m_current_screen == "parliament" ||
         m_current_screen == "candidates" ||
         m_current_screen == "presidential_ticket" ||
         m_current_screen == "laws" ||
         m_current_screen == "custom_law" ||
         m_current_screen == "law_drafts" ||
         m_current_screen == "law_discussion" ||
         m_current_screen == "presidency");
    SetVisible("top-bar", show_bars);
    SetVisible("bottom-bar", show_bars);

    const char* tabs[7] = { "world_map", "party", "calendar", "parliament", "laws", "presidency", "settings" };
    for (const char* tab : tabs) {
        std::string tab_id(tab);
        bool active = (m_current_screen == tab_id) ||
                      (tab_id == "parliament" && m_current_screen == "candidates") ||
                      (tab_id == "laws" && (m_current_screen == "custom_law" || m_current_screen == "law_drafts" || m_current_screen == "law_discussion")) ||
                      (tab_id == "presidency" && m_current_screen == "presidential_ticket");
        SetButtonClass("nav-" + tab_id, "btn-tab btn-ochre", "btn-tab btn-navy-alt", active);
    }
    UpdateTopBarStats();
}

void AppController::UpdateTopBarStats() {
    SetButtonClass("btn-pause", "btn-speed btn-red", "btn-speed btn-navy-alt", m_paused);
    SetButtonClass("btn-1x", "btn-speed btn-ochre", "btn-speed btn-navy-alt", !m_paused && std::fabs(m_speed - 1.0f) < 0.1f);
    SetButtonClass("btn-2x", "btn-speed btn-ochre", "btn-speed btn-navy-alt", !m_paused && std::fabs(m_speed - 2.0f) < 0.1f);
    SetButtonClass("btn-5x", "btn-speed btn-ochre", "btn-speed btn-navy-alt", !m_paused && std::fabs(m_speed - 5.0f) < 0.1f);

    if (m_summary.empty() || !m_summary.is_object()) return;

    std::string country_name = "Pulso Cívico";
    if (m_summary.contains("country") && m_summary["country"].is_object()) {
        country_name = JsonString(m_summary["country"], "name", country_name);
    }
    SetText("lbl-title-top", country_name);

    uint32_t start_year = static_cast<uint32_t>(JsonU64(m_summary, "start_year", 2027));
    uint64_t day = JsonU64(m_summary, "day", 0);
    SetText("lbl-date", FormatGameDate(start_year, day));

    double approval = 0.0;
    int64_t seats = 0;
    double treasury = 0.0;
    std::string party_hex = "#235382";
    uint64_t sec_seed = 1;
    std::string sec_gender = "Masculine";
    int64_t sec_age = 40;

    if (const auto* pp = FindPlayerParty(m_summary)) {
        approval = JsonDouble(*pp, "national_support", 0.0);
        seats = JsonInt(*pp, "lower_seats", 0);
        treasury = JsonDouble(*pp, "funds", 0.0);
        party_hex = JsonString(*pp, "color_hex", "#235382");
        const nlohmann::json* sec = nullptr;
        if (pp->contains("secretary") && (*pp)["secretary"].is_object()) {
            sec = &(*pp)["secretary"];
        } else if (pp->contains("leader") && (*pp)["leader"].is_object()) {
            sec = &(*pp)["leader"];
        }
        if (sec) {
            sec_seed = JsonU64(*sec, "seed", 1);
            sec_gender = JsonString(*sec, "gender", "Masculine");
            sec_age = JsonInt(*sec, "age", 40);
        }
    }

    std::string stats = "Apoyo " + FormatDouble(approval, 1) + "% · Dip. " + std::to_string(seats) + " · " + FormatMoney(treasury);
    SetText("lbl-stats", stats);
    SetImageSrc("logo-top", "svg://logo/" + UrlEncodeHash(party_hex) + "/56");
    SetImageSrc(
        "sec-mini-bottom",
        "svg://mini/" + std::to_string(sec_seed) + "/" + sec_gender + "/" + std::to_string(sec_age) + "/" + UrlEncodeHash(party_hex) + "/56"
    );
}

void AppController::BindScreenEvents(const std::string& screen_id) {
    if (screen_id == "title") {
        OnClick("btn-new-game", [this](Rml::Event&) {
            NavigateWithLoading(
                "new_game",
                true,
                "SELECCIÓN DE PAÍS",
                "Preparando mapa mundial 3D",
                "Consejo: arrastra para moverte y pellizca o usa +/- para acercar el mapa."
            );
        });
        OnClick("btn-load-game", [this](Rml::Event&) {
            if (!HasSaveFile()) {
                SetText("title-status", "No hay partida guardada todavía.");
                return;
            }
            std::vector<LoadingStep> steps = {
                {
                    "Leyendo archivo de guardado",
                    "Restaurando estado político y económico...",
                    35,
                    [this]() {
                        if (LoadGameFromDisk()) {
                            m_in_game = true;
                        }
                    }
                },
                {
                    "Preparando mapa político 3D",
                    "Sincronizando estados y partidos",
                    78,
                    [this]() {
                        if (m_in_game) MountScreenTemplate("world_map", true);
                    }
                },
                {
                    "Finalizando carga",
                    "Actualizando encuestas y barras",
                    95,
                    [this]() {
                        if (m_in_game) RefreshActiveScreen();
                        else SetText("title-status", "No se pudo cargar la partida guardada.");
                    }
                }
            };
            BeginLoading(
                "CARGANDO PARTIDA",
                "Restaurando sesión guardada",
                "Consejo: puedes guardar en cualquier momento desde Ajustes.",
                std::move(steps)
            );
        });
        OnClick("btn-options", [this](Rml::Event&) {
            NavigateTo("settings", true);
        });
        return;
    }

    if (screen_id == "new_game") {
        OnClick("ng-btn-back", [this](Rml::Event&) { NavigateTo("title", false); });
        OnClick("ng-btn-americas", [this](Rml::Event&) { if (m_engine) pulso_map_focus_americas(m_engine); });
        OnClick("ng-btn-world", [this](Rml::Event&) { if (m_engine) pulso_map_focus_world(m_engine); });
        OnClick("ng-btn-tilt", [this](Rml::Event&) {
            if (!m_engine) return;
            bool tilted = pulso_map_toggle_tilt(m_engine);
            SetText("ng-btn-tilt", tilted ? "Vista 3D" : "Vista 2D");
        });
        OnClick("ng-btn-zin", [this](Rml::Event&) { if (m_engine) pulso_map_zoom_by(m_engine, 1.28f); });
        OnClick("ng-btn-zout", [this](Rml::Event&) { if (m_engine) pulso_map_zoom_by(m_engine, 0.78f); });

        for (const char* cid : kPlayableIds) {
            std::string c(cid);
            OnClick("ng-focus-" + c, [this, c](Rml::Event&) {
                m_preview_country_id = c;
                if (m_engine) {
                    pulso_map_set_preview_highlight(m_engine, c.c_str());
                    pulso_map_focus_country(m_engine, c.c_str());
                }
                SetText("ng-detail", "Enfocado: " + CountryDisplayName(c) + " (" + c + "). Pulsa confirmar o Jugar.");
                SetVisible("ng-btn-confirm", true);
            });
            OnClick("ng-play-" + c, [this, c](Rml::Event&) {
                StartCountryAndOpenSetup(c);
            });
        }
        OnClick("ng-btn-confirm", [this](Rml::Event&) {
            if (!m_preview_country_id.empty()) {
                StartCountryAndOpenSetup(m_preview_country_id);
            }
        });
        return;
    }

    if (screen_id == "world_map") {
        OnClick("wm-btn-country", [this](Rml::Event&) { if (m_engine) pulso_map_focus_active_country(m_engine); });
        OnClick("wm-btn-world", [this](Rml::Event&) { if (m_engine) pulso_map_focus_world(m_engine); });
        OnClick("wm-btn-tilt", [this](Rml::Event&) {
            if (!m_engine) return;
            bool tilted = pulso_map_toggle_tilt(m_engine);
            SetText("wm-btn-tilt", tilted ? "3D" : "2D");
        });
        OnClick("wm-btn-mode", [this](Rml::Event&) {
            if (m_overlay_mode == "leader") {
                m_overlay_mode = "player_heatmap";
                SetText("wm-btn-mode", "Capa: Tu Partido");
            } else {
                m_overlay_mode = "leader";
                SetText("wm-btn-mode", "Capa: Líder");
            }
            if (m_engine) pulso_map_set_overlay_mode(m_engine, m_overlay_mode.c_str());
        });
        OnClick("wm-btn-zin", [this](Rml::Event&) { if (m_engine) pulso_map_zoom_by(m_engine, 1.28f); });
        OnClick("wm-btn-zout", [this](Rml::Event&) { if (m_engine) pulso_map_zoom_by(m_engine, 0.78f); });
        OnClick("wm-btn-close", [this](Rml::Event&) {
            m_selected_state_id.clear();
            SetVisible("wm-info-panel", false);
        });
        OnClick("wm-btn-camp", [this](Rml::Event&) {
            if (!m_engine || m_selected_state_id.empty()) return;
            std::string res = TakeRustString(pulso_schedule_campaign(m_engine, m_selected_state_id.c_str(), "rally", 1));
            if (res.rfind("ERR:", 0) == 0) {
                SetText("wm-banner", res.substr(4));
                return;
            }
            auto j = ParseJsonSafe(res, nlohmann::json::object());
            std::string msg = j.is_object() && j.contains("title")
                ? ("Agendado: " + JsonString(j, "title") + " (+" + FormatDouble(JsonDouble(j, "expected_boost", 0.0), 1) + "%)")
                : (res.empty() ? std::string("Mitin programado.") : res);
            SetText("wm-banner", msg);
            RefreshSummaryCache();
            UpdateTopBarStats();
        });
        OnClick("wm-btn-speech", [this](Rml::Event&) {
            NavigateTo("calendar", true);
        });
        return;
    }

    if (screen_id == "party_setup") {
        OnClick("ps-btn-back", [this](Rml::Event&) { NavigateTo("new_game", false); });
        OnClick("ps-tab-exist", [this](Rml::Event&) {
            m_setup_mode_create = false;
            SetVisible("ps-mode-existing", true);
            SetVisible("ps-mode-create", false);
            SetButtonClass("ps-tab-exist", "btn-blue btn-sm btn-nowrap", "btn-navy-alt btn-sm btn-nowrap", true);
            SetButtonClass("ps-tab-new", "btn-green btn-sm btn-nowrap", "btn-navy-alt btn-sm btn-nowrap", false);
        });
        OnClick("ps-tab-new", [this](Rml::Event&) {
            m_setup_mode_create = true;
            SetVisible("ps-mode-existing", false);
            SetVisible("ps-mode-create", true);
            SetButtonClass("ps-tab-exist", "btn-blue btn-sm btn-nowrap", "btn-navy-alt btn-sm btn-nowrap", false);
            SetButtonClass("ps-tab-new", "btn-green btn-sm btn-nowrap", "btn-navy-alt btn-sm btn-nowrap", true);
        });
        OnClick("ps-sub-members", [this](Rml::Event&) {
            m_setup_sub_custom = false;
            SetVisible("ps-members-panel", true);
            SetVisible("ps-custom-panel", false);
            SetButtonClass("ps-sub-members", "btn-blue btn-sm fill", "btn-navy-alt btn-sm fill", true);
            SetButtonClass("ps-sub-custom", "btn-ochre btn-sm fill", "btn-navy-alt btn-sm fill", false);
        });
        OnClick("ps-sub-custom", [this](Rml::Event&) {
            m_setup_sub_custom = true;
            SetVisible("ps-members-panel", false);
            SetVisible("ps-custom-panel", true);
            SetButtonClass("ps-sub-members", "btn-blue btn-sm fill", "btn-navy-alt btn-sm fill", false);
            SetButtonClass("ps-sub-custom", "btn-ochre btn-sm fill", "btn-navy-alt btn-sm fill", true);
        });
        OnClick("ps-cs-rand", [this](Rml::Event&) { RandomizeCustomMember(); });
        OnChange("ps-cs-gender", [this](Rml::Event&) { UpdatePartySetupPreviews(); });
        OnChange("ps-cs-age", [this](Rml::Event&) { UpdatePartySetupPreviews(); });
        OnClick("ps-cs-confirm", [this](Rml::Event&) { ConfirmCustomMember(); });

        for (int i = 0; i < 7; ++i) {
            OnClick("ps-sw-" + std::to_string(i), [this, i](Rml::Event&) { SelectPartySwatch(i); });
        }
        OnClick("ps-np-rand", [this](Rml::Event&) { RandomizeNewPartyFounder(); });
        OnChange("ps-np-sec-gender", [this](Rml::Event&) { UpdatePartySetupPreviews(); });
        OnChange("ps-np-sec-age", [this](Rml::Event&) { UpdatePartySetupPreviews(); });
        OnClick("ps-np-found", [this](Rml::Event&) { FoundCustomParty(); });
        return;
    }

    if (screen_id == "party") {
        OnClick("py-btn-sched", [this](Rml::Event&) {
            if (!m_engine) return;
            std::string state_id = GetSelectValue("py-state-opt");
            std::string kind = GetSelectValue("py-kind-opt");
            int days = std::clamp(std::atoi(GetInputValue("py-days").c_str()), 1, 90);
            std::string res = TakeRustString(pulso_schedule_campaign(m_engine, state_id.c_str(), kind.c_str(), days));
            if (res.rfind("ERR:", 0) == 0) {
                SetText("py-feedback", res.substr(4));
                return;
            }
            auto j = ParseJsonSafe(res, nlohmann::json::object());
            std::string msg = j.is_object() && j.contains("title")
                ? ("Campaña agendada: " + JsonString(j, "title") + " (+" + FormatDouble(JsonDouble(j, "expected_boost", 0.0), 1) + "%)")
                : (res.empty() ? std::string("Campaña agendada.") : res);
            SetText("py-feedback", msg);
            RefreshSummaryCache();
            RefreshPartyScreen();
            UpdateTopBarStats();
        });
        OnClick("py-btn-speak", [this](Rml::Event&) {
            NavigateTo("calendar", true);
        });
        return;
    }

    if (screen_id == "calendar") {
        OnClick("cal-prev-month", [this](Rml::Event&) {
            if (m_calendar_month_offset > 0) {
                --m_calendar_month_offset;
                RefreshCalendarScreen();
            }
        });
        OnClick("cal-next-month", [this](Rml::Event&) {
            if (m_calendar_month_offset < 12) {
                ++m_calendar_month_offset;
                RefreshCalendarScreen();
            }
        });
        OnChange("cal-action-opt", [this](Rml::Event&) {
            std::string val = GetSelectValue("cal-action-opt");
            if (!val.empty()) {
                m_calendar_action_kind = val;
                PopulateCalendarSpeechTargets();
            }
        });
        OnClick("cal-btn-schedule", [this](Rml::Event&) {
            if (!m_engine) return;
            std::string outlet_id = GetSelectValue("cal-outlet-opt");
            std::string action = GetSelectValue("cal-action-opt");
            if (action.empty()) action = m_calendar_action_kind;
            std::string target_id = (action == "encourage_vote") ? std::string() : GetSelectValue("cal-target-opt");
            std::string tone = GetSelectValue("cal-tone-opt");
            if (tone.empty()) tone = "moderado";
            std::string res = TakeRustString(pulso_schedule_media_speech(
                m_engine,
                static_cast<int64_t>(m_calendar_selected_day),
                outlet_id.c_str(),
                action.c_str(),
                target_id.c_str(),
                tone.c_str()
            ));
            if (res.rfind("ERR:", 0) == 0) {
                SetText("cal-feedback", res.substr(4));
                return;
            }
            auto j = ParseJsonSafe(res, nlohmann::json::object());
            std::string msg = j.is_object() && j.contains("outlet_name")
                ? ("Discurso agendado en " + JsonString(j, "outlet_name") + " · " + JsonString(j, "target_label"))
                : "Discurso agendado en el calendario.";
            SetText("cal-feedback", msg);
            RefreshSummaryCache();
            UpdateTopBarStats();
            RefreshCalendarScreen();
        });
        return;
    }

    if (screen_id == "parliament") {
        OnClick("pa-btn-house", [this](Rml::Event&) {
            m_chamber_kind = (m_chamber_kind == "upper") ? "lower" : "upper";
            m_chamber_selected_seat = -1;
            RefreshParliamentScreen();
        });
        OnClick("pa-btn-layout", [this](Rml::Event&) {
            static const char* kLayouts[4] = { "semicircle", "benches", "tiered_rows", "council" };
            int idx = 0;
            for (int i = 0; i < 4; ++i) {
                if (m_chamber_current_layout == kLayouts[i]) {
                    idx = (i + 1) % 4;
                    break;
                }
            }
            m_chamber_layout_override = kLayouts[idx];
            m_chamber_selected_seat = -1;
            if (m_engine) {
                TakeRustString(pulso_chamber_set_layout(m_engine, m_chamber_layout_override.c_str()));
            }
            RefreshParliamentScreen();
        });
        OnClick("pa-btn-tilt", [this](Rml::Event&) {
            if (!m_engine) return;
            bool tilted = pulso_chamber_toggle_tilt(m_engine);
            SetText("pa-btn-tilt", tilted ? "3D" : "Cenital");
        });
        OnClick("pa-btn-reset", [this](Rml::Event&) {
            if (m_engine) pulso_chamber_focus_default(m_engine);
        });
        OnClick("pa-btn-zin", [this](Rml::Event&) {
            if (m_engine) pulso_chamber_zoom_by(m_engine, 1.24f);
        });
        OnClick("pa-btn-zout", [this](Rml::Event&) {
            if (m_engine) pulso_chamber_zoom_by(m_engine, 0.80f);
        });
        OnClick("pa-btn-candidates", [this](Rml::Event&) {
            NavigateTo("candidates", true);
        });
        OnClick("pa-seat-close", [this](Rml::Event&) {
            m_chamber_selected_seat = -1;
            SetVisible("pa-seat-panel", false);
        });
        return;
    }

    if (screen_id == "candidates") {
        OnClick("ca-btn-back", [this](Rml::Event&) {
            NavigateTo("parliament", false);
        });
        OnClick("ca-btn-pres-ticket", [this](Rml::Event&) {
            NavigateTo("presidential_ticket", true);
        });
        OnClick("ca-btn-auto-mode", [this](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_set_deputy_slate_mode(m_engine, "auto"));
            if (res.rfind("ERR:", 0) == 0) SetText("ca-status", res.substr(4));
            else SetText("ca-status", "Modo automático activado: el juego completa tu lista.");
            RefreshCandidatesScreen();
        });
        OnClick("ca-btn-manual-mode", [this](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_set_deputy_slate_mode(m_engine, "manual"));
            if (res.rfind("ERR:", 0) == 0) SetText("ca-status", res.substr(4));
            else SetText("ca-status", "Modo manual activado: marca tus candidatos uno por uno.");
            RefreshCandidatesScreen();
        });
        OnClick("ca-btn-autofill", [this](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_auto_fill_deputy_slate(m_engine, true));
            if (res.rfind("ERR:", 0) == 0) SetText("ca-status", res.substr(4));
            else SetText("ca-status", "Lista completa elegida automáticamente según perfil.");
            RefreshCandidatesScreen();
        });
        OnClick("ca-btn-fill-missing", [this](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_auto_fill_deputy_slate(m_engine, false));
            if (res.rfind("ERR:", 0) == 0) SetText("ca-status", res.substr(4));
            else SetText("ca-status", "Espacios restantes completados automáticamente.");
            RefreshCandidatesScreen();
        });
        OnClick("ca-btn-clear", [this](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_clear_deputy_slate(m_engine));
            if (res.rfind("ERR:", 0) == 0) SetText("ca-status", res.substr(4));
            else SetText("ca-status", "Selección limpiada. Elige manualmente o pulsa Auto.");
            RefreshCandidatesScreen();
        });
        return;
    }

    if (screen_id == "presidential_ticket") {
        OnClick("pt-btn-back", [this](Rml::Event&) {
            if (!OnBackPressed()) {
                NavigateTo("presidency", false);
            }
        });
        OnClick("pt-btn-autofill", [this](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_auto_fill_presidential_ticket(m_engine));
            if (res.rfind("ERR:", 0) == 0) SetText("pt-status", res.substr(4));
            else SetText("pt-status", "Fórmula presidencial asignada automáticamente.");
            RefreshPresidentialTicketScreen();
        });
        return;
    }

    if (screen_id == "presidency") {
        OnClick("pr-btn-ticket", [this](Rml::Event&) {
            NavigateTo("presidential_ticket", true);
        });
        return;
    }

    if (screen_id == "laws") {
        OnClick("lw-btn-custom", [this](Rml::Event&) { NavigateTo("custom_law", true); });
        OnClick("lw-btn-drafts", [this](Rml::Event&) { NavigateTo("law_drafts", true); });
        OnClick("lw-btn-open-drafts", [this](Rml::Event&) { NavigateTo("law_drafts", true); });
        OnClick("lw-btn-discussion", [this](Rml::Event&) { NavigateTo("law_discussion", true); });
        OnChange("lw-drafter-opt", [this](Rml::Event&) {
            std::string val = GetSelectValue("lw-drafter-opt");
            if (!val.empty()) m_selected_drafter_id = std::atoll(val.c_str());
        });
        return;
    }

    if (screen_id == "custom_law") {
        auto sync_inputs = [this]() {
            m_custom_law_title = GetInputValue("cl-title");
            m_custom_law_summary = GetInputValue("cl-summary");
        };
        OnClick("cl-btn-back", [this](Rml::Event&) { NavigateTo("laws", false); });
        OnClick("cl-btn-drafts", [this](Rml::Event&) { NavigateTo("law_drafts", true); });
        OnChange("cl-category", [this, sync_inputs](Rml::Event&) {
            sync_inputs();
            std::string val = GetSelectValue("cl-category");
            if (!val.empty() && val != m_custom_law_category) {
                m_custom_law_category = val;
                m_custom_law_benefits.clear();
                m_custom_law_sacrifices.clear();
                RefreshCustomLawScreen();
            }
        });
        OnChange("cl-law-type", [this, sync_inputs](Rml::Event&) {
            sync_inputs();
            std::string val = GetSelectValue("cl-law-type");
            if (!val.empty()) m_custom_law_type = val;
        });
        OnChange("cl-threshold", [this, sync_inputs](Rml::Event&) {
            sync_inputs();
            std::string val = GetSelectValue("cl-threshold");
            if (!val.empty()) m_custom_law_threshold = val;
        });
        OnChange("cl-drafter", [this, sync_inputs](Rml::Event&) {
            sync_inputs();
            std::string val = GetSelectValue("cl-drafter");
            if (!val.empty()) m_custom_law_drafter_id = std::atoll(val.c_str());
        });
        OnClick("cl-btn-submit", [this, sync_inputs](Rml::Event&) {
            if (!m_engine) return;
            sync_inputs();
            std::string dv = GetSelectValue("cl-drafter");
            int64_t drafter_id = dv.empty() ? m_custom_law_drafter_id : std::atoll(dv.c_str());
            nlohmann::json payload = {
                { "title", m_custom_law_title },
                { "summary", m_custom_law_summary },
                { "category", m_custom_law_category },
                { "law_type", m_custom_law_type },
                { "voting_threshold", m_custom_law_threshold },
                { "benefit_ids", m_custom_law_benefits },
                { "sacrifice_ids", m_custom_law_sacrifices },
                { "drafter_id", drafter_id }
            };
            std::string res = TakeRustString(pulso_create_custom_law_draft(m_engine, payload.dump().c_str()));
            if (res.rfind("ERR:", 0) == 0) {
                SetText("cl-feedback", res.substr(4));
                return;
            }
            auto parsed = ParseJsonSafe(res, nlohmann::json::object());
            int64_t days = JsonInt(parsed, "total_days", 20);
            m_custom_law_title.clear();
            m_custom_law_summary.clear();
            m_custom_law_benefits.clear();
            m_custom_law_sacrifices.clear();
            SetText("cl-feedback", "Ley personalizada enviada a redacción (~" + std::to_string(days) + " días). Revisa Redacción y Agenda.");
            RefreshCustomLawScreen();
        });
        return;
    }

    if (screen_id == "law_drafts") {
        OnClick("ld-btn-back", [this](Rml::Event&) { NavigateTo("laws", false); });
        OnClick("ld-btn-discussion", [this](Rml::Event&) { NavigateTo("law_discussion", true); });
        OnChange("ld-member-opt", [this](Rml::Event&) {
            std::string val = GetSelectValue("ld-member-opt");
            if (!val.empty()) m_selected_committee_member_id = std::atoll(val.c_str());
        });
        OnChange("ld-presenter-opt", [this](Rml::Event&) {
            std::string val = GetSelectValue("ld-presenter-opt");
            if (!val.empty()) m_selected_presenter_id = std::atoll(val.c_str());
        });
        return;
    }

    if (screen_id == "law_discussion") {
        OnClick("dc-btn-back", [this](Rml::Event&) { NavigateTo("law_drafts", false); });
        OnClick("dc-btn-close", [this](Rml::Event&) {
            if (m_engine) {
                pulso_close_resolved_discussion(m_engine);
                RefreshSummaryCache();
            }
            m_last_discussion_active = false;
            NavigateTo("laws", false);
        });
        auto run_intervene = [this](const char* key) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_discussion_intervene(m_engine, key));
            if (res.rfind("ERR:", 0) == 0) {
                SetText("dc-note", res.substr(4));
            }
            RefreshSummaryCache();
            RefreshLawDiscussionScreen();
            UpdateTopBarStats();
        };
        OnClick("dc-act-data", [run_intervene](Rml::Event&) { run_intervene("data"); });
        OnClick("dc-act-concession", [run_intervene](Rml::Event&) { run_intervene("concession"); });
        OnClick("dc-act-nation", [run_intervene](Rml::Event&) { run_intervene("national_interest"); });
        OnClick("dc-act-postpone", [run_intervene](Rml::Event&) { run_intervene("postpone"); });
        OnClick("dc-act-vote", [run_intervene](Rml::Event&) { run_intervene("vote"); });
        return;
    }

    if (screen_id == "settings") {
        OnClick("st-btn-back", [this](Rml::Event&) {
            if (!OnBackPressed()) {
                NavigateTo(m_in_game ? "world_map" : "title", false);
            }
        });
        OnClick("st-btn-vulkan", [this](Rml::Event&) {
            m_selected_renderer = "vulkan";
            SetButtonClass("st-btn-vulkan", "btn-blue btn-block mb-6", "btn-alt btn-block mb-6", true);
            SetButtonClass("st-btn-gles3", "btn-blue btn-block mb-8", "btn-alt btn-block mb-8", false);
            SetText("st-status", "Seleccionado: Vulkan 1.1 (Rust ash + RmlUi 6.2). Pulsa Guardar y Aplicar para reiniciar el motor gráfico.");
        });
        OnClick("st-btn-gles3", [this](Rml::Event&) {
            m_selected_renderer = "gles3";
            SetButtonClass("st-btn-vulkan", "btn-blue btn-block mb-6", "btn-alt btn-block mb-6", false);
            SetButtonClass("st-btn-gles3", "btn-blue btn-block mb-8", "btn-alt btn-block mb-8", true);
            SetText("st-status", "Seleccionado: OpenGL ES 3.0 (Rust glow + RmlUi 6.2). Pulsa Guardar y Aplicar si quieres cambiar.");
        });
        OnChange("st-vk-val-chk", [this](Rml::Event&) {
            m_selected_vk_validation = IsCheckboxChecked("st-vk-val-chk");
        });
        OnChange("st-fps-opt", [this](Rml::Event&) {
            int val = std::atoi(GetSelectValue("st-fps-opt").c_str());
            if (val == 30 || val == 60 || val == 120) m_selected_fps = val;
        });
        OnChange("st-font-opt", [this](Rml::Event&) {
            std::string f = GetSelectValue("st-font-opt");
            if (f == "small" || f == "medium" || f == "large") m_selected_font_size = f;
        });
        OnClick("st-btn-apply", [this](Rml::Event&) {
            bool need_restart = (m_selected_renderer != m_preferred_renderer) ||
                                (m_selected_vk_validation != m_vulkan_validation);
            m_preferred_renderer = m_selected_renderer;
            m_vulkan_validation = m_selected_vk_validation;
            m_fps_limit = m_selected_fps;
            m_font_size = m_selected_font_size;
            SaveGraphicsPrefs();
            ApplyUiScale();
            if (m_fps_cb) m_fps_cb(m_fps_limit);
            LogManager::Instance().Log(
                LogLevel::Info,
                "Settings",
                "Preferencias guardadas: renderer=" + m_preferred_renderer +
                ", vk_validation=" + (m_vulkan_validation ? "true" : "false") +
                ", fps=" + std::to_string(m_fps_limit) +
                ", font_size=" + m_font_size
            );
            if (need_restart && m_restart_cb) {
                SetText("st-status", "Aplicando backend gráfico (" + m_preferred_renderer + ")...");
                m_restart_cb();
            } else {
                SetText(
                    "st-status",
                    "Guardado: " + std::to_string(m_fps_limit) + " FPS · Letra: " + FontSizeDisplayName(m_font_size) + "."
                );
                RefreshSettingsScreen();
            }
        });
        OnClick("st-btn-save", [this](Rml::Event&) {
            if (SaveGameToDisk()) {
                SetText("st-status", "Partida guardada en saves/autosave.json.");
            } else {
                SetText("st-status", "No hay partida activa o falló la escritura.");
            }
        });
        OnClick("st-btn-load", [this](Rml::Event&) {
            if (LoadGameFromDisk()) {
                m_in_game = true;
                SetText("st-status", "Partida cargada correctamente.");
                UpdateTopBarStats();
            } else {
                SetText("st-status", "No se encontró partida guardada válida.");
            }
        });
        OnClick("st-btn-console", [this](Rml::Event&) {
            NavigateTo("console", true);
        });
        OnClick("st-btn-lua", [this](Rml::Event&) {
            if (!m_engine) return;
            std::string dir = m_files_dir + "/mods/lua_scripts";
            int64_t count = pulso_reload_lua_scripts(m_engine, dir.c_str());
            SetText("st-status", "Scripts Lua 5.5.1 recargados desde mods/lua_scripts: " + std::to_string(count));
            LogManager::Instance().Log(LogLevel::Info, "Lua", "Scripts recargados: " + std::to_string(count));
        });
        OnClick("st-btn-ui-mod", [this](Rml::Event&) {
            ReloadUiFromDisk();
        });
        OnClick("st-btn-menu", [this](Rml::Event&) {
            m_in_game = false;
            m_paused = true;
            m_history.clear();
            NavigateTo("title", false);
        });
        return;
    }

    if (screen_id == "console") {
        OnClick("cn-btn-back", [this](Rml::Event&) {
            if (!OnBackPressed()) {
                NavigateTo("settings", false);
            }
        });
        OnClick("cn-flt-all", [this](Rml::Event&) { m_console_filter = -1; RefreshConsoleScreen(); });
        OnClick("cn-flt-err", [this](Rml::Event&) { m_console_filter = static_cast<int>(LogLevel::Error); RefreshConsoleScreen(); });
        OnClick("cn-flt-warn", [this](Rml::Event&) { m_console_filter = static_cast<int>(LogLevel::Warn); RefreshConsoleScreen(); });
        OnClick("cn-flt-info", [this](Rml::Event&) { m_console_filter = static_cast<int>(LogLevel::Info); RefreshConsoleScreen(); });
        OnClick("cn-flt-vk", [this](Rml::Event&) { m_console_filter = static_cast<int>(LogLevel::Vulkan); RefreshConsoleScreen(); });
        OnClick("cn-btn-refresh", [this](Rml::Event&) { RefreshConsoleScreen(); });
        OnClick("cn-btn-copy", [this](Rml::Event&) {
            std::string txt = LogManager::Instance().ExportPlainText(400);
            if (txt.empty()) {
                SetText("cn-status", "No hay registros para copiar.");
                return;
            }
            if (m_copy_cb) {
                m_copy_cb(txt);
                SetText("cn-status", "Logs copiados al portapapeles (" + std::to_string(txt.size()) + " bytes).");
            } else {
                SetText("cn-status", "Portapapeles no disponible en este entorno.");
            }
        });
        OnClick("cn-btn-clear", [this](Rml::Event&) {
            LogManager::Instance().Clear();
            RefreshConsoleScreen();
            SetText("cn-status", "Consola limpiada.");
        });
        return;
    }
}

void AppController::RefreshActiveScreen() {
    std::string crumb = "refresh:" + m_current_screen;
    CrashGuard::SetBreadcrumb(crumb.c_str());
    if (m_current_screen == "title") RefreshTitleScreen();
    else if (m_current_screen == "new_game") RefreshNewGameScreen();
    else if (m_current_screen == "world_map") RefreshWorldMapScreen();
    else if (m_current_screen == "party_setup") RefreshPartySetupScreen();
    else if (m_current_screen == "party") RefreshPartyScreen();
    else if (m_current_screen == "calendar") RefreshCalendarScreen();
    else if (m_current_screen == "parliament") RefreshParliamentScreen();
    else if (m_current_screen == "candidates") RefreshCandidatesScreen();
    else if (m_current_screen == "presidential_ticket") RefreshPresidentialTicketScreen();
    else if (m_current_screen == "laws") RefreshLawsScreen();
    else if (m_current_screen == "custom_law") RefreshCustomLawScreen();
    else if (m_current_screen == "law_drafts") RefreshLawDraftsScreen();
    else if (m_current_screen == "law_discussion") RefreshLawDiscussionScreen();
    else if (m_current_screen == "presidency") RefreshPresidencyScreen();
    else if (m_current_screen == "settings") RefreshSettingsScreen();
    else if (m_current_screen == "console") RefreshConsoleScreen();
}

AppController::MapRect AppController::GetMapViewportRect() const {
    MapRect rect;
    if (m_current_screen != "new_game" && m_current_screen != "world_map") return rect;
    Rml::Element* slot = El("map-viewport-slot");
    if (!slot) return rect;

    Rml::Vector2f offset = slot->GetAbsoluteOffset(Rml::BoxArea::Border);
    Rml::Vector2f size = slot->GetBox().GetSize(Rml::BoxArea::Border);
    if (size.x < 16.0f || size.y < 16.0f) return rect;

    rect.x = static_cast<int>(std::round(offset.x));
    rect.y = static_cast<int>(std::round(offset.y));
    rect.w = static_cast<int>(std::round(size.x));
    rect.h = static_cast<int>(std::round(size.y));
    rect.valid = true;
    return rect;
}

bool AppController::IsPointInMapSlot(float x, float y) const {
    if (m_loading_active) return false;
    MapRect r = GetMapViewportRect();
    if (!r.valid) return false;
    return x >= r.x && x <= (r.x + r.w) && y >= r.y && y <= (r.y + r.h);
}

AppController::MapRect AppController::GetChamberViewportRect() const {
    MapRect rect;
    if (m_current_screen != "parliament") return rect;
    Rml::Element* slot = El("chamber-viewport-slot");
    if (!slot) return rect;

    Rml::Vector2f offset = slot->GetAbsoluteOffset(Rml::BoxArea::Border);
    Rml::Vector2f size = slot->GetBox().GetSize(Rml::BoxArea::Border);
    if (size.x < 16.0f || size.y < 16.0f) return rect;

    rect.x = static_cast<int>(std::round(offset.x));
    rect.y = static_cast<int>(std::round(offset.y));
    rect.w = static_cast<int>(std::round(size.x));
    rect.h = static_cast<int>(std::round(size.y));
    rect.valid = true;
    return rect;
}

bool AppController::IsPointInChamberSlot(float x, float y) const {
    if (m_loading_active) return false;
    MapRect r = GetChamberViewportRect();
    if (!r.valid) return false;
    return x >= r.x && x <= (r.x + r.w) && y >= r.y && y <= (r.y + r.h);
}

void AppController::AdvanceSimulationTick(float delta_sec) {
    if (m_loading_active) return;
    if (m_in_game && !m_paused && m_engine) {
        if (pulso_tick(m_engine, delta_sec)) {
            RefreshSummaryCache();
            bool has_disc = m_summary.contains("active_discussion") && m_summary["active_discussion"].is_object();
            bool eng_paused = m_summary.contains("paused") && m_summary["paused"].is_boolean() && m_summary["paused"].get<bool>();
            if (has_disc && !m_last_discussion_active) {
                m_last_discussion_active = true;
                m_paused = true;
                pulso_set_time_control(m_engine, true, m_speed);
                UpdateTopBarStats();
                if (m_current_screen != "law_discussion") {
                    NavigateTo("law_discussion", true);
                } else {
                    RefreshLawDiscussionScreen();
                }
                return;
            }
            if (!has_disc) {
                m_last_discussion_active = false;
            } else if (eng_paused) {
                m_paused = true;
            }
            UpdateTopBarStats();
            if (m_current_screen == "party" || m_current_screen == "calendar" ||
                m_current_screen == "parliament" || m_current_screen == "presidency" ||
                m_current_screen == "laws" || m_current_screen == "law_drafts") {
                m_tick_accum += delta_sec;
                if (m_tick_accum >= 0.6f) {
                    m_tick_accum = 0.0f;
                    RefreshActiveScreen();
                }
            }
        }
    }
    if (m_current_screen == "console" && LogManager::Instance().GetVersion() != m_last_log_version) {
        RefreshConsoleScreen();
    }
}

void AppController::RenderMapLayerGL() {
    if (m_loading_active || !m_engine || !m_map_gl_initialized) return;
    MapRect r = GetMapViewportRect();
    if (!r.valid) return;
    int gl_y = m_height - r.y - r.h;
    pulso_map_render(m_engine, r.x, gl_y, r.w, r.h);
}

void AppController::RenderMapLayerVulkan(VkCommandBuffer cmd) {
    if (m_loading_active || !m_engine || !m_map_vk_initialized || cmd == VK_NULL_HANDLE) return;
    MapRect r = GetMapViewportRect();
    if (!r.valid) return;
    uint64_t cmd_raw = static_cast<uint64_t>(reinterpret_cast<uintptr_t>(cmd));
    pulso_map_render_vk(m_engine, cmd_raw, r.x, r.y, r.w, r.h);
}

void AppController::RenderChamberLayerGL() {
    if (m_loading_active || !m_engine || !m_chamber_gl_initialized) return;
    MapRect r = GetChamberViewportRect();
    if (!r.valid) return;
    int gl_y = m_height - r.y - r.h;
    pulso_chamber_render(m_engine, r.x, gl_y, r.w, r.h);
}

void AppController::RenderChamberLayerVulkan(VkCommandBuffer cmd) {
    if (m_loading_active || !m_engine || !m_chamber_vk_initialized || cmd == VK_NULL_HANDLE) return;
    MapRect r = GetChamberViewportRect();
    if (!r.valid) return;
    uint64_t cmd_raw = static_cast<uint64_t>(reinterpret_cast<uintptr_t>(cmd));
    pulso_chamber_render_vk(m_engine, cmd_raw, r.x, r.y, r.w, r.h);
}

void AppController::RenderFrame(float delta_sec) {
    if (!m_render_ready || m_using_vulkan || !m_context) return;

    FlushDeferredUiOps();
    TickLoading(delta_sec);
    AdvanceSimulationTick(delta_sec);
    m_context->Update();

    glViewport(0, 0, m_width, m_height);
    glDisable(GL_SCISSOR_TEST);
    glClearColor(0.957f, 0.949f, 0.925f, 1.0f); // #F4F2EC
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);

    RenderMapLayerGL();
    RenderChamberLayerGL();

    m_render_gl->BeginFrame();
    m_context->Render();
    m_render_gl->EndFrame();
}

void AppController::RenderFrameVulkan(float delta_sec) {
    if (!m_render_ready || !m_using_vulkan || !m_context || !m_vk_ctx || !m_vk_ctx->IsReady()) return;

    FlushDeferredUiOps();
    TickLoading(delta_sec);
    AdvanceSimulationTick(delta_sec);
    m_context->Update();

    VkCommandBuffer cmd = VK_NULL_HANDLE;
    uint32_t image_index = 0;
    bool need_resize = false;
    if (!m_vk_ctx->BeginFrame(cmd, image_index, need_resize)) {
        if (need_resize) {
            ResizeVulkan(m_width, m_height);
        }
        return;
    }

    RenderMapLayerVulkan(cmd);
    RenderChamberLayerVulkan(cmd);

    m_render_vk->BeginFrame(cmd);
    m_context->Render();
    m_render_vk->EndFrame();

    m_vk_ctx->EndFrame(image_index, need_resize);
    if (need_resize) {
        ResizeVulkan(m_width, m_height);
    }
}

void AppController::OnTouchDown(int pointer_id, float x, float y) {
    if (!m_context || m_loading_active) return;

    if (IsPointInMapSlot(x, y) && m_map_pointer_id == -1) {
        m_map_pointer_id = pointer_id;
        m_map_down_x = x;
        m_map_down_y = y;
        m_map_last_x = x;
        m_map_last_y = y;
        m_map_dragging = false;
        return;
    }

    if (IsPointInChamberSlot(x, y) && m_chamber_pointer_id == -1) {
        m_chamber_pointer_id = pointer_id;
        m_chamber_down_x = x;
        m_chamber_down_y = y;
        m_chamber_last_x = x;
        m_chamber_last_y = y;
        m_chamber_dragging = false;
        return;
    }

    Rml::TouchList list;
    list.push_back(Rml::Touch{ static_cast<Rml::TouchId>(pointer_id), Rml::Vector2f(x, y) });
    m_context->ProcessTouchStart(list, 0);
    FlushDeferredUiOps();
}

void AppController::OnTouchMove(int pointer_id, float x, float y) {
    if (!m_context || m_loading_active) return;

    if (pointer_id == m_map_pointer_id) {
        float dx = x - m_map_last_x;
        float dy = y - m_map_last_y;
        m_map_last_x = x;
        m_map_last_y = y;
        if (std::hypot(x - m_map_down_x, y - m_map_down_y) > 8.0f) {
            m_map_dragging = true;
        }
        if (m_map_dragging && m_engine) {
            pulso_map_pan(m_engine, dx, dy);
        }
        return;
    }

    if (pointer_id == m_chamber_pointer_id) {
        float dx = x - m_chamber_last_x;
        float dy = y - m_chamber_last_y;
        m_chamber_last_x = x;
        m_chamber_last_y = y;
        if (std::hypot(x - m_chamber_down_x, y - m_chamber_down_y) > 8.0f) {
            m_chamber_dragging = true;
        }
        if (m_chamber_dragging && m_engine) {
            pulso_chamber_orbit(m_engine, dx, dy);
        }
        return;
    }

    Rml::TouchList list;
    list.push_back(Rml::Touch{ static_cast<Rml::TouchId>(pointer_id), Rml::Vector2f(x, y) });
    m_context->ProcessTouchMove(list, 0);
    FlushDeferredUiOps();
}

void AppController::OnTouchUp(int pointer_id, float x, float y) {
    if (!m_context || m_loading_active) return;

    if (pointer_id == m_map_pointer_id) {
        if (!m_map_dragging && m_engine) {
            MapRect r = GetMapViewportRect();
            if (r.valid) {
                float local_x = x - static_cast<float>(r.x);
                float local_y = y - static_cast<float>(r.y);
                std::string raw = TakeRustString(pulso_map_pick_json(m_engine, local_x, local_y, static_cast<float>(r.w), static_cast<float>(r.h)));
                auto pick = ParseJsonSafe(raw, nlohmann::json::object());
                UpdateWorldMapInspector(pick);
            }
        }
        m_map_pointer_id = -1;
        m_map_dragging = false;
        return;
    }

    if (pointer_id == m_chamber_pointer_id) {
        if (!m_chamber_dragging && m_engine) {
            MapRect r = GetChamberViewportRect();
            if (r.valid) {
                float local_x = x - static_cast<float>(r.x);
                float local_y = y - static_cast<float>(r.y);
                std::string raw = TakeRustString(pulso_chamber_pick_json(m_engine, local_x, local_y, static_cast<float>(r.w), static_cast<float>(r.h)));
                auto pick = ParseJsonSafe(raw, nlohmann::json::object());
                UpdateChamberSeatInspector(pick);
            }
        }
        m_chamber_pointer_id = -1;
        m_chamber_dragging = false;
        return;
    }

    Rml::TouchList list;
    list.push_back(Rml::Touch{ static_cast<Rml::TouchId>(pointer_id), Rml::Vector2f(x, y) });
    m_context->ProcessTouchEnd(list, 0);
    FlushDeferredUiOps();
}

void AppController::OnPinchZoom(float scale_factor, float focus_x, float focus_y) {
    if (!m_engine || m_loading_active || scale_factor <= 0.01f) return;
    if (IsPointInMapSlot(focus_x, focus_y)) {
        pulso_map_zoom_by(m_engine, scale_factor);
        return;
    }
    if (IsPointInChamberSlot(focus_x, focus_y)) {
        pulso_chamber_zoom_by(m_engine, scale_factor);
        return;
    }
}

void AppController::OnTextInput(const std::string& utf8_text) {
    if (!m_context || utf8_text.empty()) return;
    m_context->ProcessTextInput(utf8_text);
    FlushDeferredUiOps();
}

void AppController::OnKeyDown(int rml_key_id, int key_modifiers) {
    if (!m_context) return;
    auto key = static_cast<Rml::Input::KeyIdentifier>(rml_key_id);
    m_context->ProcessKeyDown(key, key_modifiers);
    m_context->ProcessKeyUp(key, key_modifiers);
    FlushDeferredUiOps();
}

bool AppController::OnBackPressed() {
    if (m_loading_active) {
        return true;
    }
    if (m_current_screen == "world_map" && !m_selected_state_id.empty()) {
        m_selected_state_id.clear();
        SetVisible("wm-info-panel", false);
        return true;
    }
    if (m_current_screen == "parliament" && m_chamber_selected_seat >= 0) {
        m_chamber_selected_seat = -1;
        SetVisible("pa-seat-panel", false);
        return true;
    }
    if (m_current_screen == "candidates") {
        NavigateTo("parliament", false);
        return true;
    }
    if (!m_history.empty()) {
        std::string prev = m_history.back();
        m_history.pop_back();
        NavigateTo(prev, false);
        return true;
    }
    return false;
}
