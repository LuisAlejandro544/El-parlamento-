/*
 * Pantallas activas de simulación y gobierno de `AppController`.
 *
 * Propósito y lógica:
 * - Implementa el refresco y la lógica de dominio para:
 *     - `world_map_screen.rml` (inspector territorial)
 *     - `party_screen.rml` (relaciones, campañas y discursos)
 *     - `parliament_screen.rml` (hemiciclo SVG, votaciones y coaliciones)
 *     - `laws_screen.rml` (editor de proyectos y vista previa Lua 5.5.1)
 *     - `presidency_screen.rml` (despacho presidencial, macroeconomía y boletines)
 */

#include "app_controller.h"
#include "app_internal.h"

#include <RmlUi/Core/Elements/ElementFormControlSelect.h>

#include <algorithm>
#include <cmath>
#include <cstdlib>
#include <sstream>

using namespace app_internal;

void AppController::RefreshWorldMapScreen() {
    SetText("wm-btn-mode", m_overlay_mode == "player_heatmap" ? "Capa: Tu Partido" : "Capa: Líder");
    SetVisible("wm-info-panel", !m_selected_state_id.empty());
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
                if (JsonString(st, "id") == id) {
                    title = JsonString(st, "name", id);
                    int64_t pop_k = JsonInt(st, "pop_k", 0);
                    std::string leader_pid = JsonString(st, "leading_party_id", "-");
                    std::string leader_label = leader_pid;
                    if (const auto* lp = FindPartyById(m_summary, leader_pid)) {
                        leader_label = JsonString(*lp, "acronym", JsonString(*lp, "name", leader_pid));
                    }
                    body << "Población: " << (pop_k >= 1000 ? (FormatDouble(pop_k / 1000.0, 2) + "M") : (std::to_string(pop_k) + "k")) << "\n";
                    body << "Escaños: " << JsonInt(st, "lower_seats", 0) << " Dip. / " << JsonInt(st, "upper_seats", 0) << " Sen.\n";
                    body << "Voto líder: " << leader_label << "\n";
                    if (m_summary.contains("parties") && m_summary["parties"].is_array()) {
                        body << "\nEncuestas:\n";
                        for (const auto& p : m_summary["parties"]) {
                            if (p.contains("state_support") && p["state_support"].is_object() && p["state_support"].contains(id)) {
                                double pct = JsonDouble(p["state_support"], id.c_str(), 0.0);
                                std::string ac = JsonString(p, "acronym", JsonString(p, "id"));
                                body << "• " << ac << ": " << FormatDouble(pct, 1) << "%\n";
                            }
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

void AppController::RefreshPartyScreen() {
    RefreshSummaryCache();
    const auto* pp_ptr = FindPlayerParty(m_summary);
    if (!pp_ptr) return;
    const auto& pp = *pp_ptr;
    std::string pid = JsonString(pp, "id");
    std::string hex = JsonString(pp, "color_hex", "#235382");

    SetImageSrc("py-logo", "svg://logo/" + UrlEncodeHash(hex) + "/96");
    SetText(
        "py-header-info",
        JsonString(pp, "name", "Partido") + " (" + JsonString(pp, "acronym") + ")\n" +
        "Apoyo nacional: " + FormatDouble(JsonDouble(pp, "national_support", 0.0), 1) + "% · " +
        "Escaños: " + std::to_string(JsonInt(pp, "lower_seats", 0)) + " Dip. / " + std::to_string(JsonInt(pp, "upper_seats", 0)) + " Sen.\n" +
        "Tesorería: " + FormatMoney(JsonDouble(pp, "funds", 0.0))
    );

    const nlohmann::json* sec = nullptr;
    if (pp.contains("secretary") && pp["secretary"].is_object()) {
        sec = &pp["secretary"];
    } else if (pp.contains("leader") && pp["leader"].is_object()) {
        sec = &pp["leader"];
    }
    if (sec) {
        uint64_t seed = JsonU64(*sec, "seed", 1);
        int64_t age = JsonInt(*sec, "age", 40);
        std::string gender = JsonString(*sec, "gender", "Masculine");
        SetImageSrc("py-leader-mini", "svg://mini/" + std::to_string(seed) + "/" + gender + "/" + std::to_string(age) + "/" + UrlEncodeHash(hex) + "/80");
        SetImageSrc("py-sec-portrait", "svg://portrait/" + std::to_string(seed) + "/" + gender + "/" + std::to_string(age) + "/" + UrlEncodeHash(hex) + "/96");
        SetText(
            "py-sec-info",
            "Secretario General: " + JsonString(*sec, "full_name", "Dirigente") + "\n" +
            std::to_string(age) + " años · " + JsonString(*sec, "occupation", "Político") + "\n" +
            "Sueldo: " + FormatMoney(JsonDouble(*sec, "monthly_salary", 55000.0)) + "/mes"
        );
    }

    if (auto* sel = dynamic_cast<Rml::ElementFormControlSelect*>(El("py-state-opt"))) {
        std::string prev = sel->GetValue();
        sel->RemoveAll();
        if (m_summary.contains("states") && m_summary["states"].is_array()) {
            for (const auto& st : m_summary["states"]) {
                std::string sid = JsonString(st, "id");
                std::string sname = JsonString(st, "name", sid);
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
            std::string pname = JsonString(r, "name", JsonString(r, "party_id"));
            double rel_norm = JsonDouble(r, "relation", 0.0); // [-1.0..1.0]
            std::string tier = JsonString(r, "tier", "Neutral");
            double score_pct = std::clamp((rel_norm + 1.0) * 50.0, 0.0, 100.0);
            std::string tone = rel_norm >= 0.20 ? "#2E6F4E" : (rel_norm <= -0.20 ? "#9B2C2C" : "#596673");
            rml << "<div class=\"row\" style=\"border-bottom: 1dp #EBE7DE; padding-bottom: 4dp;\">"
                << "<div class=\"text-body fill\" style=\"font-size: 14dp;\">" << EscapeXml(pname) << "</div>"
                << "<div style=\"font-size: 14dp; font-weight: bold; color: " << tone << ";\">"
                << EscapeXml(tier) << " (" << FormatDouble(score_pct, 0) << "/100)</div></div>";
        }
        SetInnerRml("py-relations-list", rml.str().empty() ? "<div class=\"text-sm\">Sin relaciones registradas.</div>" : rml.str());
    }

    std::ostringstream camp_rml;
    if (m_summary.contains("campaigns") && m_summary["campaigns"].is_array()) {
        int shown = 0;
        for (const auto& c : m_summary["campaigns"]) {
            if (JsonString(c, "party_id") != pid) continue;
            bool done = c.contains("completed") && c["completed"].is_boolean() && c["completed"].get<bool>();
            camp_rml << "<div class=\"text-sm\">• " << EscapeXml(JsonString(c, "title", "Campaña"))
                     << (done ? " [Realizada]" : " [Programada]") << "</div>";
            if (++shown >= 8) break;
        }
    }
    SetInnerRml("py-campaigns-list", camp_rml.str().empty() ? "<div class=\"text-sm\">Sin campañas agendadas aún.</div>" : camp_rml.str());
}

void AppController::UpdateHemicycleSvg() {
    if (m_using_vulkan && !m_render_vk) return;
    if (!m_using_vulkan && !m_render_gl) return;

    struct PartyBand {
        std::string acronym;
        std::string color;
        int seats = 0;
    };

    int total_seats = 0;
    std::vector<PartyBand> bands;
    std::vector<std::string> seat_colors;
    if (m_summary.contains("parties") && m_summary["parties"].is_array()) {
        for (const auto& p : m_summary["parties"]) {
            int n = std::max(0, static_cast<int>(JsonInt(p, "lower_seats", 0)));
            if (n <= 0) continue;
            std::string hex = JsonString(p, "color_hex", "#596673");
            std::string ac = JsonString(p, "acronym", JsonString(p, "id", "?"));
            bands.push_back({ ac, hex, n });
            total_seats += n;
            for (int i = 0; i < n; ++i) seat_colors.push_back(hex);
        }
    }
    if (total_seats <= 0) return;

    const int maj = (total_seats / 2) + 1;
    const int width = 560;
    const int height = 290;
    const double cx = width * 0.5;
    const double cy = height - 24.0;
    const int rows = 6;
    const double inner_r = 92.0;
    const double outer_r = 236.0;
    const double row_step = (outer_r - inner_r) / (rows - 1);

    // Distribuye curules por anillo proporcionalmente al perímetro de cada arco.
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

    // Orden angular izquierda→derecha para agrupar bancadas en cuñas limpias.
    struct SeatPos {
        double angle;
        double x;
        double y;
        double r;
    };
    std::vector<SeatPos> seats;
    seats.reserve(static_cast<size_t>(total_seats));
    int created = 0;
    for (int r = 0; r < rows; ++r) {
        double rad = inner_r + r * row_step;
        int count = row_caps[r];
        double dot_r = std::max(3.6, std::min(7.2, (kPi * rad / std::max(1, count)) * 0.36));
        for (int i = 0; i < count && created < total_seats; ++i, ++created) {
            double t = (count == 1) ? 0.5 : static_cast<double>(i) / static_cast<double>(count - 1);
            double angle = kPi * (0.985 - 0.97 * t);
            double x = cx + std::cos(angle) * rad;
            double y = cy - std::sin(angle) * rad;
            seats.push_back({ angle, x, y, dot_r });
        }
    }
    std::sort(seats.begin(), seats.end(), [](const SeatPos& a, const SeatPos& b) {
        return a.angle > b.angle;
    });

    auto arc_path = [cx, cy](double rad) {
        std::ostringstream d;
        d << "M " << FormatDouble(cx - rad, 1) << " " << FormatDouble(cy, 1)
          << " A " << FormatDouble(rad, 1) << " " << FormatDouble(rad, 1) << " 0 0 1 "
          << FormatDouble(cx + rad, 1) << " " << FormatDouble(cy, 1);
        return d.str();
    };

    std::ostringstream svg;
    svg << "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"" << width << "\" height=\"" << height
        << "\" viewBox=\"0 0 " << width << " " << height << "\">";

    // Gradas arquitectónicas del salón legislativo (paleta institucional cálida).
    svg << "<path d=\"" << arc_path(outer_r + 18.0) << " Z\" fill=\"#EFECE4\" stroke=\"#CFC9BC\" stroke-width=\"2\"/>";
    svg << "<path d=\"" << arc_path((outer_r + inner_r) * 0.56) << " Z\" fill=\"#F5F2EB\" stroke=\"#DFD8C9\" stroke-width=\"1.2\"/>";
    svg << "<path d=\"" << arc_path(inner_r - 14.0) << " Z\" fill=\"#FAF8F3\" stroke=\"#B76E22\" stroke-width=\"1.6\"/>";

    // Líneas sutiles de escalonamiento por fila.
    for (int r = 0; r < rows; ++r) {
        double rad = inner_r + r * row_step;
        svg << "<path d=\"" << arc_path(rad) << "\" fill=\"none\" stroke=\"#DDD6C7\" stroke-width=\"1\"/>";
    }

    // Marca vertical discontinua de mayoría absoluta (50% + 1).
    svg << "<line x1=\"" << cx << "\" y1=\"" << (cy - outer_r - 16.0) << "\" x2=\"" << cx << "\" y2=\"" << (cy - inner_r + 10.0)
        << "\" stroke=\"#B76E22\" stroke-width=\"1.6\" stroke-dasharray=\"5,4\"/>";
    svg << "<circle cx=\"" << cx << "\" cy=\"" << (cy - outer_r - 18.0) << "\" r=\"4\" fill=\"#B76E22\"/>";

    // Mesa directiva y estrado central de madera y latón.
    svg << "<rect x=\"" << (cx - 48.0) << "\" y=\"" << (cy - 4.0) << "\" width=\"96\" height=\"16\" rx=\"4\" fill=\"#1F3448\"/>";
    svg << "<rect x=\"" << (cx - 42.0) << "\" y=\"" << (cy - 8.0) << "\" width=\"84\" height=\"6\" rx=\"2\" fill=\"#B76E22\"/>";

    // Escaños coloreados por bancada con borde nítido.
    for (size_t i = 0; i < seats.size() && i < seat_colors.size(); ++i) {
        svg << "<circle cx=\"" << FormatDouble(seats[i].x, 1) << "\" cy=\"" << FormatDouble(seats[i].y, 1)
            << "\" r=\"" << FormatDouble(seats[i].r, 1) << "\" fill=\"" << EscapeXml(seat_colors[i])
            << "\" stroke=\"#FFFFFF\" stroke-width=\"1.0\"/>";
    }

    // Conteo central legible dentro del pozo parlamentario.
    svg << "<text x=\"" << cx << "\" y=\"" << (cy - 44.0) << "\" text-anchor=\"middle\" "
        << "font-family=\"sans-serif\" font-size=\"30\" font-weight=\"bold\" fill=\"#1F3448\">"
        << total_seats << "</text>";
    svg << "<text x=\"" << cx << "\" y=\"" << (cy - 26.0) << "\" text-anchor=\"middle\" "
        << "font-family=\"sans-serif\" font-size=\"11\" font-weight=\"bold\" fill=\"#596673\">ESCAÑOS · MAYORÍA "
        << maj << "</text>";
    svg << "</svg>";

    static uint32_t s_hemi_ver = 1;
    ++s_hemi_ver;
    if (m_using_vulkan) {
        m_render_vk->RegisterCustomSvg("hemicycle", svg.str());
    } else {
        m_render_gl->RegisterCustomSvg("hemicycle", svg.str());
    }
    SetImageSrc("pa-hemicycle", "svg://custom/hemicycle?v=" + std::to_string(s_hemi_ver));

    // Leyenda compacta por partido debajo del hemiciclo.
    std::ostringstream legend;
    for (const auto& b : bands) {
        legend << "<div class=\"hemi-chip\">"
               << "<span class=\"hemi-dot\" style=\"background-color: " << EscapeXml(b.color) << ";\">&#160;</span>"
               << "<strong>" << EscapeXml(b.acronym) << "</strong> " << b.seats
               << "</div>";
    }
    SetInnerRml("pa-legend-row", legend.str());
    SetText("pa-seat-summary", "Total Cámara Baja: " + std::to_string(total_seats) + " · Mayoría simple: " + std::to_string(maj));
}

void AppController::RefreshParliamentScreen() {
    RefreshSummaryCache();
    UpdateHemicycleSvg();

    std::ostringstream bills_rml;
    std::vector<std::string> bill_ids;
    if (m_summary.contains("active_bills") && m_summary["active_bills"].is_array()) {
        for (const auto& b : m_summary["active_bills"]) {
            std::string bid = JsonString(b, "id");
            std::string title = JsonString(b, "title", "Proyecto de ley");
            std::string stage = BillStageDisplayName(JsonString(b, "stage", "Committee"));
            double support = JsonDouble(b, "projected_yes_pct", 50.0);
            double clamped = std::clamp(support, 0.0, 100.0);
            const char* bar_color = clamped >= 50.0 ? "#2E6F4E" : (clamped >= 40.0 ? "#B76E22" : "#9B2C2C");
            bills_rml << "<div class=\"card\">"
                      << "<div class=\"h3\" style=\"font-size: 19dp;\">" << EscapeXml(title) << "</div>"
                      << "<div class=\"text-sm\">Etapa: " << EscapeXml(stage) << " · Apoyo estimado: " << FormatDouble(support, 1) << "%</div>"
                      << "<div class=\"vote-bar\"><div class=\"vote-bar-fill\" style=\"width: "
                      << FormatDouble(clamped, 1) << "%; background-color: " << bar_color << ";\">&#160;</div></div>"
                      << "<button id=\"pa-adv-" << EscapeXml(bid) << "\" class=\"btn-blue\" style=\"font-size: 15dp;\">Forzar avance de votación</button>"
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
            if (res.rfind("ERR:", 0) == 0) {
                SetText("pa-status", res.substr(4));
                return;
            }
            auto j = ParseJsonSafe(res, nlohmann::json::object());
            std::string note = j.is_object()
                ? JsonString(j, "last_resolution_note", "Votación avanzada.")
                : (res.empty() ? std::string("Votación avanzada.") : res);
            SetText("pa-status", note);
            RefreshParliamentScreen();
            UpdateTopBarStats();
        });
    }

    std::string player_pid = JsonString(m_summary, "player_party_id");
    std::ostringstream coal_rml;
    std::vector<std::string> coal_ids;
    if (m_summary.contains("parties") && m_summary["parties"].is_array()) {
        for (const auto& p : m_summary["parties"]) {
            std::string pid = JsonString(p, "id");
            if (pid == player_pid) continue;
            std::string pname = JsonString(p, "acronym", JsonString(p, "name", pid));
            int64_t seats = JsonInt(p, "lower_seats", 0);
            std::string hex = JsonString(p, "color_hex", "#596673");
            bool in_coal = p.contains("in_coalition") && p["in_coalition"].is_boolean() && p["in_coalition"].get<bool>();
            coal_rml << "<div class=\"row\" style=\"border-bottom: 1dp #EBE7DE; padding-bottom: 6dp;\">"
                     << "<div class=\"fill\" style=\"font-size: 16dp; font-weight: bold; color: " << EscapeXml(hex) << ";\">"
                     << EscapeXml(pname) << " (" << seats << " dip.)" << (in_coal ? " · Aliado" : "") << "</div>"
                     << "<button id=\"pa-coal-" << EscapeXml(pid) << "\" class=\"btn-navy-alt btn-nowrap\" style=\"font-size: 14dp; padding: 5dp 10dp;\">Negociar</button>"
                     << "</div>";
            coal_ids.push_back(pid);
        }
    }
    SetInnerRml("pa-coalitions-list", coal_rml.str());
    for (const auto& pid : coal_ids) {
        OnClick("pa-coal-" + pid, [this, pid](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_negotiate_coalition(m_engine, pid.c_str()));
            if (res.rfind("ERR:", 0) == 0) {
                SetText("pa-status", res.substr(4));
                return;
            }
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
    if (m_updating_law_form) return;
    struct FormGuard {
        bool& flag;
        explicit FormGuard(bool& f) : flag(f) { flag = true; }
        ~FormGuard() { flag = false; }
    } guard(m_updating_law_form);

    m_editing_category = category.empty() ? "economia" : category;
    m_editing_clauses.clear();
    for (const auto& t : GetBillTemplates(m_editing_category)) {
        m_editing_clauses.push_back({ t.key, t.label, t.value, t.min_value, t.max_value, t.step, t.unit });
    }
    SetText("lw-cat-lbl", "Nuevo proyecto de ley · Categoría: " + CategoryDisplayName(m_editing_category));
    if (auto* sel = dynamic_cast<Rml::ElementFormControlSelect*>(El("lw-cat-opt"))) {
        // Evita disparar recursión infinita: en RmlUi 6.2 `SetValue` emite `Change` síncronamente.
        if (sel->GetValue() != m_editing_category) {
            sel->SetValue(m_editing_category);
        }
    }
    RebuildLawClausesUI();
    UpdateLawPreview();
}

void AppController::OpenReformLaw(const nlohmann::json& law_obj) {
    m_editing_base_law_id = JsonString(law_obj, "id");
    std::string cat = JsonString(law_obj, "category", "economia");
    SetInputValue("lw-title", "Reforma: " + JsonString(law_obj, "title", "Ley"));
    SetInputValue("lw-summary", JsonString(law_obj, "summary"));

    if (!law_obj.contains("clauses") || !law_obj["clauses"].is_array() || law_obj["clauses"].empty()) {
        LoadNewBillCategory(cat);
        return;
    }

    struct FormGuard {
        bool& flag;
        explicit FormGuard(bool& f) : flag(f) { flag = true; }
        ~FormGuard() { flag = false; }
    } guard(m_updating_law_form);

    m_editing_category = cat;
    SetText("lw-cat-lbl", "Reforma legislativa · Categoría: " + CategoryDisplayName(m_editing_category));
    if (auto* sel = dynamic_cast<Rml::ElementFormControlSelect*>(El("lw-cat-opt"))) {
        if (sel->GetValue() != m_editing_category) {
            sel->SetValue(m_editing_category);
        }
    }

    m_editing_clauses.clear();
    for (const auto& c : law_obj["clauses"]) {
        m_editing_clauses.push_back({
            JsonString(c, "key", "clause"),
            JsonString(c, "label", "Parámetro"),
            JsonDouble(c, "value", 0.0),
            JsonDouble(c, "min_value", 0.0),
            JsonDouble(c, "max_value", 100.0),
            JsonDouble(c, "step", 1.0),
            JsonString(c, "unit")
        });
    }
    RebuildLawClausesUI();
    UpdateLawPreview();
}

void AppController::RebuildLawClausesUI() {
    std::ostringstream rml;
    for (size_t i = 0; i < m_editing_clauses.size(); ++i) {
        const auto& c = m_editing_clauses[i];
        rml << "<div class=\"list-item-card\" style=\"background-color: #EBE7DE; padding: 8dp 10dp;\">"
            << "<div class=\"row\">"
            << "<div class=\"text-body fill\" style=\"font-size: 16dp; font-weight: bold;\">" << EscapeXml(c.label) << "</div>"
            << "<div id=\"lw-cval-" << i << "\" class=\"text-feedback\" style=\"font-size: 16dp;\">"
            << FormatDouble(c.value, 2) << " " << EscapeXml(c.unit) << "</div>"
            << "</div>"
            << "<input id=\"lw-crange-" << i << "\" class=\"range\" type=\"range\" min=\"" << c.min_value << "\" max=\"" << c.max_value
            << "\" step=\"" << c.step << "\" value=\"" << c.value << "\"/>"
            << "</div>";
    }
    SetInnerRml("lw-clauses-box", rml.str());

    for (size_t i = 0; i < m_editing_clauses.size(); ++i) {
        OnChange("lw-crange-" + std::to_string(i), [this, i](Rml::Event&) {
            if (m_updating_law_form || i >= m_editing_clauses.size()) return;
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
        arr.push_back({
            { "key", c.key },
            { "label", c.label },
            { "value", c.value },
            { "min_value", c.min_value },
            { "max_value", c.max_value },
            { "step", c.step },
            { "unit", c.unit }
        });
    }
    std::string res = TakeRustString(pulso_preview_law_json(m_engine, m_editing_category.c_str(), arr.dump().c_str()));
    auto j = ParseJsonSafe(res, nlohmann::json::object());
    if (j.is_object() && !j.empty()) {
        std::string txt = "Fiscal: " + FormatDouble(JsonDouble(j, "fiscal_impact_gdp_pct", 0.0), 2) + "% PIB · " +
                          "Crecimiento: " + FormatDouble(JsonDouble(j, "growth_impact", 0.0), 2) + " · " +
                          "Equidad: " + FormatDouble(JsonDouble(j, "equality_impact", 0.0), 2) + " · " +
                          "Aprobación: " + FormatDouble(JsonDouble(j, "approval_impact", 0.0), 2);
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
        uint64_t seed = 1;
        int64_t age = 52;
        std::string gender = "Masculine";
        std::string pname = "Presidente/a";
        std::string party_id;
        if (pr.contains("leader") && pr["leader"].is_object()) {
            const auto& ldr = pr["leader"];
            seed = JsonU64(ldr, "seed", 1);
            age = JsonInt(ldr, "age", 52);
            gender = JsonString(ldr, "gender", "Masculine");
            pname = JsonString(ldr, "full_name", pname);
            party_id = JsonString(ldr, "party_id");
        }
        std::string party_name = party_id.empty() ? "-" : party_id;
        std::string hex = "#235382";
        if (const auto* pp = FindPartyById(m_summary, party_id)) {
            party_name = JsonString(*pp, "name", party_name);
            hex = JsonString(*pp, "color_hex", hex);
        }
        SetImageSrc("pr-portrait", "svg://portrait/" + std::to_string(seed) + "/" + gender + "/" + std::to_string(age) + "/" + UrlEncodeHash(hex) + "/120");
        SetText(
            "pr-info",
            pname + "\n" +
            "Partido: " + party_name + "\n" +
            "Aprobación: " + FormatDouble(JsonDouble(pr, "approval_rating", 50.0), 1) + "%"
        );
    }

    if (m_summary.contains("indicators") && m_summary["indicators"].is_object()) {
        const auto& mc = m_summary["indicators"];
        SetText(
            "pr-macro",
            "Crecimiento PIB: " + FormatDouble(JsonDouble(mc, "gdp_growth", 2.0), 2) + "%\n" +
            "Inflación anual: " + FormatDouble(JsonDouble(mc, "inflation", 4.0), 2) + "%\n" +
            "Desempleo: " + FormatDouble(JsonDouble(mc, "unemployment", 4.5), 2) + "%\n" +
            "Confianza institucional: " + FormatDouble(JsonDouble(mc, "institutional_trust", 50.0), 1) + "/100"
        );
    }

    std::ostringstream desk_rml;
    std::vector<std::string> desk_ids;
    if (m_summary.contains("active_bills") && m_summary["active_bills"].is_array()) {
        for (const auto& b : m_summary["active_bills"]) {
            if (JsonString(b, "stage") != "PresidentialDesk") continue;
            std::string bid = JsonString(b, "id");
            desk_rml << "<div class=\"card-alt\" style=\"padding: 8dp;\">"
                     << "<div class=\"text-body\" style=\"font-weight: bold;\">" << EscapeXml(JsonString(b, "title", "Decreto")) << "</div>"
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
            SetText("pr-status", res.rfind("ERR:", 0) == 0 ? res.substr(4) : (res.empty() ? "Ley promulgada." : res));
            RefreshPresidencyScreen();
        });
        OnClick("pr-veto-" + bid, [this, bid](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_presidential_decision(m_engine, bid.c_str(), false));
            SetText("pr-status", res.rfind("ERR:", 0) == 0 ? res.substr(4) : (res.empty() ? "Ley vetada." : res));
            RefreshPresidencyScreen();
        });
    }

    std::ostringstream news_rml;
    if (m_summary.contains("news") && m_summary["news"].is_array()) {
        for (const auto& n : m_summary["news"]) {
            std::string date_lbl = JsonString(n, "date_label");
            news_rml << "<div class=\"card-alt\" style=\"padding: 8dp;\">"
                     << "<div style=\"font-size: 14dp; font-weight: bold; color: #1F3448;\">"
                     << (date_lbl.empty() ? "" : ("[" + EscapeXml(date_lbl) + "] "))
                     << EscapeXml(JsonString(n, "headline", "Noticia")) << "</div>"
                     << "<div class=\"text-sm\">" << EscapeXml(JsonString(n, "impact_summary")) << "</div>"
                     << "</div>";
        }
    }
    SetInnerRml("pr-news-list", news_rml.str().empty() ? "<div class=\"text-sm\">Sin boletines recientes.</div>" : news_rml.str());
}
