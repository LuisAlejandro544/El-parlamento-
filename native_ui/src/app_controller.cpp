/*
 * Implementación del controlador principal nativo (C++ / RmlUi 6.2 + Rust FFI) para Pulso Cívico.
 *
 * Propósito y lógica:
 * - Administra dos backends gráficos reales seleccionables desde Ajustes:
 *     1) OpenGL ES 3.0 (`RmlRenderGLES3` + Rust `glow`)
 *     2) Vulkan 1.1 (`VulkanContext` + `RmlRenderVK11` + Rust `ash 0.38` + Khronos Validation)
 * - Conecta los logs/pánicos de Rust, RmlUi, C++ y Khronos Vulkan Validation hacia `LogManager`
 *   para visualizarlos y copiarlos en la pantalla `console_screen.rml`.
 * - Monta `shell.rml` e inyecta dinámicamente las 10 pantallas `.rml` dentro de `#content-host`,
 *   conservando el diseño horizontal, paleta, textos en español y flujo original sin WebView.
 * - Gestiona guardado/carga JSON en `<filesDir>/saves/autosave.json`, preferencias en
 *   `<filesDir>/graphics_settings.json` y recarga en caliente de mods Lua y UI.
 */

#include "app_controller.h"
#include "crash_guard.h"
#include "generated_spv.h"
#include "log_manager.h"

#include <GLES3/gl3.h>
#include <RmlUi/Core/Core.h>
#include <RmlUi/Core/Element.h>
#include <RmlUi/Core/Elements/ElementFormControlInput.h>
#include <RmlUi/Core/Elements/ElementFormControlSelect.h>
#include <RmlUi/Core/Factory.h>
#include <RmlUi/Core/Input.h>
#include <RmlUi/Core/Types.h>
#include <sys/stat.h>

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <ctime>
#include <fstream>
#include <iomanip>
#include <sstream>
#include <type_traits>

namespace {

// Convierte handles Vulkan (puntero en 64 bits o uint64_t en 32 bits) sin error en armeabi-v7a.
template <typename T>
inline uint64_t VkHandleToU64(T handle) {
    if constexpr (std::is_pointer_v<T>) {
        return static_cast<uint64_t>(reinterpret_cast<uintptr_t>(handle));
    } else {
        return static_cast<uint64_t>(handle);
    }
}

std::vector<Rml::byte> ReadDiskBytes(const std::string& full_path) {
    std::ifstream ifs(full_path, std::ios::binary | std::ios::ate);
    if (!ifs.is_open()) return {};
    const std::streamsize sz = ifs.tellg();
    if (sz <= 0) return {};
    ifs.seekg(0, std::ios::beg);
    std::vector<Rml::byte> buf(static_cast<size_t>(sz));
    if (!ifs.read(reinterpret_cast<char*>(buf.data()), sz)) return {};
    return buf;
}

constexpr const char* kPartySwatches[7] = {
    "#2B6E5B", "#234C8A", "#9B2C2C", "#B76E22", "#5B3E7A", "#2D6A9F", "#47593F"
};

constexpr const char* kPlayableIds[3] = { "MEX", "ARG", "COL" };

constexpr double kPi = 3.14159265358979323846;

void RustLogBridge(int32_t level, const char* tag, const char* message) {
    LogLevel lvl = LogLevel::Info;
    if (level == 0) lvl = LogLevel::Debug;
    else if (level == 2) lvl = LogLevel::Warn;
    else if (level == 3) lvl = LogLevel::Error;
    else if (level == 4) lvl = LogLevel::Vulkan;
    LogManager::Instance().Log(
        lvl,
        tag ? std::string(tag) : std::string("Rust"),
        message ? std::string(message) : std::string()
    );
}

struct BillTemplateItem {
    const char* key;
    const char* label;
    double value;
    double min_value;
    double max_value;
    double step;
    const char* unit;
};

std::vector<BillTemplateItem> GetBillTemplates(const std::string& category) {
    if (category == "impuestos") {
        return {
            { "corp_tax", "Impuesto Corporativo", 28.0, 15.0, 42.0, 1.0, "%" },
            { "vat_rate", "IVA General", 16.0, 8.0, 25.0, 0.5, "%" },
            { "wealth_tax", "Grandes Patrimonios", 0.5, 0.0, 3.0, 0.25, "%" },
        };
    }
    if (category == "salud") {
        return {
            { "health_budget", "Presupuesto de Salud", 5.0, 2.0, 9.0, 0.25, "% PIB" },
            { "private_participation", "Participación Privada", 30.0, 0.0, 80.0, 5.0, "%" },
        };
    }
    if (category == "educacion") {
        return {
            { "edu_budget", "Presupuesto Educativo", 5.2, 2.5, 9.0, 0.25, "% PIB" },
            { "merit_bonus", "Bono por Evaluación", 15.0, 0.0, 40.0, 5.0, "%" },
        };
    }
    if (category == "trabajo") {
        return {
            { "min_wage_delta", "Ajuste Salario Mínimo", 6.0, -5.0, 20.0, 1.0, "%" },
            { "weekly_hours", "Jornada Semanal", 44.0, 35.0, 48.0, 1.0, "hrs" },
        };
    }
    if (category == "ambiente") {
        return {
            { "carbon_tax", "Impuesto al Carbono", 18.0, 0.0, 60.0, 2.0, "USD/t" },
            { "renewable_target", "Meta Renovable 2035", 40.0, 10.0, 90.0, 5.0, "%" },
        };
    }
    if (category == "seguridad") {
        return {
            { "police_budget", "Presupuesto Policial", 2.4, 1.0, 5.0, 0.2, "% PIB" },
            { "penalty_level", "Rigor Penal", 5.0, 1.0, 10.0, 1.0, "niv" },
        };
    }
    return {
        { "public_investment", "Inversión en Infraestructura", 5.0, 1.0, 9.0, 0.25, "% PIB" },
        { "energy_subsidy", "Subsidio Energético", 1.5, 0.0, 5.0, 0.25, "% PIB" },
    };
}

std::string CategoryDisplayName(const std::string& cat) {
    if (cat == "impuestos") return "Impuestos";
    if (cat == "salud") return "Salud";
    if (cat == "educacion") return "Educación";
    if (cat == "trabajo") return "Trabajo";
    if (cat == "ambiente") return "Ambiente";
    if (cat == "seguridad") return "Seguridad";
    return "Economía";
}

std::string CountryDisplayName(const std::string& id) {
    if (id == "MEX") return "México";
    if (id == "ARG") return "Argentina";
    if (id == "COL") return "Colombia";
    return id;
}

std::string ScreenFilePath(const std::string& screen_id) {
    return "screens/" + screen_id + "_screen.rml";
}

void EnsureDir(const std::string& path) {
    if (path.empty()) return;
    mkdir(path.c_str(), 0755);
}

std::string ReadDiskFile(const std::string& full_path) {
    std::ifstream ifs(full_path, std::ios::binary);
    if (!ifs.is_open()) return {};
    std::ostringstream oss;
    oss << ifs.rdbuf();
    return oss.str();
}

bool WriteDiskFile(const std::string& full_path, const std::string& content) {
    std::ofstream ofs(full_path, std::ios::binary | std::ios::trunc);
    if (!ofs.is_open()) return false;
    ofs.write(content.data(), static_cast<std::streamsize>(content.size()));
    return ofs.good();
}

nlohmann::json ParseJsonSafe(const std::string& text, nlohmann::json fallback) {
    if (text.empty()) return fallback;
    auto parsed = nlohmann::json::parse(text, nullptr, false);
    if (parsed.is_discarded()) return fallback;
    return parsed;
}

std::string FormatDouble(double val, int decimals = 1) {
    std::ostringstream oss;
    oss << std::fixed << std::setprecision(decimals) << val;
    return oss.str();
}

} // namespace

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

void AppController::InitEngine(AAssetManager* asset_mgr, const std::string& files_dir) {
    m_asset_mgr = asset_mgr;
    m_files_dir = files_dir;

    EnsureDir(m_files_dir + "/saves");
    EnsureDir(m_files_dir + "/mods");
    EnsureDir(m_files_dir + "/mods/lua_scripts");
    EnsureDir(m_files_dir + "/mods/ui");

    pulso_set_log_callback(&RustLogBridge);

    if (!m_engine) {
        m_engine = pulso_engine_create();
        std::string info = TakeRustString(pulso_get_engine_info());
        LogManager::Instance().Log(LogLevel::Info, "Controller", "Motor Rust iniciado: " + info);
    }

    if (m_ideologies.empty()) {
        std::string cat = TakeRustString(pulso_get_ideology_catalog_json());
        m_ideologies = ParseJsonSafe(cat, nlohmann::json::array());
    }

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
    if (!m_vk_ctx) {
        m_vk_ctx = std::make_unique<VulkanContext>();
    }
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

bool AppController::SetupRmlContext(Rml::RenderInterface* iface, int width, int height) {
    m_width = std::max(1, width);
    m_height = std::max(1, height);
    m_dp_ratio = std::max(
        0.75f,
        std::min(static_cast<float>(m_width) / 1280.0f, static_cast<float>(m_height) / 720.0f)
    );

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
    m_context->SetDimensions(Rml::Vector2i(m_width, m_height));
    m_context->SetDensityIndependentPixelRatio(m_dp_ratio);
    return true;
}

bool AppController::InitGL(int width, int height) {
    m_using_vulkan = false;
    m_render_ready = false;

    if (!m_render_gl->InitGL()) {
        ReportFatalError("Error inicializando OpenGL ES 3.0", "No se pudo inicializar RmlRenderGLES3 en el contexto EGL.");
        return false;
    }
    m_render_gl->SetViewport(std::max(1, width), std::max(1, height));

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
            LoadMapAssetsIntoRust(false);
        }
    }

    m_render_ready = true;
    LogManager::Instance().Log(LogLevel::Info, "Controller", "Backend activo: OpenGL ES 3.0 (Rust glow + RmlUi 6.2).");
    LoadShellDocument();
    NavigateTo(m_current_screen, false);
    return true;
}

bool AppController::InitVulkan(ANativeWindow* window, int width, int height) {
    m_using_vulkan = true;
    m_render_ready = false;
    DestroyVulkan();

    m_width = std::max(1, width);
    m_height = std::max(1, height);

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
            kSpvMapGlbVert,
            kSpvMapGlbVertSize,
            kSpvMapGlbFrag,
            kSpvMapGlbFragSize
        ));
        if (vk_res == "OK") {
            m_map_vk_initialized = true;
            m_map_assets_vk_loaded = false;
            LoadMapAssetsIntoRust(true);
        } else {
            m_map_vk_initialized = false;
            LogManager::Instance().Log(LogLevel::Error, "RustVK", "Fallo inicializando mapa Vulkan: " + vk_res);
            ReportFatalError("Error inicializando mapa 3D en Rust (Vulkan 1.1)", vk_res);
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
    NavigateTo(m_current_screen, false);
    return true;
}

