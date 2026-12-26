/*
 * Pantallas de entrada, configuración y diagnóstico de `AppController`.
 *
 * Propósito y lógica:
 * - Implementa el refresco y la lógica de dominio para:
 *     - `title_screen.rml`
 *     - `new_game_screen.rml`
 *     - `party_setup_screen.rml` (elegir partido/miembro o fundar partido custom)
 *     - `settings_screen.rml`
 *     - `console_screen.rml`
 */

#include "app_controller.h"
#include "app_internal.h"
#include "log_manager.h"

#include <RmlUi/Core/Element.h>
#include <RmlUi/Core/Elements/ElementFormControlSelect.h>

#include <algorithm>
#include <cstdlib>
#include <ctime>
#include <memory>
#include <sstream>

using namespace app_internal;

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

void AppController::StartCountryAndOpenSetup(const std::string& country_id) {
    if (!m_engine) return;
    if (!m_playable_jsons.contains(country_id)) {
        SetText("ng-status", "Falta JSON de " + country_id + " en assets/data/map/playable/.");
        return;
    }
    std::string country_json = m_playable_jsons[country_id].get<std::string>();
    std::string cname = CountryDisplayName(country_id);
    auto start_ok = std::make_shared<bool>(false);
    std::vector<LoadingStep> steps = {
        {
            "Creando país y sistema electoral de " + cname,
            "Configurando distritos, indicadores y partidos...",
            20,
            [this, country_id, country_json, start_ok]() {
                int64_t seed = static_cast<int64_t>(std::time(nullptr));
                if (!pulso_start_country(m_engine, country_id.c_str(), country_json.c_str(), seed)) {
                    LogManager::Instance().Log(LogLevel::Error, "Controller", "pulso_start_country falló para " + country_id);
                    *start_ok = false;
                    return;
                }
                *start_ok = true;
                m_active_country_id = country_id;
                m_setup_selected_party_id.clear();
                m_selected_state_id.clear();
                m_in_game = false;
                m_paused = true;
            }
        },
        {
            "Generando personas y bancadas iniciales",
            "Creando dirigentes, legisladores y candidatos de " + cname + "...",
            46,
            [this, start_ok]() {
                if (!*start_ok) return;
                RefreshSummaryCache();
                (void)TakeRustString(pulso_get_deputy_slate_json(m_engine));
            }
        },
        {
            "Preparando diputados 3D low-poly",
            "Cargando piezas modulares del Parlamento 3D...",
            70,
            [this, start_ok]() {
                if (!*start_ok) return;
                EnsureDeputyGlbLoaded(m_using_vulkan);
            }
        },
        {
            "Cargando partidos y retratos SVG",
            "Montando pantalla de selección de partido...",
            90,
            [this, start_ok, cname]() {
                if (*start_ok) {
                    MountScreenTemplate("party_setup", true);
                    RefreshActiveScreen();
                } else {
                    SetText("ng-status", "No se pudo iniciar la simulación de " + cname + ". Revisa la Consola de Logs.");
                }
            }
        },
        {
            "Nueva partida lista",
            "Elige un partido existente o funda el tuyo...",
            100,
            nullptr
        }
    };
    BeginLoading(
        "NUEVA PARTIDA · " + cname,
        "Generando personas, partidos y parlamento 3D",
        "Consejo: podrás elegir un partido existente o fundar uno nuevo con 1 o 2 ideologías.",
        std::move(steps)
    );
}

