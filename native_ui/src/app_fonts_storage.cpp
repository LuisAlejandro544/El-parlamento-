/*
 * Carga de fuentes, assets del mapa, persistencia JSON y helpers DOM/texto para `AppController`.
 *
 * Propósito y lógica:
 * - Registra explícitamente las familias tipográficas "PulsoSans" y "Roboto" en RmlUi 6.2
 *   desde búferes persistentes (`m_font_buffers`) para evitar memoria liberada o texto invisible.
 * - Carga `.glb` y JSON del mapa hacia Rust (GLES 3.0 o Vulkan 1.1).
 * - Administra guardado/carga de preferencias y partidas, lectura de assets Android y
 *   utilidades DOM/formato reutilizadas por las 12 pantallas `.rml`.
 */

#include "app_controller.h"
#include "app_internal.h"
#include "log_manager.h"

#include <RmlUi/Core/Core.h>
#include <RmlUi/Core/Element.h>
#include <RmlUi/Core/Elements/ElementFormControlInput.h>
#include <RmlUi/Core/Elements/ElementFormControlSelect.h>
#include <sys/stat.h>

#include <cmath>
#include <iomanip>
#include <sstream>

using namespace app_internal;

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

bool AppController::LoadMapGlbStage(bool for_vulkan) {
    if (!m_engine || !m_asset_mgr) return false;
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
        if (for_vulkan) m_map_assets_vk_loaded = true;
        else m_map_assets_gl_loaded = true;
        return true;
    }
    LogManager::Instance().Log(LogLevel::Warn, "MapLoader", "No se encontró data/map/world_political_map.glb en assets.");
    return false;
}

void AppController::LoadMapWorldCountriesStage() {
    if (!m_engine || !m_asset_mgr) return;
    std::string world_json = ReadAssetText("data/map/world_countries.json");
    if (!world_json.empty()) {
        pulso_map_load_world_countries_json(m_engine, world_json.c_str());
    }
}

void AppController::LoadMapPlayableStage(const std::string& cid) {
    if (!m_engine) return;
    if (m_playable_jsons.contains(cid)) {
        std::string json_str = m_playable_jsons[cid].get<std::string>();
        pulso_map_append_playable_json(m_engine, json_str.c_str());
    }
}

bool AppController::LoadMapAssetsIntoRust(bool for_vulkan) {
    if (!m_engine || !m_asset_mgr) return false;
    if (for_vulkan && m_map_assets_vk_loaded) return true;
    if (!for_vulkan && m_map_assets_gl_loaded) return true;

    bool ok = LoadMapGlbStage(for_vulkan);
    LoadMapWorldCountriesStage();
    for (const char* cid : kPlayableIds) {
        LoadMapPlayableStage(cid);
    }
    return ok;
}

bool AppController::EnsureChamberGlbLoaded(const std::string& layout_key, bool for_vulkan) {
    if (!m_engine || !m_asset_mgr || layout_key.empty()) return false;
    if (for_vulkan && !m_chamber_vk_initialized) return false;
    if (!for_vulkan && !m_chamber_gl_initialized) return false;

    std::string& loaded_ref = for_vulkan ? m_chamber_loaded_layout_vk : m_chamber_loaded_layout_gl;
    if (loaded_ref == layout_key || loaded_ref == ("missing:" + layout_key)) {
        return loaded_ref == layout_key;
    }

    std::string rel = "data/parliament/parliament_" + layout_key + ".glb";
    std::vector<uint8_t> glb = ReadAssetBytes(rel);
    if (glb.empty()) {
        loaded_ref = "missing:" + layout_key;
        LogManager::Instance().Log(
            LogLevel::Warn,
            "ChamberLoader",
            "No se encontró " + rel + "; usando geometría arquitectónica de respaldo en Rust."
        );
        return false;
    }

    std::string res = for_vulkan
        ? TakeRustString(pulso_chamber_load_glb_vk(m_engine, layout_key.c_str(), glb.data(), glb.size()))
        : TakeRustString(pulso_chamber_load_glb(m_engine, layout_key.c_str(), glb.data(), glb.size()));
    bool ok = res.rfind("ERR:", 0) != 0;
    LogManager::Instance().Log(
        ok ? (for_vulkan ? LogLevel::Vulkan : LogLevel::Info) : LogLevel::Warn,
        "ChamberLoader",
        res
    );
    loaded_ref = ok ? layout_key : ("missing:" + layout_key);
    return ok;
}