void AppController::Resize(int width, int height) {
    m_width = std::max(1, width);
    m_height = std::max(1, height);
    m_dp_ratio = std::max(
        0.75f,
        std::min(static_cast<float>(m_width) / 1280.0f, static_cast<float>(m_height) / 720.0f)
    );
    if (m_render_gl) m_render_gl->SetViewport(m_width, m_height);
    if (m_context) {
        m_context->SetDimensions(Rml::Vector2i(m_width, m_height));
        m_context->SetDensityIndependentPixelRatio(m_dp_ratio);
    }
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
    m_dp_ratio = std::max(
        0.75f,
        std::min(static_cast<float>(m_width) / 1280.0f, static_cast<float>(m_height) / 720.0f)
    );
    if (m_render_vk) m_render_vk->SetViewport(m_width, m_height);
    if (m_context) {
        m_context->SetDimensions(Rml::Vector2i(m_width, m_height));
        m_context->SetDensityIndependentPixelRatio(m_dp_ratio);
    }
}

void AppController::DestroyGL() {
    if (!m_using_vulkan) {
        m_render_ready = false;
    }
    m_map_gl_initialized = false;
    m_map_assets_gl_loaded = false;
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
    if (m_engine) {
        pulso_engine_destroy(m_engine);
        m_engine = nullptr;
    }
}

bool AppController::LoadAssetsAndFonts() {
    auto load_buffer_from_candidates = [this](const std::vector<std::string>& disk_paths,
                                              const std::vector<std::string>& asset_paths,
                                              std::string& out_source) -> const std::vector<Rml::byte>* {
        for (const auto& path : disk_paths) {
            if (path.empty()) continue;
            auto data = ReadDiskBytes(path);
            if (!data.empty()) {
                auto holder = std::make_unique<std::vector<Rml::byte>>(std::move(data));
                const auto* ptr = holder.get();
                m_font_buffers.push_back(std::move(holder));
                out_source = path;
                return ptr;
            }
        }
        for (const auto& rel : asset_paths) {
            auto raw = ReadAssetBytes(rel);
            if (!raw.empty()) {
                auto holder = std::make_unique<std::vector<Rml::byte>>(raw.begin(), raw.end());
                const auto* ptr = holder.get();
                m_font_buffers.push_back(std::move(holder));
                out_source = "assets/" + rel;
                return ptr;
            }
        }
        return nullptr;
    };

    auto register_family = [](const std::vector<Rml::byte>* buf,
                              const char* family,
                              Rml::Style::FontWeight weight,
                              bool fallback_face) -> bool {
        if (!buf || buf->empty()) return false;
        Rml::Span<const Rml::byte> span(buf->data(), buf->size());
        return Rml::LoadFontFace(span, family, Rml::Style::FontStyle::Normal, weight, fallback_face);
    };

    std::string mod_regular = m_files_dir.empty() ? std::string() : (m_files_dir + "/mods/ui/fonts/PulsoSans.ttf");
    std::string mod_bold = m_files_dir.empty() ? std::string() : (m_files_dir + "/mods/ui/fonts/PulsoSans-Bold.ttf");

    std::string reg_src;
    const auto* reg_buf = load_buffer_from_candidates(
        {
            mod_regular,
            "/system/fonts/Roboto-Regular.ttf",
            "/system/fonts/RobotoStatic-Regular.ttf",
            "/system/fonts/DroidSans.ttf",
            "/system/fonts/NotoSans-Regular.ttf",
            "/system/fonts/NotoSansLatin-Regular.ttf",
        },
        { "ui/fonts/PulsoSans.ttf" },
        reg_src
    );

    bool loaded_regular = false;
    if (reg_buf) {
        // Registra la fuente explícitamente bajo "PulsoSans" (usada por theme.rcss) y "Roboto".
        bool ok_pulso = register_family(reg_buf, "PulsoSans", Rml::Style::FontWeight::Normal, false);
        bool ok_roboto = register_family(reg_buf, "Roboto", Rml::Style::FontWeight::Normal, false);
        register_family(reg_buf, "", Rml::Style::FontWeight::Auto, true);
        loaded_regular = ok_pulso || ok_roboto;
        LogManager::Instance().Log(
            loaded_regular ? LogLevel::Info : LogLevel::Error,
            "Fonts",
            "Regular: " + reg_src + " (" + std::to_string(reg_buf->size()) + " B) PulsoSans=" +
                (ok_pulso ? "OK" : "FAIL")
        );
    } else {
        LogManager::Instance().Log(LogLevel::Error, "Fonts", "No se encontró ninguna fuente TTF regular.");
    }

    std::string bold_src;
    const auto* bold_buf = load_buffer_from_candidates(
        {
            mod_bold,
            "/system/fonts/Roboto-Bold.ttf",
            "/system/fonts/RobotoStatic-Bold.ttf",
            "/system/fonts/DroidSans-Bold.ttf",
        },
        { "ui/fonts/PulsoSans-Bold.ttf" },
        bold_src
    );
    const auto* effective_bold = bold_buf ? bold_buf : reg_buf;
    if (effective_bold) {
        bool ok_bold = register_family(effective_bold, "PulsoSans", Rml::Style::FontWeight::Bold, false);
        register_family(effective_bold, "Roboto", Rml::Style::FontWeight::Bold, false);
        LogManager::Instance().Log(
            ok_bold ? LogLevel::Info : LogLevel::Warn,
            "Fonts",
            "Bold: " + (bold_buf ? bold_src : (reg_src + " [fallback]"))
        );
    }

    std::string med_src;
    const auto* med_buf = load_buffer_from_candidates(
        {
            "/system/fonts/Roboto-Medium.ttf",
            "/system/fonts/RobotoStatic-Medium.ttf",
        },
        {},
        med_src
    );
    if (med_buf) {
        register_family(med_buf, "PulsoSans", static_cast<Rml::Style::FontWeight>(500), false);
    }

    return loaded_regular;
}

bool AppController::LoadMapAssetsIntoRust(bool for_vulkan) {
    if (!m_engine || !m_asset_mgr) return false;
    if (for_vulkan && m_map_assets_vk_loaded) return true;
    if (!for_vulkan && m_map_assets_gl_loaded) return true;

    std::vector<uint8_t> glb = ReadAssetBytes("data/map/world_political_map.glb");
    if (!glb.empty()) {
        std::string res = for_vulkan
            ? TakeRustString(pulso_map_load_glb_vk(m_engine, glb.data(), glb.size()))
            : TakeRustString(pulso_map_load_glb(m_engine, glb.data(), glb.size()));
        LogManager::Instance().Log(
            for_vulkan ? LogLevel::Vulkan : LogLevel::Info,
            "MapLoader",
            res
        );
    } else {
        LogManager::Instance().Log(LogLevel::Warn, "MapLoader", "No se encontró data/map/world_political_map.glb en assets.");
    }

    std::string world_json = ReadAssetText("data/map/world_countries.json");
    if (!world_json.empty()) {
        pulso_map_load_world_countries_json(m_engine, world_json.c_str());
    }

    for (const char* cid : kPlayableIds) {
        if (m_playable_jsons.contains(cid)) {
            std::string json_str = m_playable_jsons[cid].get<std::string>();
            pulso_map_append_playable_json(m_engine, json_str.c_str());
        }
    }

    if (for_vulkan) m_map_assets_vk_loaded = !glb.empty();
    else m_map_assets_gl_loaded = !glb.empty();
    return !glb.empty();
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
    BindShellEvents();
    return true;
}

