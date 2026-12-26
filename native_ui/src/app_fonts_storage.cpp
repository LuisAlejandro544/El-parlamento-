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
    auto read_u16_be = [](const uint8_t* p) -> uint16_t {
        return static_cast<uint16_t>((static_cast<uint16_t>(p[0]) << 8) | static_cast<uint16_t>(p[1]));
    };
    auto read_u32_be = [](const uint8_t* p) -> uint32_t {
        return (static_cast<uint32_t>(p[0]) << 24) |
               (static_cast<uint32_t>(p[1]) << 16) |
               (static_cast<uint32_t>(p[2]) << 8) |
               static_cast<uint32_t>(p[3]);
    };

    // Inspecciona las tablas TTF/OTF (`head`, `OS/2`, `post`, `fvar`) para evitar cargar por error
    // una variante italic/oblique cuando alguna ROM de Android reemplaza fuentes del sistema.
    auto inspect_ttf_slant = [&](const std::vector<Rml::byte>& data, bool& out_is_var) -> bool {
        out_is_var = false;
        if (data.size() < 12) return false;
        const uint8_t* base = data.data();
        const uint16_t num_tables = read_u16_be(base + 4);
        if (12u + static_cast<size_t>(num_tables) * 16u > data.size()) return false;

        bool is_italic = false;
        for (uint16_t i = 0; i < num_tables; ++i) {
            const uint8_t* rec = base + 12 + i * 16;
            const uint32_t tag = read_u32_be(rec);
            const uint32_t offset = read_u32_be(rec + 8);
            const uint32_t length = read_u32_be(rec + 12);
            if (static_cast<size_t>(offset) + static_cast<size_t>(length) > data.size()) continue;

            if (tag == 0x66766172u) { // 'fvar' (fuente variable)
                out_is_var = true;
            } else if (tag == 0x68656164u && length >= 46u) { // 'head'
                const uint16_t mac_style = read_u16_be(base + offset + 44);
                if ((mac_style & 0x0002u) != 0u) is_italic = true;
            } else if (tag == 0x4F532F32u && length >= 64u) { // 'OS/2'
                const uint16_t fs_selection = read_u16_be(base + offset + 62);
                // bit 0 = ITALIC, bit 9 = OBLIQUE
                if ((fs_selection & 0x0201u) != 0u) is_italic = true;
            } else if (tag == 0x706F7374u && length >= 8u) { // 'post'
                const int32_t italic_angle = static_cast<int32_t>(read_u32_be(base + offset + 4));
                if (italic_angle != 0) is_italic = true;
            }
        }
        return is_italic;
    };

    auto load_buffer_from_candidates = [&](const std::vector<std::string>& disk_paths,
                                           const std::vector<std::string>& asset_paths,
                                           const char* role_label,
                                           bool reject_italic,
                                           std::string& out_source,
                                           bool& out_is_var) -> const std::vector<Rml::byte>* {
        auto try_accept = [&](std::vector<uint8_t>&& raw, const std::string& src) -> const std::vector<Rml::byte>* {
            if (raw.empty()) return nullptr;
            std::vector<Rml::byte> bytes(raw.begin(), raw.end());
            bool is_var = false;
            const bool is_italic = inspect_ttf_slant(bytes, is_var);
            if (reject_italic && is_italic) {
                LogManager::Instance().Log(
                    LogLevel::Warn,
                    "Fonts",
                    std::string("Omitiendo ") + role_label + " cursiva/oblicua: " + src
                );
                return nullptr;
            }
            auto holder = std::make_unique<std::vector<Rml::byte>>(std::move(bytes));
            const auto* ptr = holder.get();
            m_font_buffers.push_back(std::move(holder));
            out_source = src;
            out_is_var = is_var;
            return ptr;
        };

        for (const auto& path : disk_paths) {
            if (path.empty()) continue;
            if (const auto* ptr = try_accept(ReadDiskBytes(path), path)) {
                return ptr;
            }
        }
        for (const auto& rel : asset_paths) {
            if (const auto* ptr = try_accept(ReadAssetBytes(rel), "assets/" + rel)) {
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
    bool reg_var = false;
    const auto* reg_buf = load_buffer_from_candidates(
        {
            mod_regular,
            "/system/fonts/RobotoStatic-Regular.ttf",
            "/system/fonts/NotoSans-Regular.ttf",
            "/system/fonts/NotoSansLatin-Regular.ttf",
            "/system/fonts/Roboto-Regular.ttf",
            "/system/fonts/DroidSans.ttf",
        },
        { "ui/fonts/PulsoSans.ttf" },
        "Regular",
        true,
        reg_src,
        reg_var
    );
    if (!reg_buf) {
        reg_buf = load_buffer_from_candidates(
            { "/system/fonts/Roboto-Regular.ttf", "/system/fonts/DroidSans.ttf" },
            { "ui/fonts/PulsoSans.ttf" },
            "Regular[fallback]",
            false,
            reg_src,
            reg_var
        );
    }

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
            "Regular: " + reg_src + " (" + std::to_string(reg_buf->size()) + " B" +
                (reg_var ? ", variable" : ", estática") + ") PulsoSans=" + (ok_pulso ? "OK" : "FAIL")
        );
    } else {
        LogManager::Instance().Log(LogLevel::Error, "Fonts", "No se encontró ninguna fuente TTF regular.");
    }

    std::string bold_src;
    bool bold_var = false;
    const auto* bold_buf = load_buffer_from_candidates(
        {
            mod_bold,
            "/system/fonts/RobotoStatic-Bold.ttf",
            "/system/fonts/NotoSans-Bold.ttf",
            "/system/fonts/DroidSans-Bold.ttf",
            "/system/fonts/Roboto-Bold.ttf",
        },
        { "ui/fonts/PulsoSans-Bold.ttf" },
        "Bold",
        true,
        bold_src,
        bold_var
    );
    const auto* effective_bold = bold_buf ? bold_buf : reg_buf;
    if (effective_bold) {
        bool ok_bold = register_family(effective_bold, "PulsoSans", Rml::Style::FontWeight::Bold, false);
        register_family(effective_bold, "Roboto", Rml::Style::FontWeight::Bold, false);
        LogManager::Instance().Log(
            ok_bold ? LogLevel::Info : LogLevel::Warn,
            "Fonts",
            "Bold: " + (bold_buf ? (bold_src + (bold_var ? " (variable)" : " (estática)")) : (reg_src + " [fallback vertical]"))
        );
    }

    std::string med_src;
    bool med_var = false;
    const auto* med_buf = load_buffer_from_candidates(
        {
            "/system/fonts/RobotoStatic-Medium.ttf",
            "/system/fonts/Roboto-Medium.ttf",
        },
        {},
        "Medium",
        true,
        med_src,
        med_var
    );
    if (med_buf) {
        register_family(med_buf, "PulsoSans", static_cast<Rml::Style::FontWeight>(500), false);
        LogManager::Instance().Log(
            LogLevel::Info,
            "Fonts",
            "Medium: " + med_src + (med_var ? " (variable)" : " (estática)")
        );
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
    LogManager::Instance().Log(
        LogLevel::Warn,
        "MapLoader",
        "No se encontró world_political_map.glb(.zst) en assets."
    );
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

std::vector<uint8_t> AppController::ReadRawAssetBytes(const std::string& rel_path) const {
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

bool AppController::EnsurePackOpen(const std::string& pack_asset_path, PulsoPack*& slot, bool& attempted) const {
    if (slot) return true;
    if (attempted || !m_asset_mgr) return false;
    attempted = true;
    std::vector<uint8_t> packed = ReadRawAssetBytes(pack_asset_path);
    if (packed.empty()) {
        return false;
    }
    slot = pulso_tar_zst_open(packed.data(), packed.size());
    if (slot) {
        LogManager::Instance().Log(
            LogLevel::Info,
            "AssetPack",
            "Cargado " + pack_asset_path + " (" + std::to_string(packed.size()) + " B comprimidos)."
        );
        return true;
    }
    LogManager::Instance().Log(
        LogLevel::Warn,
        "AssetPack",
        "No se pudo descomprimir " + pack_asset_path + "; usando respaldo de archivos sueltos."
    );
    return false;
}

std::vector<uint8_t> AppController::ReadPackEntryBytes(PulsoPack* pack, const std::string& rel_path) const {
    if (!pack) return {};
    const uint8_t* ptr = nullptr;
    size_t len = 0;
    if (!pulso_tar_zst_read(pack, rel_path.c_str(), &ptr, &len) || !ptr || len == 0) {
        return {};
    }
    return std::vector<uint8_t>(ptr, ptr + len);
}

std::vector<uint8_t> AppController::ReadZstdAssetBytes(const std::string& zst_rel_path) const {
    std::vector<uint8_t> compressed = ReadRawAssetBytes(zst_rel_path);
    if (compressed.empty()) return {};
    uint8_t* raw_ptr = nullptr;
    size_t raw_len = 0;
    if (!pulso_zstd_decompress(compressed.data(), compressed.size(), &raw_ptr, &raw_len)) {
        LogManager::Instance().Log(LogLevel::Warn, "AssetPack", "Fallo al descomprimir " + zst_rel_path + ".");
        return {};
    }
    std::vector<uint8_t> out;
    if (raw_ptr && raw_len > 0) {
        out.assign(raw_ptr, raw_ptr + raw_len);
        pulso_buffer_free(raw_ptr, raw_len);
    }
    LogManager::Instance().Log(
        LogLevel::Info,
        "AssetPack",
        "Descomprimido " + zst_rel_path + ": " + std::to_string(compressed.size()) + " B -> " +
            std::to_string(out.size()) + " B."
    );
    return out;
}

void AppController::CloseAssetPacks() {
    if (m_data_pack) {
        pulso_tar_zst_close(m_data_pack);
        m_data_pack = nullptr;
    }
    m_data_pack_attempted = false;
    if (m_parliament_pack) {
        pulso_tar_zst_close(m_parliament_pack);
        m_parliament_pack = nullptr;
    }
    m_parliament_pack_attempted = false;
}

std::vector<uint8_t> AppController::ReadAssetBytes(const std::string& rel_path) const {
    if (!m_asset_mgr) return {};
    if (rel_path == "data/map/world_political_map.glb") {
        auto zst = ReadZstdAssetBytes("packs/world_political_map.glb.zst");
        if (!zst.empty()) return zst;
    } else if (rel_path.rfind("data/parliament/", 0) == 0 &&
               rel_path.size() > 4 &&
               rel_path.compare(rel_path.size() - 4, 4, ".glb") == 0) {
        if (EnsurePackOpen("packs/parliament_models.tar.zst", m_parliament_pack, m_parliament_pack_attempted)) {
            auto entry = ReadPackEntryBytes(m_parliament_pack, rel_path);
            if (!entry.empty()) return entry;
        }
    } else if (rel_path.rfind("data/", 0) == 0) {
        if (EnsurePackOpen("packs/data.tar.zst", m_data_pack, m_data_pack_attempted)) {
            auto entry = ReadPackEntryBytes(m_data_pack, rel_path);
            if (!entry.empty()) return entry;
        }
    }
    return ReadRawAssetBytes(rel_path);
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