bool AppController::EnsureDeputyGlbLoaded(bool for_vulkan) {
    if (!m_engine || !m_asset_mgr) return false;
    if (for_vulkan && !m_chamber_vk_initialized) return false;
    if (!for_vulkan && !m_chamber_gl_initialized) return false;

    std::string& state_ref = for_vulkan ? m_deputy_glb_state_vk : m_deputy_glb_state_gl;
    if (state_ref == "loaded" || state_ref == "missing") {
        return state_ref == "loaded";
    }

    const std::string rel = "data/parliament/deputy_parts.glb";
    std::vector<uint8_t> glb = ReadAssetBytes(rel);
    if (glb.empty()) {
        state_ref = "missing";
        LogManager::Instance().Log(
            LogLevel::Warn,
            "ChamberLoader",
            "No se encontró " + rel + "; usando piezas low-poly procedurales integradas en Rust."
        );
        return false;
    }

    std::string res = for_vulkan
        ? TakeRustString(pulso_chamber_load_deputy_glb_vk(m_engine, glb.data(), glb.size()))
        : TakeRustString(pulso_chamber_load_deputy_glb(m_engine, glb.data(), glb.size()));
    bool ok = res.rfind("ERR:", 0) != 0;
    LogManager::Instance().Log(
        ok ? (for_vulkan ? LogLevel::Vulkan : LogLevel::Info) : LogLevel::Warn,
        "ChamberLoader",
        res
    );
    state_ref = ok ? "loaded" : "missing";
    return ok;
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

    std::string fsize = j.value("font_size", std::string("medium"));
    if (fsize != "small" && fsize != "medium" && fsize != "large") fsize = "medium";
    m_font_size = fsize;
    m_selected_font_size = fsize;

    if (m_fps_cb) m_fps_cb(m_fps_limit);
}

void AppController::SaveGraphicsPrefs() {
    nlohmann::json j = {
        { "renderer", m_preferred_renderer },
        { "vulkan_validation", m_vulkan_validation },
        { "fps_limit", m_fps_limit },
        { "font_size", m_font_size }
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
    // `pulso_get_full_state_json` devuelve el `GameState` completo con parties, states,
    // laws, active_bills, campaigns, news, president e indicators reales desde Rust.
    std::string raw = TakeRustString(pulso_get_full_state_json(m_engine));
    auto parsed = ParseJsonSafe(raw, nlohmann::json::object());
    if (parsed.is_object() && !parsed.empty()) {
        m_summary = std::move(parsed);
        return;
    }
    m_summary = nlohmann::json::object();
}

void AppController::LoadDialogueTxtOverrides() {
    static constexpr const char* kDialogueCats[] = {
        "general", "robo", "asesinato", "pib",
        "inmigracion", "representacion", "inflacion", "impuestos",
        "justicia", "trabajo", "educacion"
    };
    int loaded_mods = 0;
    int loaded_assets = 0;
    for (const char* cat : kDialogueCats) {
        std::string txt;
        if (!m_files_dir.empty()) {
            txt = ReadDiskFile(m_files_dir + "/mods/dialogues/" + cat + ".txt");
            if (!txt.empty()) {
                ++loaded_mods;
            }
        }
        if (txt.empty() && m_asset_mgr) {
            txt = ReadAssetText(std::string("data/dialogues/") + cat + ".txt");
            if (!txt.empty()) {
                ++loaded_assets;
            }
        }
        if (!txt.empty()) {
            pulso_set_dialogue_txt(cat, txt.c_str());
        }
    }
    LogManager::Instance().Log(
        LogLevel::Info,
        "Dialogues",
        "Diálogos .txt cargados (mods=" + std::to_string(loaded_mods) +
            ", assets=" + std::to_string(loaded_assets) + ")."
    );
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
        if (!visible) {
            el->SetProperty("display", "none");
        } else {
            el->RemoveProperty("display");
        }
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