void AppController::ReloadUiFromDisk() {
    if (!m_context) return;
    if (m_event_dispatch_depth > 0) {
        m_pending_reload_ui = true;
        return;
    }
    Rml::Factory::ClearStyleSheetCache();
    Rml::Factory::ClearTemplateCache();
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
    auto listener = std::make_unique<ActionListener>(std::move(fn), &m_event_dispatch_depth);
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

    const char* tabs[6] = { "world_map", "party", "parliament", "laws", "presidency", "settings" };
    for (const char* tab : tabs) {
        std::string tab_id(tab);
        add_shell_click("nav-" + tab_id, [this, tab_id](Rml::Event&) {
            NavigateTo(tab_id, true);
        });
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
    if (push_history && screen_id != m_current_screen && !m_current_screen.empty()) {
        m_history.push_back(m_current_screen);
        if (m_history.size() > 24) m_history.erase(m_history.begin());
    }
    m_current_screen = screen_id;

    ClearScreenListeners();
    m_map_pointer_id = -1;
    m_map_dragging = false;

    std::string rel = ScreenFilePath(screen_id);
    std::string rml_body;

    if (!m_files_dir.empty()) {
        rml_body = ReadDiskFile(m_files_dir + "/mods/ui/" + rel);
    }
    if (rml_body.empty()) {
        rml_body = ReadAssetText("ui/" + rel);
    }

    SetInnerRml("content-host", rml_body);
    UpdateChromeBars();
    BindScreenEvents(screen_id);
    RefreshActiveScreen();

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
    if (m_event_dispatch_depth == 0) {
        m_retired_listeners.clear();
    }
}

void AppController::UpdateChromeBars() {
    bool show_bars = m_in_game &&
        (m_current_screen == "world_map" ||
         m_current_screen == "party" ||
         m_current_screen == "parliament" ||
         m_current_screen == "laws" ||
         m_current_screen == "presidency");
    SetVisible("top-bar", show_bars);
    SetVisible("bottom-bar", show_bars);

    const char* tabs[6] = { "world_map", "party", "parliament", "laws", "presidency", "settings" };
    for (const char* tab : tabs) {
        std::string tab_id(tab);
        SetButtonClass("nav-" + tab_id, "btn-tab btn-ochre", "btn-tab btn-navy-alt", m_current_screen == tab_id);
    }
    UpdateTopBarStats();
}

void AppController::UpdateTopBarStats() {
    SetButtonClass("btn-pause", "btn-speed btn-red", "btn-speed btn-navy-alt", m_paused);
    SetButtonClass("btn-1x", "btn-speed btn-ochre", "btn-speed btn-navy-alt", !m_paused && std::fabs(m_speed - 1.0f) < 0.1f);
    SetButtonClass("btn-2x", "btn-speed btn-ochre", "btn-speed btn-navy-alt", !m_paused && std::fabs(m_speed - 2.0f) < 0.1f);
    SetButtonClass("btn-5x", "btn-speed btn-ochre", "btn-speed btn-navy-alt", !m_paused && std::fabs(m_speed - 5.0f) < 0.1f);

    if (m_summary.empty() || !m_summary.is_object()) return;

    std::string country_name = m_summary.value("country_name", std::string("Pulso Cívico"));
    SetText("lbl-title-top", country_name);
    SetText("lbl-date", m_summary.value("date", std::string("01 Ene 2027")));

    double approval = 0.0;
    int seats = 0;
    double treasury = 0.0;
    std::string party_hex = "#235382";
    int sec_seed = 1;
    std::string sec_gender = "Masculine";
    int sec_age = 40;

    if (m_summary.contains("player_party") && m_summary["player_party"].is_object()) {
        const auto& pp = m_summary["player_party"];
        approval = pp.value("national_support", 0.0);
        seats = pp.value("lower_seats", 0);
        treasury = pp.value("treasury", 0.0);
        party_hex = pp.value("color_hex", std::string("#235382"));
        if (pp.contains("secretary") && pp["secretary"].is_object()) {
            const auto& sec = pp["secretary"];
            sec_seed = sec.value("portrait_seed", 1);
            sec_gender = sec.value("gender", std::string("Masculine"));
            sec_age = sec.value("age", 40);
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
            NavigateTo("new_game", true);
        });
        OnClick("btn-load-game", [this](Rml::Event&) {
            if (LoadGameFromDisk()) {
                m_in_game = true;
                NavigateTo("world_map", true);
            } else {
                SetText("title-status", "No hay partida guardada todavía.");
            }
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
        OnClick("ng-btn-zin", [this](Rml::Event&) { if (m_engine) pulso_map_zoom_by(m_engine, 0.78f); });
        OnClick("ng-btn-zout", [this](Rml::Event&) { if (m_engine) pulso_map_zoom_by(m_engine, 1.28f); });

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
        OnClick("wm-btn-zin", [this](Rml::Event&) { if (m_engine) pulso_map_zoom_by(m_engine, 0.78f); });
        OnClick("wm-btn-zout", [this](Rml::Event&) { if (m_engine) pulso_map_zoom_by(m_engine, 1.28f); });
        OnClick("wm-btn-close", [this](Rml::Event&) {
            m_selected_state_id.clear();
            SetVisible("wm-info-panel", false);
        });
        OnClick("wm-btn-camp", [this](Rml::Event&) {
            if (!m_engine || m_selected_state_id.empty()) return;
            std::string res = TakeRustString(pulso_schedule_campaign(m_engine, m_selected_state_id.c_str(), "rally", 1));
            auto j = ParseJsonSafe(res, nlohmann::json::object());
            SetText("wm-banner", j.value("message", res.empty() ? std::string("Mitin programado.") : res));
            RefreshSummaryCache();
            UpdateTopBarStats();
        });
        OnClick("wm-btn-speech", [this](Rml::Event&) {
            if (!m_engine || m_selected_state_id.empty()) return;
            std::string res = TakeRustString(pulso_deliver_speech(m_engine, "economia", "moderado", m_selected_state_id.c_str()));
            auto j = ParseJsonSafe(res, nlohmann::json::object());
            SetText("wm-banner", j.value("message", res.empty() ? std::string("Discurso emitido.") : res));
            RefreshSummaryCache();
            UpdateTopBarStats();
        });
        return;
    }

    if (screen_id == "party_setup") {
        OnClick("ps-btn-back", [this](Rml::Event&) { NavigateTo("new_game", false); });
        OnClick("ps-tab-exist", [this](Rml::Event&) {
            m_setup_mode_create = false;
            SetVisible("ps-mode-existing", true);
            SetVisible("ps-mode-create", false);
            SetButtonClass("ps-tab-exist", "btn-blue", "btn-navy-alt", true);
            SetButtonClass("ps-tab-new", "btn-green", "btn-navy-alt", false);
        });
        OnClick("ps-tab-new", [this](Rml::Event&) {
            m_setup_mode_create = true;
            SetVisible("ps-mode-existing", false);
            SetVisible("ps-mode-create", true);
            SetButtonClass("ps-tab-exist", "btn-blue", "btn-navy-alt", false);
            SetButtonClass("ps-tab-new", "btn-green", "btn-navy-alt", true);
        });
        OnClick("ps-sub-members", [this](Rml::Event&) {
            m_setup_sub_custom = false;
            SetVisible("ps-members-panel", true);
            SetVisible("ps-custom-panel", false);
            SetButtonClass("ps-sub-members", "btn-blue fill", "btn-navy-alt fill", true);
            SetButtonClass("ps-sub-custom", "btn-ochre fill", "btn-navy-alt fill", false);
        });
        OnClick("ps-sub-custom", [this](Rml::Event&) {
            m_setup_sub_custom = true;
            SetVisible("ps-members-panel", false);
            SetVisible("ps-custom-panel", true);
            SetButtonClass("ps-sub-members", "btn-blue fill", "btn-navy-alt fill", false);
            SetButtonClass("ps-sub-custom", "btn-ochre fill", "btn-navy-alt fill", true);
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
            auto j = ParseJsonSafe(res, nlohmann::json::object());
            SetText("py-feedback", j.value("message", res.empty() ? std::string("Campaña agendada.") : res));
            RefreshSummaryCache();
            RefreshPartyScreen();
            UpdateTopBarStats();
        });
        OnClick("py-btn-speak", [this](Rml::Event&) {
            if (!m_engine) return;
            std::string topic = GetSelectValue("py-topic-opt");
            std::string tone = GetSelectValue("py-tone-opt");
            std::string res = TakeRustString(pulso_deliver_speech(m_engine, topic.c_str(), tone.c_str(), ""));
            auto j = ParseJsonSafe(res, nlohmann::json::object());
            SetText("py-feedback", j.value("message", res.empty() ? std::string("Mensaje emitido.") : res));
            RefreshSummaryCache();
            RefreshPartyScreen();
            UpdateTopBarStats();
        });
        return;
    }

    if (screen_id == "laws") {
        OnClick("lw-btn-new", [this](Rml::Event&) {
            m_editing_base_law_id.clear();
            LoadNewBillCategory(GetSelectValue("lw-cat-opt").empty() ? "economia" : GetSelectValue("lw-cat-opt"));
        });
        OnChange("lw-cat-opt", [this](Rml::Event&) {
            std::string cat = GetSelectValue("lw-cat-opt");
            if (!cat.empty()) {
                m_editing_base_law_id.clear();
                LoadNewBillCategory(cat);
            }
        });
        OnClick("lw-btn-submit", [this](Rml::Event&) { SubmitCurrentBill(); });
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
            SetButtonClass("st-btn-vulkan", "btn-blue", "btn-alt", true);
            SetButtonClass("st-btn-gles3", "btn-blue", "btn-alt", false);
            SetText("st-status", "Seleccionado: Vulkan 1.1 (Rust ash + RmlUi 6.2). Pulsa Guardar y Aplicar para reiniciar el motor gráfico.");
        });
        OnClick("st-btn-gles3", [this](Rml::Event&) {
            m_selected_renderer = "gles3";
            SetButtonClass("st-btn-vulkan", "btn-blue", "btn-alt", false);
            SetButtonClass("st-btn-gles3", "btn-blue", "btn-alt", true);
            SetText("st-status", "Seleccionado: OpenGL ES 3.0 (Rust glow + RmlUi 6.2). Pulsa Guardar y Aplicar si quieres cambiar.");
        });
        OnChange("st-vk-val-chk", [this](Rml::Event&) {
            m_selected_vk_validation = IsCheckboxChecked("st-vk-val-chk");
        });
        OnChange("st-fps-opt", [this](Rml::Event&) {
            int val = std::atoi(GetSelectValue("st-fps-opt").c_str());
            if (val == 30 || val == 60 || val == 120) m_selected_fps = val;
        });
        OnClick("st-btn-apply", [this](Rml::Event&) {
            bool need_restart = (m_selected_renderer != m_preferred_renderer) ||
                                (m_selected_vk_validation != m_vulkan_validation);
            m_preferred_renderer = m_selected_renderer;
            m_vulkan_validation = m_selected_vk_validation;
            m_fps_limit = m_selected_fps;
            SaveGraphicsPrefs();
            if (m_fps_cb) m_fps_cb(m_fps_limit);
            LogManager::Instance().Log(
                LogLevel::Info,
                "Settings",
                "Preferencias guardadas: renderer=" + m_preferred_renderer +
                ", vk_validation=" + (m_vulkan_validation ? "true" : "false") +
                ", fps=" + std::to_string(m_fps_limit)
            );
            if (need_restart && m_restart_cb) {
                SetText("st-status", "Aplicando backend gráfico (" + m_preferred_renderer + ")...");
                m_restart_cb();
            } else {
                SetText("st-status", "Preferencia guardada: límite " + std::to_string(m_fps_limit) + " FPS.");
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
    if (m_current_screen == "title") RefreshTitleScreen();
    else if (m_current_screen == "new_game") RefreshNewGameScreen();
    else if (m_current_screen == "world_map") RefreshWorldMapScreen();
    else if (m_current_screen == "party_setup") RefreshPartySetupScreen();
    else if (m_current_screen == "party") RefreshPartyScreen();
    else if (m_current_screen == "parliament") RefreshParliamentScreen();
    else if (m_current_screen == "laws") RefreshLawsScreen();
    else if (m_current_screen == "presidency") RefreshPresidencyScreen();
    else if (m_current_screen == "settings") RefreshSettingsScreen();
    else if (m_current_screen == "console") RefreshConsoleScreen();
}

void AppController::RefreshTitleScreen() {
    bool has_save = HasSaveFile();
    SetButtonClass("btn-load-game", "btn-blue btn-menu-md", "btn-disabled btn-menu-md", has_save);
    if (has_save) {
        SetText("title-status", "Partida guardada disponible · Países: México · Argentina · Colombia");
    } else {
        SetText("title-status", "Países disponibles: México · Argentina · Colombia");
    }
}

void AppController::RefreshNewGameScreen() {
    if (!m_preview_country_id.empty()) {
        SetText("ng-detail", "País seleccionado: " + CountryDisplayName(m_preview_country_id) + " (" + m_preview_country_id + ").");
        SetVisible("ng-btn-confirm", true);
    } else {
        SetVisible("ng-btn-confirm", false);
    }
}

void AppController::RefreshWorldMapScreen() {
    SetText("wm-btn-mode", m_overlay_mode == "player_heatmap" ? "Capa: Tu Partido" : "Capa: Líder");
    SetVisible("wm-info-panel", !m_selected_state_id.empty());
}

void AppController::StartCountryAndOpenSetup(const std::string& country_id) {
    if (!m_engine) return;
    if (!m_playable_jsons.contains(country_id)) {
        SetText("ng-status", "Falta JSON de " + country_id + " en assets/data/map/playable/.");
        return;
    }
    std::string country_json = m_playable_jsons[country_id].get<std::string>();
    int64_t seed = static_cast<int64_t>(std::time(nullptr));
    if (!pulso_start_country(m_engine, country_id.c_str(), country_json.c_str(), seed)) {
        SetText("ng-status", "No se pudo inicializar el país " + country_id);
        LogManager::Instance().Log(LogLevel::Error, "Controller", "pulso_start_country falló para " + country_id);
        return;
    }
    m_active_country_id = country_id;
    m_setup_selected_party_id.clear();
    m_selected_state_id.clear();
    m_in_game = false;
    m_paused = true;
    RefreshSummaryCache();
    NavigateTo("party_setup", true);
}

void AppController::PopulateIdeologySelects() {
    const char* req_ids[3] = { "ps-cs-ideo1", "ps-np-ideo1", "ps-np-sec-ideo1" };
    const char* opt_ids[3] = { "ps-cs-ideo2", "ps-np-ideo2", "ps-np-sec-ideo2" };

    for (const char* id : req_ids) {
        if (auto* sel = dynamic_cast<Rml::ElementFormControlSelect*>(El(id))) {
            sel->RemoveAll();
            for (const auto& item : m_ideologies) {
                std::string ideo_id = item.value("id", std::string());
                std::string name = item.value("name", ideo_id);
                if (!ideo_id.empty()) sel->Add(EscapeXml(name), ideo_id);
            }
            if (sel->GetNumOptions() > 0) sel->SetSelection(0);
        }
    }
    for (const char* id : opt_ids) {
        if (auto* sel = dynamic_cast<Rml::ElementFormControlSelect*>(El(id))) {
            sel->RemoveAll();
            sel->Add("(Ninguna — 1 ideología)", "");
            for (const auto& item : m_ideologies) {
                std::string ideo_id = item.value("id", std::string());
                std::string name = item.value("name", ideo_id);
                if (!ideo_id.empty()) sel->Add(EscapeXml(name), ideo_id);
            }
            sel->SetSelection(0);
        }
    }
}

void AppController::RefreshPartySetupScreen() {
    SetText("ps-title", "Partidos y Secretario (" + m_active_country_id + ")");
    SetVisible("ps-mode-existing", !m_setup_mode_create);
    SetVisible("ps-mode-create", m_setup_mode_create);
    SetVisible("ps-members-panel", !m_setup_sub_custom);
    SetVisible("ps-custom-panel", m_setup_sub_custom);

    PopulateIdeologySelects();
    RebuildPartySetupPartiesList();
    UpdatePartySetupPreviews();
}

void AppController::RebuildPartySetupPartiesList() {
    auto* list = El("ps-parties-list");
    if (!list) return;

    std::ostringstream rml;
    std::vector<std::string> party_ids;
    if (m_summary.contains("parties") && m_summary["parties"].is_array()) {
        for (const auto& p : m_summary["parties"]) {
            std::string pid = p.value("id", std::string());
            std::string name = p.value("name", pid);
            std::string acronym = p.value("acronym", pid);
            std::string hex = p.value("color_hex", std::string("#235382"));
            double support = p.value("national_support", 0.0);
            int seats = p.value("lower_seats", 0);
            if (m_setup_selected_party_id.empty()) m_setup_selected_party_id = pid;
            bool selected = (pid == m_setup_selected_party_id);

            rml << "<div id=\"ps-party-card-" << EscapeXml(pid) << "\" class=\""
                << (selected ? "card card-blue-border" : "card-paper")
                << "\" style=\"margin-bottom: 6dp; padding: 8dp;\">"
                << "<div class=\"row\" style=\"gap: 10dp;\">"
                << "<img class=\"avatar-sm\" style=\"width: 44dp; height: 44dp;\" src=\"svg://logo/" << UrlEncodeHash(hex) << "/64\"/>"
                << "<div class=\"col fill\" style=\"gap: 2dp;\">"
                << "<div style=\"font-size: 16dp; font-weight: bold; color: " << EscapeXml(hex) << ";\">"
                << EscapeXml(name) << " (" << EscapeXml(acronym) << ")</div>"
                << "<div class=\"text-sm\">Apoyo " << FormatDouble(support, 1) << "% · " << seats << " dip.</div>"
                << "</div>"
                << "<button id=\"ps-pick-party-" << EscapeXml(pid) << "\" class=\""
                << (selected ? "btn-blue" : "btn-navy-alt") << "\" style=\"font-size: 14dp; padding: 6dp 10dp;\">"
                << (selected ? "Elegido" : "Elegir") << "</button>"
                << "</div></div>";
            party_ids.push_back(pid);
        }
    }

    list->SetInnerRML(rml.str());
    for (const auto& pid : party_ids) {
        OnClick("ps-pick-party-" + pid, [this, pid](Rml::Event&) {
            m_setup_selected_party_id = pid;
            RebuildPartySetupPartiesList();
            RebuildPartySetupMembersList();
            UpdatePartySetupPreviews();
        });
    }
    RebuildPartySetupMembersList();
}

void AppController::RebuildPartySetupMembersList() {
    auto* list = El("ps-members-list");
    if (!list || !m_engine || m_setup_selected_party_id.empty()) return;

    std::string party_name = m_setup_selected_party_id;
    std::string party_hex = "#235382";
    std::string party_ideo = "Ideologías no disponibles";
    if (m_summary.contains("parties") && m_summary["parties"].is_array()) {
        for (const auto& p : m_summary["parties"]) {
            if (p.value("id", std::string()) == m_setup_selected_party_id) {
                party_name = p.value("name", party_name);
                party_hex = p.value("color_hex", party_hex);
                party_ideo = p.value("ideology_label", p.value("ideology_id", std::string("Moderado")));
                break;
            }
        }
    }
    SetText("ps-sel-title", party_name);
    SetText("ps-sel-ideo", party_ideo);
    SetImageSrc("ps-sel-logo", "svg://logo/" + UrlEncodeHash(party_hex) + "/80");

    std::string raw = TakeRustString(pulso_get_party_members_json(m_engine, m_setup_selected_party_id.c_str()));
    auto members = ParseJsonSafe(raw, nlohmann::json::array());
    std::ostringstream rml;
    std::vector<nlohmann::json> member_items;
    int idx = 0;
    for (const auto& m : members) {
        std::string mname = m.value("name", std::string("Integrante"));
        std::string role = m.value("role", std::string("Militante"));
        std::string occ = m.value("occupation", std::string("Político"));
        std::string gender = m.value("gender", std::string("Masculine"));
        int age = m.value("age", 40);
        int seed = m.value("portrait_seed", idx + 1);
        double sal = m.value("salary", 55000.0);

        rml << "<div class=\"card-paper\" style=\"padding: 8dp; margin-bottom: 6dp;\">"
            << "<div class=\"row\" style=\"gap: 10dp;\">"
            << "<img class=\"avatar-sm\" src=\"svg://portrait/" << seed << "/" << EscapeXml(gender) << "/" << age << "/" << UrlEncodeHash(party_hex) << "/80\"/>"
            << "<div class=\"col fill\" style=\"gap: 2dp;\">"
            << "<div style=\"font-size: 16dp; font-weight: bold;\">" << EscapeXml(mname) << "</div>"
            << "<div class=\"text-sm\">" << EscapeXml(role) << " · " << age << " años · " << EscapeXml(occ) << " · " << FormatMoney(sal) << "/mes</div>"
            << "</div>"
            << "<button id=\"ps-pick-mem-" << idx << "\" class=\"btn-green\" style=\"font-size: 14dp; padding: 6dp 10dp;\">Elegir</button>"
            << "</div></div>";
        member_items.push_back(m);
        ++idx;
    }

    list->SetInnerRML(rml.str());
    for (int i = 0; i < static_cast<int>(member_items.size()); ++i) {
        const auto m = member_items[i];
        OnClick("ps-pick-mem-" + std::to_string(i), [this, m](Rml::Event&) {
            if (!m_engine) return;
            nlohmann::json payload = {
                { "party_id", m_setup_selected_party_id },
                { "member_id", m.value("id", std::string()) }
            };
            std::string res = TakeRustString(pulso_select_party_with_member_json(m_engine, payload.dump().c_str()));
            if (res.rfind("ERR:", 0) == 0) {
                SetText("ps-feedback", res.substr(4));
                return;
            }
            m_in_game = true;
            RefreshSummaryCache();
            NavigateTo("world_map", true);
        });
    }
}

void AppController::UpdatePartySetupPreviews() {
    std::string cs_gender = GetSelectValue("ps-cs-gender");
    if (cs_gender.empty()) cs_gender = "Masculine";
    int cs_age = std::clamp(std::atoi(GetInputValue("ps-cs-age").c_str()), 22, 85);
    std::string party_hex = "#235382";
    if (m_summary.contains("parties") && m_summary["parties"].is_array()) {
        for (const auto& p : m_summary["parties"]) {
            if (p.value("id", std::string()) == m_setup_selected_party_id) {
                party_hex = p.value("color_hex", party_hex);
                break;
            }
        }
    }
    SetImageSrc(
        "ps-cs-preview",
        "svg://portrait/" + std::to_string(m_setup_custom_seed) + "/" + cs_gender + "/" + std::to_string(cs_age) + "/" + UrlEncodeHash(party_hex) + "/128"
    );

    std::string np_gender = GetSelectValue("ps-np-sec-gender");
    if (np_gender.empty()) np_gender = "Masculine";
    int np_age = std::clamp(std::atoi(GetInputValue("ps-np-sec-age").c_str()), 22, 85);
    SetImageSrc("ps-np-logo", "svg://logo/" + UrlEncodeHash(m_setup_new_color_hex) + "/96");
    SetImageSrc(
        "ps-np-sec-preview",
        "svg://portrait/" + std::to_string(m_setup_founder_seed) + "/" + np_gender + "/" + std::to_string(np_age) + "/" + UrlEncodeHash(m_setup_new_color_hex) + "/128"
    );
}

void AppController::RandomizeCustomMember() {
    m_setup_custom_seed += 7919;
    std::string raw = TakeRustString(pulso_generate_random_name(m_setup_custom_seed, m_active_country_id.c_str()));
    size_t bar = raw.find('|');
    std::string name = (bar == std::string::npos) ? raw : raw.substr(0, bar);
    if (!name.empty()) SetInputValue("ps-cs-name", name);
    UpdatePartySetupPreviews();
}

void AppController::RandomizeNewPartyFounder() {
    m_setup_founder_seed += 6271;
    std::string raw = TakeRustString(pulso_generate_random_name(m_setup_founder_seed, m_active_country_id.c_str()));
    size_t bar = raw.find('|');
    std::string name = (bar == std::string::npos) ? raw : raw.substr(0, bar);
    if (!name.empty()) SetInputValue("ps-np-sec-name", name);
    UpdatePartySetupPreviews();
}

void AppController::SelectPartySwatch(int idx) {
    if (idx < 0 || idx >= 7) return;
    m_setup_new_color_hex = kPartySwatches[idx];
    for (int i = 0; i < 7; ++i) {
        if (auto* el = El("ps-sw-" + std::to_string(i))) {
            el->SetAttribute("class", i == idx ? "swatch swatch-active" : "swatch");
        }
    }
    UpdatePartySetupPreviews();
}

void AppController::ConfirmCustomMember() {
    if (!m_engine || m_setup_selected_party_id.empty()) return;
    std::string ideo1 = GetSelectValue("ps-cs-ideo1");
    std::string ideo2 = GetSelectValue("ps-cs-ideo2");
    nlohmann::json ideos = nlohmann::json::array();
    if (!ideo1.empty()) ideos.push_back(ideo1);
    if (!ideo2.empty() && ideo2 != ideo1) ideos.push_back(ideo2);

    nlohmann::json payload = {
        { "party_id", m_setup_selected_party_id },
        { "custom_member", {
            { "name", GetInputValue("ps-cs-name") },
            { "gender", GetSelectValue("ps-cs-gender").empty() ? "Masculine" : GetSelectValue("ps-cs-gender") },
            { "age", std::clamp(std::atoi(GetInputValue("ps-cs-age").c_str()), 22, 85) },
            { "occupation", GetInputValue("ps-cs-occ") },
            { "salary", std::max(0.0, std::atof(GetInputValue("ps-cs-salary").c_str())) },
            { "ideologies", ideos },
            { "portrait_seed", m_setup_custom_seed }
        }}
    };

    std::string res = TakeRustString(pulso_select_party_with_member_json(m_engine, payload.dump().c_str()));
    if (res.rfind("ERR:", 0) == 0) {
        SetText("ps-feedback", res.substr(4));
        return;
    }
    m_in_game = true;
    RefreshSummaryCache();
    NavigateTo("world_map", true);
}

void AppController::FoundCustomParty() {
    if (!m_engine) return;
    std::string p1 = GetSelectValue("ps-np-ideo1");
    std::string p2 = GetSelectValue("ps-np-ideo2");
    nlohmann::json p_ideos = nlohmann::json::array();
    if (!p1.empty()) p_ideos.push_back(p1);
    if (!p2.empty() && p2 != p1) p_ideos.push_back(p2);

    std::string s1 = GetSelectValue("ps-np-sec-ideo1");
    std::string s2 = GetSelectValue("ps-np-sec-ideo2");
    nlohmann::json s_ideos = nlohmann::json::array();
    if (!s1.empty()) s_ideos.push_back(s1);
    if (!s2.empty() && s2 != s1) s_ideos.push_back(s2);

    nlohmann::json payload = {
        { "name", GetInputValue("ps-np-name") },
        { "acronym", GetInputValue("ps-np-acronym") },
        { "color_hex", m_setup_new_color_hex },
        { "ideologies", p_ideos },
        { "founder", {
            { "name", GetInputValue("ps-np-sec-name") },
            { "gender", GetSelectValue("ps-np-sec-gender").empty() ? "Masculine" : GetSelectValue("ps-np-sec-gender") },
            { "age", std::clamp(std::atoi(GetInputValue("ps-np-sec-age").c_str()), 22, 85) },
            { "occupation", GetInputValue("ps-np-sec-occ") },
            { "salary", std::max(0.0, std::atof(GetInputValue("ps-np-sec-salary").c_str())) },
            { "ideologies", s_ideos },
            { "portrait_seed", m_setup_founder_seed }
        }}
    };

    std::string res = TakeRustString(pulso_found_custom_party_json(m_engine, payload.dump().c_str()));
    if (res.rfind("ERR:", 0) == 0) {
        SetText("ps-feedback", res.substr(4));
        return;
    }
    m_in_game = true;
    RefreshSummaryCache();
    NavigateTo("world_map", true);
}

void AppController::RefreshPartyScreen() {
    RefreshSummaryCache();
    if (!m_summary.contains("player_party") || !m_summary["player_party"].is_object()) return;
    const auto& pp = m_summary["player_party"];
    std::string pid = pp.value("id", std::string());
    std::string hex = pp.value("color_hex", std::string("#235382"));

    SetImageSrc("py-logo", "svg://logo/" + UrlEncodeHash(hex) + "/96");
    SetText(
        "py-header-info",
        pp.value("name", std::string("Partido")) + " (" + pp.value("acronym", std::string()) + ")\n" +
        "Apoyo nacional: " + FormatDouble(pp.value("national_support", 0.0), 1) + "% · " +
        "Escaños: " + std::to_string(pp.value("lower_seats", 0)) + " Dip. / " + std::to_string(pp.value("upper_seats", 0)) + " Sen.\n" +
        "Tesorería: " + FormatMoney(pp.value("treasury", 0.0))
    );

    if (pp.contains("secretary") && pp["secretary"].is_object()) {
        const auto& sec = pp["secretary"];
        int seed = sec.value("portrait_seed", 1);
        int age = sec.value("age", 40);
        std::string gender = sec.value("gender", std::string("Masculine"));
        SetImageSrc("py-leader-mini", "svg://mini/" + std::to_string(seed) + "/" + gender + "/" + std::to_string(age) + "/" + UrlEncodeHash(hex) + "/80");
        SetImageSrc("py-sec-portrait", "svg://portrait/" + std::to_string(seed) + "/" + gender + "/" + std::to_string(age) + "/" + UrlEncodeHash(hex) + "/96");
        SetText(
            "py-sec-info",
            "Secretario General: " + sec.value("name", std::string("Dirigente")) + "\n" +
            std::to_string(age) + " años · " + sec.value("occupation", std::string("Político")) + "\n" +
            "Sueldo: " + FormatMoney(sec.value("salary", 0.0)) + "/mes"
        );
    }

    if (auto* sel = dynamic_cast<Rml::ElementFormControlSelect*>(El("py-state-opt"))) {
        std::string prev = sel->GetValue();
        sel->RemoveAll();
        if (m_summary.contains("states") && m_summary["states"].is_array()) {
            for (const auto& st : m_summary["states"]) {
                std::string sid = st.value("id", std::string());
                std::string sname = st.value("name", sid);
                if (!sid.empty()) sel->Add(EscapeXml(sname), sid);
            }
        }
        if (!prev.empty()) sel->SetValue(prev);
        else if (sel->GetNumOptions() > 0) sel->SetSelection(0);
    }

    if (m_engine && !pid.empty()) {
        std::string raw = TakeRustString(pulso_get_party_relations_json(m_engine, pid.c_str()));
        auto rels = ParseJsonSafe(raw, nlohmann::json::array());
        std::ostringstream rml;
        for (const auto& r : rels) {
            std::string pname = r.value("party_name", r.value("party_id", std::string()));
            double score = r.value("relation", 50.0);
            std::string tone = score >= 65.0 ? "#2E6F4E" : (score <= 35.0 ? "#9B2C2C" : "#596673");
            rml << "<div class=\"row\" style=\"border-bottom: 1dp #EBE7DE; padding-bottom: 4dp;\">"
                << "<div class=\"text-body fill\" style=\"font-size: 14dp;\">" << EscapeXml(pname) << "</div>"
                << "<div style=\"font-size: 14dp; font-weight: bold; color: " << tone << ";\">"
                << FormatDouble(score, 0) << "/100</div></div>";
        }
        SetInnerRml("py-relations-list", rml.str().empty() ? "<div class=\"text-sm\">Sin relaciones registradas.</div>" : rml.str());
    }

    std::ostringstream camp_rml;
    if (m_summary.contains("campaigns") && m_summary["campaigns"].is_array()) {
        int shown = 0;
        for (const auto& c : m_summary["campaigns"]) {
            camp_rml << "<div class=\"text-sm\">• " << EscapeXml(c.value("label", c.value("kind", std::string("Campaña"))))
                     << " (" << EscapeXml(c.value("state_name", c.value("state_id", std::string()))) << ")</div>";
            if (++shown >= 8) break;
        }
    }
    SetInnerRml("py-campaigns-list", camp_rml.str().empty() ? "<div class=\"text-sm\">Sin campañas agendadas aún.</div>" : camp_rml.str());
}

void AppController::UpdateHemicycleSvg() {
    if (m_using_vulkan && !m_render_vk) return;
    if (!m_using_vulkan && !m_render_gl) return;

    int total_seats = 0;
    std::vector<std::string> seat_colors;
    if (m_summary.contains("parties") && m_summary["parties"].is_array()) {
        for (const auto& p : m_summary["parties"]) {
            int n = std::max(0, p.value("lower_seats", 0));
            std::string hex = p.value("color_hex", std::string("#596673"));
            total_seats += n;
            for (int i = 0; i < n; ++i) seat_colors.push_back(hex);
        }
    }
    if (total_seats <= 0) return;

    const int maj = (total_seats / 2) + 1;
    const int width = 460;
    const int height = 260;
    const double cx = width * 0.5;
    const double cy = height - 22.0;
    const int rows = 6;
    const double inner_r = 78.0;
    const double outer_r = 212.0;
    const double row_step = (outer_r - inner_r) / (rows - 1);

    std::vector<int> row_caps(rows, 0);
    double sum_r = 0.0;
    for (int r = 0; r < rows; ++r) sum_r += inner_r + r * row_step;
    int assigned = 0;
    for (int r = 0; r < rows; ++r) {
        double rad = inner_r + r * row_step;
        row_caps[r] = (r == rows - 1)
            ? std::max(1, total_seats - assigned)
            : std::max(1, static_cast<int>(std::round(total_seats * (rad / sum_r))));
        assigned += row_caps[r];
    }

    std::ostringstream svg;
    svg << "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"" << width << "\" height=\"" << height
        << "\" viewBox=\"0 0 " << width << " " << height << "\">";

    int seat_idx = 0;
    for (int r = 0; r < rows; ++r) {
        double rad = inner_r + r * row_step;
        int count = row_caps[r];
        double dot_r = std::max(2.6, std::min(6.0, (kPi * rad / std::max(1, count)) * 0.34));
        for (int i = 0; i < count && seat_idx < total_seats; ++i, ++seat_idx) {
            double t = (count == 1) ? 0.5 : static_cast<double>(i) / static_cast<double>(count - 1);
            double angle = kPi * (1.0 - t);
            double x = cx + std::cos(angle) * rad;
            double y = cy - std::sin(angle) * rad;
            svg << "<circle cx=\"" << FormatDouble(x, 1) << "\" cy=\"" << FormatDouble(y, 1)
                << "\" r=\"" << FormatDouble(dot_r, 1) << "\" fill=\"" << seat_colors[seat_idx] << "\"/>";
        }
    }

    svg << "<text x=\"" << cx << "\" y=\"" << (cy - 18.0) << "\" text-anchor=\"middle\" "
        << "font-family=\"sans-serif\" font-size=\"17\" font-weight=\"bold\" fill=\"#1F3448\">"
        << total_seats << " escaños · Mayoría: " << maj << "</text>";
    svg << "</svg>";

    static uint32_t s_hemi_ver = 1;
    ++s_hemi_ver;
    if (m_using_vulkan) {
        m_render_vk->RegisterCustomSvg("hemicycle", svg.str());
    } else {
        m_render_gl->RegisterCustomSvg("hemicycle", svg.str());
    }
    SetImageSrc("pa-hemicycle", "svg://custom/hemicycle?v=" + std::to_string(s_hemi_ver));
    SetText("pa-seat-summary", "Total Cámara Baja: " + std::to_string(total_seats) + " · Mayoría simple: " + std::to_string(maj));
}

void AppController::RefreshParliamentScreen() {
    RefreshSummaryCache();
    UpdateHemicycleSvg();

    std::ostringstream bills_rml;
    std::vector<std::string> bill_ids;
    if (m_summary.contains("active_bills") && m_summary["active_bills"].is_array()) {
        for (const auto& b : m_summary["active_bills"]) {
            std::string bid = b.value("id", std::string());
            std::string title = b.value("title", std::string("Proyecto de ley"));
            std::string stage = b.value("stage", std::string("Comisión"));
            double support = b.value("yes_pct", b.value("support_pct", 50.0));
            bills_rml << "<div class=\"card\">"
                      << "<div class=\"h3\" style=\"font-size: 17dp;\">" << EscapeXml(title) << "</div>"
                      << "<div class=\"text-sm\">Etapa: " << EscapeXml(stage) << " · Apoyo estimado: " << FormatDouble(support, 1) << "%</div>"
                      << "<div class=\"vote-bar\"><div class=\"vote-yes\" style=\"width: "
                      << std::clamp(support, 0.0, 100.0) << "%;\"/></div>"
                      << "<button id=\"pa-adv-" << EscapeXml(bid) << "\" class=\"btn-blue\" style=\"font-size: 14dp;\">Forzar avance de votación</button>"
                      << "</div>";
            bill_ids.push_back(bid);
        }
    }
    SetInnerRml(
        "pa-bills-list",
        bills_rml.str().empty()
            ? "<div class=\"card\"><div class=\"text-muted\">No hay proyectos en trámite ahora. Crea uno en Leyes.</div></div>"
            : bills_rml.str()
    );
    for (const auto& bid : bill_ids) {
        OnClick("pa-adv-" + bid, [this, bid](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_force_advance_bill(m_engine, bid.c_str()));
            auto j = ParseJsonSafe(res, nlohmann::json::object());
            SetText("pa-status", j.value("message", res.empty() ? std::string("Votación avanzada.") : res));
            RefreshParliamentScreen();
            UpdateTopBarStats();
        });
    }

    std::string player_pid;
    if (m_summary.contains("player_party") && m_summary["player_party"].is_object()) {
        player_pid = m_summary["player_party"].value("id", std::string());
    }
    std::ostringstream coal_rml;
    std::vector<std::string> coal_ids;
    if (m_summary.contains("parties") && m_summary["parties"].is_array()) {
        for (const auto& p : m_summary["parties"]) {
            std::string pid = p.value("id", std::string());
            if (pid == player_pid) continue;
            std::string pname = p.value("acronym", p.value("name", pid));
            int seats = p.value("lower_seats", 0);
            std::string hex = p.value("color_hex", std::string("#596673"));
            coal_rml << "<div class=\"row\" style=\"border-bottom: 1dp #EBE7DE; padding-bottom: 4dp;\">"
                     << "<div class=\"fill\" style=\"font-size: 14dp; font-weight: bold; color: " << EscapeXml(hex) << ";\">"
                     << EscapeXml(pname) << " (" << seats << " dip.)</div>"
                     << "<button id=\"pa-coal-" << EscapeXml(pid) << "\" class=\"btn-navy-alt\" style=\"font-size: 13dp; padding: 4dp 8dp;\">Negociar</button>"
                     << "</div>";
            coal_ids.push_back(pid);
        }
    }
    SetInnerRml("pa-coalitions-list", coal_rml.str());
    for (const auto& pid : coal_ids) {
        OnClick("pa-coal-" + pid, [this, pid](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_negotiate_coalition(m_engine, pid.c_str()));
            SetText("pa-status", res.empty() ? "Conversación de coalición registrada." : res);
            RefreshParliamentScreen();
        });
    }
}

void AppController::RefreshLawsScreen() {
    RefreshSummaryCache();
    std::ostringstream rml;
    std::vector<nlohmann::json> laws;
    if (m_summary.contains("laws") && m_summary["laws"].is_array()) {
        int idx = 0;
        for (const auto& l : m_summary["laws"]) {
            std::string title = l.value("title", std::string("Ley vigente"));
            std::string cat = l.value("category", std::string("economia"));
            std::string summary = l.value("summary", std::string());
            rml << "<div class=\"card\" style=\"margin-bottom: 8dp;\">"
                << "<div class=\"h3\" style=\"font-size: 16dp;\">" << EscapeXml(title) << "</div>"
                << "<div class=\"text-sm\">Categoría: " << EscapeXml(CategoryDisplayName(cat)) << "</div>"
                << "<div class=\"text-muted\" style=\"font-size: 13dp;\">" << EscapeXml(summary) << "</div>"
                << "<button id=\"lw-reform-" << idx << "\" class=\"btn-navy-alt\" style=\"font-size: 14dp;\">Reformar</button>"
                << "</div>";
            laws.push_back(l);
            ++idx;
        }
    }
    SetInnerRml("lw-laws-list", rml.str().empty() ? "<div class=\"text-muted\">Sin leyes cargadas.</div>" : rml.str());
    for (int i = 0; i < static_cast<int>(laws.size()); ++i) {
        auto law_copy = laws[i];
        OnClick("lw-reform-" + std::to_string(i), [this, law_copy](Rml::Event&) {
            OpenReformLaw(law_copy);
        });
    }

    if (m_editing_clauses.empty()) {
        LoadNewBillCategory(m_editing_category);
    } else {
        RebuildLawClausesUI();
        UpdateLawPreview();
    }
}

void AppController::LoadNewBillCategory(const std::string& category) {
    m_editing_category = category;
    m_editing_clauses.clear();
    for (const auto& t : GetBillTemplates(category)) {
        m_editing_clauses.push_back({ t.key, t.label, t.value, t.min_value, t.max_value, t.step, t.unit });
    }
    SetText("lw-cat-lbl", "Nuevo proyecto de ley · Categoría: " + CategoryDisplayName(category));
    if (auto* sel = dynamic_cast<Rml::ElementFormControlSelect*>(El("lw-cat-opt"))) {
        sel->SetValue(category);
    }
    RebuildLawClausesUI();
    UpdateLawPreview();
}

void AppController::OpenReformLaw(const nlohmann::json& law_obj) {
    m_editing_base_law_id = law_obj.value("id", std::string());
    m_editing_category = law_obj.value("category", std::string("economia"));
    SetInputValue("lw-title", "Reforma: " + law_obj.value("title", std::string("Ley")));
    SetInputValue("lw-summary", law_obj.value("summary", std::string()));
    SetText("lw-cat-lbl", "Reforma legislativa · Categoría: " + CategoryDisplayName(m_editing_category));

    m_editing_clauses.clear();
    if (law_obj.contains("clauses") && law_obj["clauses"].is_array() && !law_obj["clauses"].empty()) {
        for (const auto& c : law_obj["clauses"]) {
            m_editing_clauses.push_back({
                c.value("key", std::string("clause")),
                c.value("label", std::string("Parámetro")),
                c.value("value", 0.0),
                c.value("min_value", 0.0),
                c.value("max_value", 100.0),
                c.value("step", 1.0),
                c.value("unit", std::string())
            });
        }
    } else {
        LoadNewBillCategory(m_editing_category);
        return;
    }
    RebuildLawClausesUI();
    UpdateLawPreview();
}

void AppController::RebuildLawClausesUI() {
    std::ostringstream rml;
    for (size_t i = 0; i < m_editing_clauses.size(); ++i) {
        const auto& c = m_editing_clauses[i];
        rml << "<div class=\"card-alt\" style=\"padding: 8dp; gap: 4dp;\">"
            << "<div class=\"row\">"
            << "<div class=\"text-body fill\" style=\"font-size: 14dp; font-weight: bold;\">" << EscapeXml(c.label) << "</div>"
            << "<div id=\"lw-cval-" << i << "\" class=\"text-feedback\" style=\"font-size: 14dp;\">"
            << FormatDouble(c.value, 2) << " " << EscapeXml(c.unit) << "</div>"
            << "</div>"
            << "<input id=\"lw-crange-" << i << "\" type=\"range\" min=\"" << c.min_value << "\" max=\"" << c.max_value
            << "\" step=\"" << c.step << "\" value=\"" << c.value << "\"/>"
            << "</div>";
    }
    SetInnerRml("lw-clauses-box", rml.str());

    for (size_t i = 0; i < m_editing_clauses.size(); ++i) {
        OnChange("lw-crange-" + std::to_string(i), [this, i](Rml::Event&) {
            double v = std::atof(GetInputValue("lw-crange-" + std::to_string(i)).c_str());
            m_editing_clauses[i].value = v;
            SetText("lw-cval-" + std::to_string(i), FormatDouble(v, 2) + " " + m_editing_clauses[i].unit);
            UpdateLawPreview();
        });
    }
}

void AppController::UpdateLawPreview() {
    if (!m_engine) return;
    nlohmann::json arr = nlohmann::json::array();
    for (const auto& c : m_editing_clauses) {
        arr.push_back({ { "key", c.key }, { "label", c.label }, { "value", c.value }, { "unit", c.unit } });
    }
    std::string res = TakeRustString(pulso_preview_law_json(m_engine, m_editing_category.c_str(), arr.dump().c_str()));
    auto j = ParseJsonSafe(res, nlohmann::json::object());
    if (j.is_object() && !j.empty()) {
        std::string txt = "Fiscal: " + FormatDouble(j.value("fiscal_impact_gdp_pct", 0.0), 2) + "% PIB · " +
                          "Crecimiento: " + FormatDouble(j.value("growth_impact", 0.0), 2) + " · " +
                          "Equidad: " + FormatDouble(j.value("equality_impact", 0.0), 2) + " · " +
                          "Aprobación: " + FormatDouble(j.value("approval_impact", 0.0), 2);
        SetText("lw-impact", "Vista previa Lua 5.5.1 — " + txt);
    }
}

void AppController::SubmitCurrentBill() {
    if (!m_engine) return;
    nlohmann::json arr = nlohmann::json::array();
    for (const auto& c : m_editing_clauses) {
        arr.push_back({
            { "key", c.key }, { "label", c.label }, { "value", c.value },
            { "min_value", c.min_value }, { "max_value", c.max_value },
            { "step", c.step }, { "unit", c.unit }
        });
    }
    std::string title = GetInputValue("lw-title");
    std::string summary = GetInputValue("lw-summary");
    bool supermaj = IsCheckboxChecked("lw-supermaj");
    std::string res = TakeRustString(pulso_submit_bill(
        m_engine,
        m_editing_base_law_id.c_str(),
        title.c_str(),
        m_editing_category.c_str(),
        summary.c_str(),
        arr.dump().c_str(),
        supermaj
    ));
    if (res.rfind("ERR:", 0) == 0) {
        SetText("lw-feedback", res.substr(4));
    } else {
        SetText("lw-feedback", "Proyecto enviado al Parlamento.");
    }
    RefreshSummaryCache();
}

void AppController::RefreshPresidencyScreen() {
    RefreshSummaryCache();
    if (m_summary.contains("president") && m_summary["president"].is_object()) {
        const auto& pr = m_summary["president"];
        int seed = pr.value("portrait_seed", 1);
        int age = pr.value("age", 52);
        std::string gender = pr.value("gender", std::string("Masculine"));
        std::string hex = pr.value("color_hex", std::string("#235382"));
        SetImageSrc("pr-portrait", "svg://portrait/" + std::to_string(seed) + "/" + gender + "/" + std::to_string(age) + "/" + UrlEncodeHash(hex) + "/120");
        SetText(
            "pr-info",
            pr.value("name", std::string("Presidente/a")) + "\n" +
            "Partido: " + pr.value("party_name", std::string("-")) + "\n" +
            "Aprobación: " + FormatDouble(pr.value("approval", 50.0), 1) + "%"
        );
    }

    if (m_summary.contains("macro") && m_summary["macro"].is_object()) {
        const auto& mc = m_summary["macro"];
        SetText(
            "pr-macro",
            "Crecimiento PIB: " + FormatDouble(mc.value("gdp_growth", 2.0), 2) + "%\n" +
            "Inflación anual: " + FormatDouble(mc.value("inflation", 4.0), 2) + "%\n" +
            "Desempleo: " + FormatDouble(mc.value("unemployment", 4.5), 2) + "%\n" +
            "Estabilidad social: " + FormatDouble(mc.value("stability", 70.0), 1) + "/100"
        );
    }

    std::ostringstream desk_rml;
    std::vector<std::string> desk_ids;
    if (m_summary.contains("presidential_desk") && m_summary["presidential_desk"].is_array()) {
        for (const auto& b : m_summary["presidential_desk"]) {
            std::string bid = b.value("id", std::string());
            desk_rml << "<div class=\"card-alt\" style=\"padding: 8dp;\">"
                     << "<div class=\"text-body\" style=\"font-weight: bold;\">" << EscapeXml(b.value("title", std::string("Decreto"))) << "</div>"
                     << "<div class=\"row\">"
                     << "<button id=\"pr-sign-" << EscapeXml(bid) << "\" class=\"btn-green fill\" style=\"font-size: 14dp;\">Promulgar</button>"
                     << "<button id=\"pr-veto-" << EscapeXml(bid) << "\" class=\"btn-red fill\" style=\"font-size: 14dp;\">Vetar</button>"
                     << "</div></div>";
            desk_ids.push_back(bid);
        }
    }
    SetInnerRml("pr-desk-list", desk_rml.str().empty() ? "<div class=\"text-sm\">No hay leyes esperando firma o veto.</div>" : desk_rml.str());
    for (const auto& bid : desk_ids) {
        OnClick("pr-sign-" + bid, [this, bid](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_presidential_decision(m_engine, bid.c_str(), true));
            SetText("pr-status", res.empty() ? "Ley promulgada." : res);
            RefreshPresidencyScreen();
        });
        OnClick("pr-veto-" + bid, [this, bid](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_presidential_decision(m_engine, bid.c_str(), false));
            SetText("pr-status", res.empty() ? "Ley vetada." : res);
            RefreshPresidencyScreen();
        });
    }

    std::ostringstream news_rml;
    if (m_summary.contains("news") && m_summary["news"].is_array()) {
        for (const auto& n : m_summary["news"]) {
            news_rml << "<div class=\"card-alt\" style=\"padding: 8dp;\">"
                     << "<div style=\"font-size: 14dp; font-weight: bold; color: #1F3448;\">"
                     << EscapeXml(n.value("headline", n.value("title", std::string("Noticia")))) << "</div>"
                     << "<div class=\"text-sm\">" << EscapeXml(n.value("body", std::string())) << "</div>"
                     << "</div>";
        }
    }
    SetInnerRml("pr-news-list", news_rml.str().empty() ? "<div class=\"text-sm\">Sin boletines recientes.</div>" : news_rml.str());
}