void AppController::EnterNewGameWorld(const std::string& tip) {
    m_in_game = true;
    std::vector<LoadingStep> steps = {
        {
            "Generando candidatos de tu partido",
            "Sincronizando bancada, dirigentes y lista electoral...",
            35,
            [this]() {
                RefreshSummaryCache();
                if (m_engine) {
                    (void)TakeRustString(pulso_get_deputy_slate_json(m_engine));
                }
            }
        },
        {
            "Preparando mapa político 3D",
            "Sincronizando estados, apoyo y fronteras...",
            72,
            [this]() {
                MountScreenTemplate("world_map", true);
            }
        },
        {
            "Entrando a la partida",
            "Actualizando barras, noticias y calendario...",
            100,
            [this]() {
                RefreshActiveScreen();
            }
        }
    };
    BeginLoading(
        "ENTRANDO A LA PARTIDA",
        "Terminando generación de personas y mundo",
        tip,
        std::move(steps)
    );
}

void AppController::PopulateIdeologySelects() {
    const char* req_ids[3] = { "ps-cs-ideo1", "ps-np-ideo1", "ps-np-sec-ideo1" };
    const char* opt_ids[3] = { "ps-cs-ideo2", "ps-np-ideo2", "ps-np-sec-ideo2" };

    for (const char* id : req_ids) {
        if (auto* sel = dynamic_cast<Rml::ElementFormControlSelect*>(El(id))) {
            sel->RemoveAll();
            for (const auto& item : m_ideologies) {
                std::string ideo_id = JsonString(item, "id");
                std::string label = JsonString(item, "label", ideo_id);
                if (!ideo_id.empty()) sel->Add(EscapeXml(label), ideo_id);
            }
            if (sel->GetNumOptions() > 0) sel->SetSelection(0);
        }
    }
    for (const char* id : opt_ids) {
        if (auto* sel = dynamic_cast<Rml::ElementFormControlSelect*>(El(id))) {
            sel->RemoveAll();
            sel->Add("(Ninguna — 1 ideología)", "");
            for (const auto& item : m_ideologies) {
                std::string ideo_id = JsonString(item, "id");
                std::string label = JsonString(item, "label", ideo_id);
                if (!ideo_id.empty()) sel->Add(EscapeXml(label), ideo_id);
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
            std::string pid = JsonString(p, "id");
            std::string name = JsonString(p, "name", pid);
            std::string acronym = JsonString(p, "acronym", pid);
            std::string hex = JsonString(p, "color_hex", "#235382");
            double support = JsonDouble(p, "national_support", 0.0);
            int64_t seats = JsonInt(p, "lower_seats", 0);
            if (m_setup_selected_party_id.empty()) m_setup_selected_party_id = pid;
            bool selected = (pid == m_setup_selected_party_id);

            rml << "<div id=\"ps-party-card-" << EscapeXml(pid) << "\" class=\""
                << (selected ? "list-item-card-selected" : "list-item-card") << "\">"
                << "<div class=\"row\" style=\"gap: 8dp;\">"
                << "<img class=\"avatar-xs\" src=\"svg://logo/" << UrlEncodeHash(hex) << "/64\"/>"
                << "<div class=\"col fill\" style=\"gap: 2dp;\">"
                << "<div class=\"text-card-title\" style=\"color: " << EscapeXml(hex) << ";\">"
                << EscapeXml(name) << " (" << EscapeXml(acronym) << ")</div>"
                << "<div class=\"text-sm\">Apoyo " << FormatDouble(support, 1) << "% · " << seats << " dip.</div>"
                << "</div>"
                << "<button id=\"ps-pick-party-" << EscapeXml(pid) << "\" class=\""
                << (selected ? "btn-blue btn-sm btn-nowrap" : "btn-navy-alt btn-sm btn-nowrap") << "\" style=\"min-width: 64dp;\">"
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
    std::string party_ideo = "Moderado";
    if (const auto* p = FindPartyById(m_summary, m_setup_selected_party_id)) {
        party_name = JsonString(*p, "name", party_name);
        party_hex = JsonString(*p, "color_hex", party_hex);
        party_ideo = FormatPartyIdeologies(
            m_ideologies,
            JsonString(*p, "primary_ideology"),
            JsonString(*p, "secondary_ideology")
        );
    }
    SetText("ps-sel-title", party_name);
    SetText("ps-sel-ideo", party_ideo);
    SetImageSrc("ps-sel-logo", "svg://logo/" + UrlEncodeHash(party_hex) + "/80");

    std::string raw = TakeRustString(pulso_get_party_members_json(m_engine, m_setup_selected_party_id.c_str()));
    auto members = ParseJsonSafe(raw, nlohmann::json::array());
    std::ostringstream rml;
    std::vector<uint64_t> member_ids;
    int idx = 0;
    for (const auto& m : members) {
        uint64_t mid = JsonU64(m, "id", 0);
        std::string mname = JsonString(m, "full_name", "Integrante");
        std::string role = JsonString(m, "role", "Militante");
        std::string occ = JsonString(m, "occupation", "Político");
        std::string gender = JsonString(m, "gender", "Masculine");
        int64_t age = JsonInt(m, "age", 40);
        uint64_t seed = JsonU64(m, "seed", static_cast<uint64_t>(idx + 1));
        double sal = JsonDouble(m, "monthly_salary", 55000.0);

        rml << "<div class=\"list-item-card\">"
            << "<div class=\"row\" style=\"gap: 10dp;\">"
            << "<img class=\"avatar-sm\" src=\"svg://portrait/" << seed << "/" << EscapeXml(gender) << "/" << age << "/" << UrlEncodeHash(party_hex) << "/80\"/>"
            << "<div class=\"col fill\" style=\"gap: 2dp;\">"
            << "<div class=\"text-card-title\">" << EscapeXml(mname) << "</div>"
            << "<div class=\"text-sm\">" << EscapeXml(role) << " · " << age << " años · " << EscapeXml(occ) << "</div>"
            << "<div class=\"text-sm\" style=\"color: #235382; font-weight: bold;\">Sueldo: " << FormatMoney(sal) << "/mes</div>"
            << "</div>"
            << "<button id=\"ps-pick-mem-" << idx << "\" class=\"btn-green btn-sm btn-nowrap\" style=\"min-width: 64dp;\">Elegir</button>"
            << "</div></div>";
        member_ids.push_back(mid);
        ++idx;
    }

    list->SetInnerRML(rml.str());
    for (int i = 0; i < static_cast<int>(member_ids.size()); ++i) {
        const uint64_t mid = member_ids[i];
        OnClick("ps-pick-mem-" + std::to_string(i), [this, mid](Rml::Event&) {
            if (!m_engine) return;
            nlohmann::json payload = {
                { "party_id", m_setup_selected_party_id },
                { "member_id", mid }
            };
            std::string res = TakeRustString(pulso_select_party_with_member_json(m_engine, payload.dump().c_str()));
            if (res.rfind("ERR:", 0) == 0) {
                SetText("ps-feedback", res.substr(4));
                return;
            }
            EnterNewGameWorld("Consejo: pulsa cualquier estado o provincia para revisar encuestas y hacer campaña.");
        });
    }
}

void AppController::UpdatePartySetupPreviews() {
    std::string cs_gender = GetSelectValue("ps-cs-gender");
    if (cs_gender.empty()) cs_gender = "Masculine";
    int cs_age = std::clamp(std::atoi(GetInputValue("ps-cs-age").c_str()), 22, 85);
    std::string party_hex = "#235382";
    if (const auto* p = FindPartyById(m_summary, m_setup_selected_party_id)) {
        party_hex = JsonString(*p, "color_hex", party_hex);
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
    if (ideo1.empty()) ideo1 = "centrismo";
    std::string ideo2 = GetSelectValue("ps-cs-ideo2");
    nlohmann::json ideo2_json = (ideo2.empty() || ideo2 == ideo1) ? nlohmann::json(nullptr) : nlohmann::json(ideo2);

    // Payload exacto esperado por `pulso_select_party_with_member_json` (`CustomPersonSpec`).
    nlohmann::json payload = {
        { "party_id", m_setup_selected_party_id },
        { "custom_person", {
            { "full_name", GetInputValue("ps-cs-name") },
            { "age", std::clamp(std::atoi(GetInputValue("ps-cs-age").c_str()), 22, 85) },
            { "gender", GetSelectValue("ps-cs-gender").empty() ? "Masculine" : GetSelectValue("ps-cs-gender") },
            { "occupation", GetInputValue("ps-cs-occ") },
            { "monthly_salary", std::max(0.0, std::atof(GetInputValue("ps-cs-salary").c_str())) },
            { "ideology_primary", ideo1 },
            { "ideology_secondary", ideo2_json },
            { "seed", static_cast<uint64_t>(std::max(1, m_setup_custom_seed)) }
        }}
    };

    std::string res = TakeRustString(pulso_select_party_with_member_json(m_engine, payload.dump().c_str()));
    if (res.rfind("ERR:", 0) == 0) {
        SetText("ps-feedback", res.substr(4));
        return;
    }
    EnterNewGameWorld("Consejo: pulsa cualquier estado o provincia para revisar encuestas y hacer campaña.");
}

void AppController::FoundCustomParty() {
    if (!m_engine) return;
    std::string p1 = GetSelectValue("ps-np-ideo1");
    if (p1.empty()) p1 = "centrismo";
    std::string p2 = GetSelectValue("ps-np-ideo2");
    nlohmann::json p2_json = (p2.empty() || p2 == p1) ? nlohmann::json(nullptr) : nlohmann::json(p2);

    std::string s1 = GetSelectValue("ps-np-sec-ideo1");
    if (s1.empty()) s1 = p1;
    std::string s2 = GetSelectValue("ps-np-sec-ideo2");
    nlohmann::json s2_json = (s2.empty() || s2 == s1) ? nlohmann::json(nullptr) : nlohmann::json(s2);

    // Payload exacto esperado por `pulso_found_custom_party_json` (`CustomPartySpec`).
    nlohmann::json payload = {
        { "name", GetInputValue("ps-np-name") },
        { "acronym", GetInputValue("ps-np-acronym") },
        { "color_hex", m_setup_new_color_hex },
        { "primary_ideology", p1 },
        { "secondary_ideology", p2_json },
        { "ideology_override", nullptr },
        { "leader", {
            { "full_name", GetInputValue("ps-np-sec-name") },
            { "age", std::clamp(std::atoi(GetInputValue("ps-np-sec-age").c_str()), 22, 85) },
            { "gender", GetSelectValue("ps-np-sec-gender").empty() ? "Masculine" : GetSelectValue("ps-np-sec-gender") },
            { "occupation", GetInputValue("ps-np-sec-occ") },
            { "monthly_salary", std::max(0.0, std::atof(GetInputValue("ps-np-sec-salary").c_str())) },
            { "ideology_primary", s1 },
            { "ideology_secondary", s2_json },
            { "seed", static_cast<uint64_t>(std::max(1, m_setup_founder_seed)) }
        }}
    };

    std::string res = TakeRustString(pulso_found_custom_party_json(m_engine, payload.dump().c_str()));
    if (res.rfind("ERR:", 0) == 0) {
        SetText("ps-feedback", res.substr(4));
        return;
    }
    EnterNewGameWorld("Consejo: puedes usar la barra inferior para cambiar entre Mapa, Partido, Congreso y Leyes.");
}

void AppController::RefreshSettingsScreen() {
    m_selected_fps = m_fps_limit;
    m_selected_renderer = m_preferred_renderer;
    m_selected_vk_validation = m_vulkan_validation;
    m_selected_font_size = m_font_size;

    if (auto* sel = dynamic_cast<Rml::ElementFormControlSelect*>(El("st-fps-opt"))) {
        if (sel->GetValue() != std::to_string(m_fps_limit)) {
            sel->SetValue(std::to_string(m_fps_limit));
        }
    }
    if (auto* fsel = dynamic_cast<Rml::ElementFormControlSelect*>(El("st-font-opt"))) {
        if (fsel->GetValue() != m_font_size) {
            fsel->SetValue(m_font_size);
        }
    }
    SetCheckboxChecked("st-vk-val-chk", m_vulkan_validation);
    SetButtonClass("st-btn-vulkan", "btn-blue btn-block mb-6", "btn-alt btn-block mb-6", m_selected_renderer == "vulkan");
    SetButtonClass("st-btn-gles3", "btn-blue btn-block mb-8", "btn-alt btn-block mb-8", m_selected_renderer != "vulkan");

    std::string active_desc = m_using_vulkan
        ? ("Vulkan 1.1 (" + (m_vk_ctx ? m_vk_ctx->GetGpuName() : std::string("GPU")) +
           ((m_vk_ctx && m_vk_ctx->IsValidationActive()) ? ", Khronos ON)" : ", Khronos OFF)"))
        : "OpenGL ES 3.0 (Rust glow + RmlUi 6.2)";
    SetText(
        "st-active-lbl",
        "Activo ahora: " + active_desc + " · " + std::to_string(m_fps_limit) + " FPS · Letra: " + FontSizeDisplayName(m_font_size)
    );
}

void AppController::RefreshConsoleScreen() {
    auto entries = LogManager::Instance().Snapshot(m_console_filter);
    m_last_log_version = LogManager::Instance().GetVersion();

    std::string backend_lbl = m_using_vulkan
        ? ("Backend: Vulkan 1.1" + std::string((m_vk_ctx && m_vk_ctx->IsValidationActive()) ? " + Khronos ON" : " (Khronos OFF)"))
        : "Backend: OpenGL ES 3.0";
    SetText("cn-backend-lbl", backend_lbl);

    SetButtonClass("cn-flt-all", "btn-blue btn-sm btn-nowrap", "btn-navy-alt btn-sm btn-nowrap", m_console_filter == -1);
    SetButtonClass("cn-flt-err", "btn-red btn-sm btn-nowrap", "btn-navy-alt btn-sm btn-nowrap", m_console_filter == static_cast<int>(LogLevel::Error));
    SetButtonClass("cn-flt-warn", "btn-ochre btn-sm btn-nowrap", "btn-navy-alt btn-sm btn-nowrap", m_console_filter == static_cast<int>(LogLevel::Warn));
    SetButtonClass("cn-flt-info", "btn-blue btn-sm btn-nowrap", "btn-navy-alt btn-sm btn-nowrap", m_console_filter == static_cast<int>(LogLevel::Info));
    SetButtonClass("cn-flt-vk", "btn-plum btn-sm btn-nowrap", "btn-navy-alt btn-sm btn-nowrap", m_console_filter == static_cast<int>(LogLevel::Vulkan));

    if (entries.empty()) {
        SetInnerRml("cn-log-list", "<div class=\"text-muted\">Sin entradas para este filtro.</div>");
        return;
    }

    std::ostringstream rml;
    int shown = 0;
    for (auto it = entries.rbegin(); it != entries.rend() && shown < 220; ++it, ++shown) {
        const char* color = LogManager::LevelColorHex(it->level);
        rml << "<div class=\"text-log-entry\" style=\"border-bottom: 1dp #EBE7DE; padding: 4dp 2dp;\">"
            << "<span style=\"color: #596673;\">[" << EscapeXml(it->timestamp) << "] </span>"
            << "<span style=\"font-weight: bold; color: " << color << ";\">[" << LogManager::LevelName(it->level) << "] </span>"
            << "<span style=\"font-weight: bold; color: #1F3448;\">[" << EscapeXml(it->tag) << "] </span>"
            << EscapeXml(it->message)
            << "</div>";
    }
    SetInnerRml("cn-log-list", rml.str());
}