void AppController::RefreshSettingsScreen() {
    m_selected_fps = m_fps_limit;
    m_selected_renderer = m_preferred_renderer;
    m_selected_vk_validation = m_vulkan_validation;

    if (auto* sel = dynamic_cast<Rml::ElementFormControlSelect*>(El("st-fps-opt"))) {
        sel->SetValue(std::to_string(m_fps_limit));
    }
    SetCheckboxChecked("st-vk-val-chk", m_vulkan_validation);
    SetButtonClass("st-btn-vulkan", "btn-blue", "btn-alt", m_selected_renderer == "vulkan");
    SetButtonClass("st-btn-gles3", "btn-blue", "btn-alt", m_selected_renderer != "vulkan");

    std::string active_desc = m_using_vulkan
        ? ("Vulkan 1.1 (" + (m_vk_ctx ? m_vk_ctx->GetGpuName() : std::string("GPU")) +
           ((m_vk_ctx && m_vk_ctx->IsValidationActive()) ? ", Khronos ON)" : ", Khronos OFF)"))
        : "OpenGL ES 3.0 (Rust glow + RmlUi 6.2)";
    SetText("st-active-lbl", "Activo ahora: " + active_desc + " · Límite " + std::to_string(m_fps_limit) + " FPS");
}

void AppController::RefreshConsoleScreen() {
    auto entries = LogManager::Instance().Snapshot(m_console_filter);
    m_last_log_version = LogManager::Instance().GetVersion();

    std::string backend_lbl = m_using_vulkan
        ? ("Backend: Vulkan 1.1" + std::string((m_vk_ctx && m_vk_ctx->IsValidationActive()) ? " + Khronos ON" : " (Khronos OFF)"))
        : "Backend: OpenGL ES 3.0";
    SetText("cn-backend-lbl", backend_lbl);

    SetButtonClass("cn-flt-all", "btn-blue", "btn-navy-alt", m_console_filter == -1);
    SetButtonClass("cn-flt-err", "btn-red", "btn-navy-alt", m_console_filter == static_cast<int>(LogLevel::Error));
    SetButtonClass("cn-flt-warn", "btn-ochre", "btn-navy-alt", m_console_filter == static_cast<int>(LogLevel::Warn));
    SetButtonClass("cn-flt-info", "btn-blue", "btn-navy-alt", m_console_filter == static_cast<int>(LogLevel::Info));
    SetButtonClass("cn-flt-vk", "btn-plum", "btn-navy-alt", m_console_filter == static_cast<int>(LogLevel::Vulkan));

    if (entries.empty()) {
        SetInnerRml("cn-log-list", "<div class=\"text-muted\" style=\"font-size: 14dp;\">Sin entradas para este filtro.</div>");
        return;
    }

    std::ostringstream rml;
    int shown = 0;
    for (auto it = entries.rbegin(); it != entries.rend() && shown < 220; ++it, ++shown) {
        const char* color = LogManager::LevelColorHex(it->level);
        rml << "<div style=\"border-bottom: 1dp #EBE7DE; padding: 4dp 2dp; font-size: 12dp; color: #1E2730;\">"
            << "<span style=\"color: #596673;\">[" << EscapeXml(it->timestamp) << "] </span>"
            << "<span style=\"font-weight: bold; color: " << color << ";\">[" << LogManager::LevelName(it->level) << "] </span>"
            << "<span style=\"font-weight: bold; color: #1F3448;\">[" << EscapeXml(it->tag) << "] </span>"
            << EscapeXml(it->message)
            << "</div>";
    }
    SetInnerRml("cn-log-list", rml.str());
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
    MapRect r = GetMapViewportRect();
    if (!r.valid) return false;
    return x >= r.x && x <= (r.x + r.w) && y >= r.y && y <= (r.y + r.h);
}

void AppController::AdvanceSimulationTick(float delta_sec) {
    if (m_in_game && !m_paused && m_engine) {
        if (pulso_tick(m_engine, delta_sec)) {
            RefreshSummaryCache();
            UpdateTopBarStats();
            if (m_current_screen == "party" || m_current_screen == "parliament" || m_current_screen == "presidency") {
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
    if (!m_engine || !m_map_gl_initialized) return;
    MapRect r = GetMapViewportRect();
    if (!r.valid) return;
    int gl_y = m_height - r.y - r.h;
    pulso_map_render(m_engine, r.x, gl_y, r.w, r.h);
}

void AppController::RenderMapLayerVulkan(VkCommandBuffer cmd) {
    if (!m_engine || !m_map_vk_initialized || cmd == VK_NULL_HANDLE) return;
    MapRect r = GetMapViewportRect();
    if (!r.valid) return;
    uint64_t cmd_raw = static_cast<uint64_t>(reinterpret_cast<uintptr_t>(cmd));
    pulso_map_render_vk(m_engine, cmd_raw, r.x, r.y, r.w, r.h);
}

void AppController::RenderFrame(float delta_sec) {
    if (!m_render_ready || m_using_vulkan || !m_context) return;

    FlushDeferredUiOps();
    AdvanceSimulationTick(delta_sec);
    m_context->Update();

    glViewport(0, 0, m_width, m_height);
    glDisable(GL_SCISSOR_TEST);
    glClearColor(0.957f, 0.949f, 0.925f, 1.0f); // #F4F2EC
    glClear(GL_COLOR_BUFFER_BIT | GL_DEPTH_BUFFER_BIT);

    RenderMapLayerGL();

    m_render_gl->BeginFrame();
    m_context->Render();
    m_render_gl->EndFrame();
}

void AppController::RenderFrameVulkan(float delta_sec) {
    if (!m_render_ready || !m_using_vulkan || !m_context || !m_vk_ctx || !m_vk_ctx->IsReady()) return;

    FlushDeferredUiOps();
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

    m_render_vk->BeginFrame(cmd);
    m_context->Render();
    m_render_vk->EndFrame();

    m_vk_ctx->EndFrame(image_index, need_resize);
    if (need_resize) {
        ResizeVulkan(m_width, m_height);
    }
}

void AppController::UpdateWorldMapInspector(const nlohmann::json& pick_obj) {
    std::string kind = pick_obj.value("kind", std::string());
    std::string id = pick_obj.value("id", std::string());
    if (id.empty()) return;

    if (m_current_screen == "new_game") {
        if (kind == "country" && (id == "MEX" || id == "ARG" || id == "COL")) {
            m_preview_country_id = id;
            if (m_engine) {
                pulso_map_set_preview_highlight(m_engine, id.c_str());
                pulso_map_focus_country(m_engine, id.c_str());
            }
            SetText("ng-detail", "Seleccionado en mapa: " + CountryDisplayName(id) + " (" + id + ").");
            SetVisible("ng-btn-confirm", true);
        }
        return;
    }

    if (m_current_screen == "world_map" && kind == "state") {
        m_selected_state_id = id;
        std::string title = id;
        std::ostringstream body;
        if (m_summary.contains("states") && m_summary["states"].is_array()) {
            for (const auto& st : m_summary["states"]) {
                if (st.value("id", std::string()) == id) {
                    title = st.value("name", id);
                    body << "Población: " << st.value("population", 0) << "\n";
                    body << "Voto líder: " << st.value("leading_party_id", std::string("-")) << "\n";
                    if (st.contains("support") && st["support"].is_object()) {
                        body << "\nEncuestas:\n";
                        for (auto it = st["support"].begin(); it != st["support"].end(); ++it) {
                            body << "• " << it.key() << ": " << FormatDouble(it.value().get<double>(), 1) << "%\n";
                        }
                    }
                    break;
                }
            }
        }
        SetText("wm-popup-title", title);
        SetText("wm-popup-body", body.str());
        SetVisible("wm-info-panel", true);
    }
}

void AppController::OnTouchDown(int pointer_id, float x, float y) {
    if (!m_context) return;

    if (IsPointInMapSlot(x, y) && m_map_pointer_id == -1) {
        m_map_pointer_id = pointer_id;
        m_map_down_x = x;
        m_map_down_y = y;
        m_map_last_x = x;
        m_map_last_y = y;
        m_map_dragging = false;
        return;
    }

    Rml::TouchList list;
    list.push_back(Rml::Touch{ static_cast<Rml::TouchId>(pointer_id), Rml::Vector2f(x, y) });
    m_context->ProcessTouchStart(list, 0);
    FlushDeferredUiOps();
}

void AppController::OnTouchMove(int pointer_id, float x, float y) {
    if (!m_context) return;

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

    Rml::TouchList list;
    list.push_back(Rml::Touch{ static_cast<Rml::TouchId>(pointer_id), Rml::Vector2f(x, y) });
    m_context->ProcessTouchMove(list, 0);
    FlushDeferredUiOps();
}

void AppController::OnTouchUp(int pointer_id, float x, float y) {
    if (!m_context) return;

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

    Rml::TouchList list;
    list.push_back(Rml::Touch{ static_cast<Rml::TouchId>(pointer_id), Rml::Vector2f(x, y) });
    m_context->ProcessTouchEnd(list, 0);
    FlushDeferredUiOps();
}

void AppController::OnPinchZoom(float scale_factor, float focus_x, float focus_y) {
    if (!m_engine || scale_factor <= 0.01f) return;
    if (!IsPointInMapSlot(focus_x, focus_y)) return;
    pulso_map_zoom_by(m_engine, 1.0f / scale_factor);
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
    if (m_current_screen == "world_map" && !m_selected_state_id.empty()) {
        m_selected_state_id.clear();
        SetVisible("wm-info-panel", false);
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

void AppController::LoadGraphicsPrefs() {
    std::string raw = ReadDiskFile(m_files_dir + "/graphics_settings.json");
    auto j = ParseJsonSafe(raw, nlohmann::json::object());

    std::string ren = j.value("renderer", std::string("gles3"));
    if (ren != "vulkan" && ren != "gles3") ren = "gles3";
    m_preferred_renderer = ren;
    m_selected_renderer = ren;

    m_vulkan_validation = j.value("vulkan_validation", true);
    m_selected_vk_validation = m_vulkan_validation;

    int fps = j.value("fps_limit", 60);
    if (fps == 30 || fps == 60 || fps == 120) {
        m_fps_limit = fps;
        m_selected_fps = fps;
    }
    if (m_fps_cb) m_fps_cb(m_fps_limit);
}

void AppController::SaveGraphicsPrefs() {
    nlohmann::json j = {
        { "renderer", m_preferred_renderer },
        { "vulkan_validation", m_vulkan_validation },
        { "fps_limit", m_fps_limit }
    };
    WriteDiskFile(m_files_dir + "/graphics_settings.json", j.dump(2));
}

bool AppController::SaveGameToDisk() {
    if (!m_engine || !m_in_game) return false;
    std::string full_json = TakeRustString(pulso_get_full_state_json(m_engine));
    if (full_json.empty()) return false;
    EnsureDir(m_files_dir + "/saves");
    return WriteDiskFile(m_files_dir + "/saves/autosave.json", full_json);
}

bool AppController::LoadGameFromDisk() {
    if (!m_engine) return false;
    std::string raw = ReadDiskFile(m_files_dir + "/saves/autosave.json");
    if (raw.empty()) return false;
    if (!pulso_load_state_json(m_engine, raw.c_str())) return false;
    RefreshSummaryCache();
    return true;
}

bool AppController::HasSaveFile() const {
    struct stat st {};
    std::string path = m_files_dir + "/saves/autosave.json";
    return stat(path.c_str(), &st) == 0 && st.st_size > 16;
}

std::string AppController::ReadAssetText(const std::string& rel_path) const {
    auto bytes = ReadAssetBytes(rel_path);
    if (bytes.empty()) return {};
    return std::string(reinterpret_cast<const char*>(bytes.data()), bytes.size());
}

std::vector<uint8_t> AppController::ReadAssetBytes(const std::string& rel_path) const {
    if (!m_asset_mgr) return {};
    AAsset* asset = AAssetManager_open(m_asset_mgr, rel_path.c_str(), AASSET_MODE_BUFFER);
    if (!asset) return {};
    off_t len = AAsset_getLength(asset);
    std::vector<uint8_t> out;
    if (len > 0) {
        out.resize(static_cast<size_t>(len));
        int read_bytes = AAsset_read(asset, out.data(), out.size());
        if (read_bytes <= 0) out.clear();
        else out.resize(static_cast<size_t>(read_bytes));
    }
    AAsset_close(asset);
    return out;
}

void AppController::RefreshSummaryCache() {
    if (!m_engine) return;
    std::string raw = TakeRustString(pulso_get_summary_json(m_engine));
    m_summary = ParseJsonSafe(raw, nlohmann::json::object());
}

Rml::Element* AppController::El(const std::string& id) const {
    return m_shell_doc ? m_shell_doc->GetElementById(id) : nullptr;
}

void AppController::SetText(const std::string& id, const std::string& text) {
    if (auto* el = El(id)) {
        std::string escaped;
        escaped.reserve(text.size() + 16);
        for (char c : text) {
            if (c == '\n') escaped += "<br/>";
            else if (c == '&') escaped += "&amp;";
            else if (c == '<') escaped += "&lt;";
            else if (c == '>') escaped += "&gt;";
            else if (c == '"') escaped += "&quot;";
            else escaped.push_back(c);
        }
        el->SetInnerRML(escaped);
    }
}

void AppController::SetInnerRml(const std::string& id, const std::string& rml) {
    if (auto* el = El(id)) {
        el->SetInnerRML(rml);
    }
}

void AppController::SetVisible(const std::string& id, bool visible) {
    if (auto* el = El(id)) {
        el->SetClass("hidden", !visible);
    }
}

void AppController::SetImageSrc(const std::string& id, const std::string& uri) {
    if (auto* el = El(id)) {
        el->SetAttribute("src", uri);
    }
}

std::string AppController::GetInputValue(const std::string& id) const {
    if (auto* inp = dynamic_cast<Rml::ElementFormControlInput*>(El(id))) {
        return inp->GetValue();
    }
    return {};
}

void AppController::SetInputValue(const std::string& id, const std::string& val) {
    if (auto* inp = dynamic_cast<Rml::ElementFormControlInput*>(El(id))) {
        inp->SetValue(val);
    }
}

std::string AppController::GetSelectValue(const std::string& id) const {
    if (auto* sel = dynamic_cast<Rml::ElementFormControlSelect*>(El(id))) {
        return sel->GetValue();
    }
    return {};
}

bool AppController::IsCheckboxChecked(const std::string& id) const {
    if (auto* el = El(id)) {
        return el->HasAttribute("checked");
    }
    return false;
}

void AppController::SetCheckboxChecked(const std::string& id, bool checked) {
    if (auto* el = El(id)) {
        if (checked) el->SetAttribute("checked", "");
        else el->RemoveAttribute("checked");
    }
}

void AppController::SetButtonClass(const std::string& id, const std::string& active_cls, const std::string& inactive_cls, bool active) {
    if (auto* el = El(id)) {
        el->SetAttribute("class", active ? active_cls : inactive_cls);
    }
}

std::string AppController::TakeRustString(char* ptr) {
    if (!ptr) return {};
    std::string out(ptr);
    pulso_free_string(ptr);
    return out;
}

std::string AppController::EscapeXml(const std::string& s) {
    std::string out;
    out.reserve(s.size());
    for (char c : s) {
        switch (c) {
            case '&': out += "&amp;"; break;
            case '<': out += "&lt;"; break;
            case '>': out += "&gt;"; break;
            case '"': out += "&quot;"; break;
            case '\'': out += "&#39;"; break;
            default: out.push_back(c); break;
        }
    }
    return out;
}

std::string AppController::UrlEncodeHash(const std::string& hex) {
    if (!hex.empty() && hex.front() == '#') {
        return "%23" + hex.substr(1);
    }
    return hex;
}

std::string AppController::FormatMoney(double amount) {
    std::ostringstream oss;
    double abs_val = std::fabs(amount);
    if (abs_val >= 1000000.0) {
        oss << "$" << std::fixed << std::setprecision(2) << (amount / 1000000.0) << "M";
    } else if (abs_val >= 1000.0) {
        oss << "$" << std::fixed << std::setprecision(0) << (amount / 1000.0) << "k";
    } else {
        oss << "$" << std::fixed << std::setprecision(0) << amount;
    }
    return oss.str();
}
