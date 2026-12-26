/*
 * Pantallas activas de simulación y gobierno de `AppController`.
 *
 * Propósito y lógica:
 * - Implementa el refresco y la lógica de dominio para:
 *     - `world_map_screen.rml` (inspector territorial)
 *     - `party_screen.rml` (relaciones, campañas y discursos)
 *     - `parliament_screen.rml` (sala parlamentaria 3D con diputados low-poly, votaciones y coaliciones)
 *     - `candidates_screen.rml` (selección manual o automática de candidatos a diputados)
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
            rml << "<div class=\"list-divider-row\">"
                << "<div class=\"text-body fill\">" << EscapeXml(pname) << "</div>"
                << "<div class=\"text-sm flex-shrink-0\" style=\"font-weight: bold; color: " << tone << ";\">"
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

void AppController::SyncChamberFromEngine() {
    if (!m_engine) return;
    std::string raw = TakeRustString(
        pulso_chamber_sync_state(m_engine, m_chamber_kind.c_str(), m_chamber_selected_bill_id.c_str())
    );
    auto j = ParseJsonSafe(raw, nlohmann::json::object());
    if (!j.is_object() || j.empty()) return;

    std::string layout_key = JsonString(j, "layout", "semicircle");
    std::string layout_label = JsonString(j, "layout_label", "Hemiciclo");
    std::string chamber_kind = JsonString(j, "chamber_kind", m_chamber_kind);
    std::string chamber_name = JsonString(j, "chamber_name", chamber_kind == "upper" ? "Senado" : "Cámara Baja");
    int64_t total_seats = std::max<int64_t>(0, JsonInt(j, "total_seats", 0));
    int64_t present_seats = std::max<int64_t>(0, JsonInt(j, "present_seats", 0));
    int64_t absent_seats = std::max<int64_t>(0, JsonInt(j, "absent_seats", 0));
    int64_t majority_req = std::max<int64_t>(1, JsonInt(j, "majority_required", (total_seats / 2) + 1));
    int64_t votes_yes = std::max<int64_t>(0, JsonInt(j, "votes_yes", 0));
    int64_t votes_no = std::max<int64_t>(0, JsonInt(j, "votes_no", 0));
    int64_t votes_abstain = std::max<int64_t>(0, JsonInt(j, "votes_abstain", 0));
    std::string bill_id = JsonString(j, "active_bill_id");
    std::string bill_title = JsonString(j, "active_bill_title");

    m_chamber_kind = (chamber_kind == "upper") ? "upper" : "lower";
    m_chamber_current_layout = layout_key;
    if (!bill_id.empty()) {
        m_chamber_selected_bill_id = bill_id;
    }

    EnsureChamberGlbLoaded(layout_key, m_using_vulkan);
    EnsureDeputyGlbLoaded(m_using_vulkan);

    SetText("pa-btn-house", m_chamber_kind == "upper" ? "Cámara: Alta" : "Cámara: Baja");
    SetText("pa-btn-layout", "Sala: " + layout_label);
    SetText("pa-chamber-badge", chamber_name);
    SetText(
        "pa-presence-summary",
        std::to_string(present_seats) + "/" + std::to_string(total_seats) +
        (absent_seats > 0 ? (" (" + std::to_string(absent_seats) + " aus.)") : "")
    );
    SetText("pa-majority-summary", std::to_string(majority_req));
    SetText("pa-bill-title-active", bill_title.empty() ? "Sesión ordinaria (sin votación activa)" : bill_title);

    SetText("pa-vote-yes-count", std::to_string(votes_yes));
    SetText("pa-vote-abstain-count", std::to_string(votes_abstain));
    SetText("pa-vote-no-count", std::to_string(votes_no));

    double denom = std::max<double>(1.0, static_cast<double>(votes_yes + votes_abstain + votes_no));
    double yes_pct = (votes_yes + votes_abstain + votes_no) > 0 ? (100.0 * votes_yes / denom) : 0.0;
    double abs_pct = (votes_yes + votes_abstain + votes_no) > 0 ? (100.0 * votes_abstain / denom) : 0.0;
    double no_pct = (votes_yes + votes_abstain + votes_no) > 0 ? (100.0 * votes_no / denom) : 0.0;
    if (auto* el = El("pa-vote-yes-bar")) {
        el->SetAttribute("style", "width: " + FormatDouble(std::clamp(yes_pct, 0.0, 100.0), 1) + "%;");
    }
    if (auto* el = El("pa-vote-abstain-bar")) {
        el->SetAttribute("style", "width: " + FormatDouble(std::clamp(abs_pct, 0.0, 100.0), 1) + "%;");
    }
    if (auto* el = El("pa-vote-no-bar")) {
        el->SetAttribute("style", "width: " + FormatDouble(std::clamp(no_pct, 0.0, 100.0), 1) + "%;");
    }

    // Leyenda compacta por partido para la cámara activa (sin SVG).
    std::ostringstream legend;
    const char* seat_field = (m_chamber_kind == "upper") ? "upper_seats" : "lower_seats";
    if (m_summary.contains("parties") && m_summary["parties"].is_array()) {
        for (const auto& p : m_summary["parties"]) {
            int64_t n = std::max<int64_t>(0, JsonInt(p, seat_field, 0));
            if (n <= 0) continue;
            std::string hex = JsonString(p, "color_hex", "#596673");
            std::string ac = JsonString(p, "acronym", JsonString(p, "id", "?"));
            legend << "<div class=\"hemi-chip\">"
                   << "<span class=\"hemi-dot\" style=\"background-color: " << EscapeXml(hex) << ";\">&#160;</span>"
                   << "<strong>" << EscapeXml(ac) << "</strong> " << n
                   << "</div>";
        }
    }
    SetInnerRml("pa-legend-row", legend.str());
    SetText(
        "pa-seat-summary",
        chamber_name + ": " + std::to_string(total_seats) + " curules · Mayoría: " + std::to_string(majority_req)
    );
    SetVisible("pa-seat-panel", m_chamber_selected_seat >= 0);
}

void AppController::UpdateChamberSeatInspector(const nlohmann::json& pick_obj) {
    std::string kind = JsonString(pick_obj, "kind", "none");
    int64_t seat_index = JsonInt(pick_obj, "seat_index", -1);
    if (kind != "seat" || seat_index < 0) {
        m_chamber_selected_seat = -1;
        SetVisible("pa-seat-panel", false);
        return;
    }

    m_chamber_selected_seat = static_cast<int>(seat_index);
    int64_t seat_num = JsonInt(pick_obj, "seat_number", seat_index + 1);
    bool present = pick_obj.contains("present") && pick_obj["present"].is_boolean() && pick_obj["present"].get<bool>();
    std::string acronym = JsonString(pick_obj, "party_acronym", JsonString(pick_obj, "party_id", "IND"));
    std::string name = JsonString(pick_obj, "legislator_name", "Legislador");
    std::string role = JsonString(pick_obj, "role", "Curul parlamentaria");
    std::string state_id = JsonString(pick_obj, "state_id");
    std::string vote_raw = JsonString(pick_obj, "vote_state", "none");
    int64_t age = JsonInt(pick_obj, "age", 0);
    std::string appearance = JsonString(pick_obj, "appearance_summary");

    std::string vote_label = "Sin voto emitido";
    if (!present) vote_label = "Ausente en esta sesión";
    else if (vote_raw == "yes") vote_label = "A favor";
    else if (vote_raw == "no") vote_label = "En contra";
    else if (vote_raw == "abstain") vote_label = "Abstención";

    std::ostringstream body;
    body << "Curul #" << seat_num << "\n";
    body << "Bancada: " << acronym << "\n";
    body << "Cargo: " << role << "\n";
    if (age > 0) {
        body << "Edad: " << age << " años\n";
    }
    if (!state_id.empty()) {
        body << "Distrito/Estado: " << state_id << "\n";
    }
    body << "Asistencia: " << (present ? "Presente" : "Ausente") << "\n";
    body << "Posición: " << vote_label << "\n";
    if (!appearance.empty()) {
        body << "Avatar 3D: " << appearance << "\n";
    }

    SetText("pa-seat-title", name);
    SetText("pa-seat-body", body.str());
    SetVisible("pa-seat-panel", true);
}

void AppController::RefreshParliamentScreen() {
    RefreshSummaryCache();
    SyncChamberFromEngine();

    int64_t next_elec = 9999;
    int64_t cur_day = static_cast<int64_t>(JsonU64(m_summary, "day", 0));
    if (m_summary.contains("president") && m_summary["president"].is_object()) {
        next_elec = static_cast<int64_t>(JsonU64(m_summary["president"], "next_election_day", 9999));
    }
    bool election_window = (next_elec - cur_day) <= 90;
    SetText("pa-btn-candidates", election_window ? "Candidatos!" : "Candidatos");
    SetButtonClass("pa-btn-candidates", "btn-green btn-sm btn-nowrap", "btn-navy-alt btn-sm btn-nowrap", election_window);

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
            bool is_selected = (!m_chamber_selected_bill_id.empty() && m_chamber_selected_bill_id == bid);
            bills_rml << "<div class=\"" << (is_selected ? "list-item-card-selected" : "list-item-card") << "\">"
                      << "<div class=\"text-card-title mb-4\">" << EscapeXml(title) << "</div>"
                      << "<div class=\"text-sm\">Etapa: " << EscapeXml(stage) << " · Est.: " << FormatDouble(support, 1) << "%</div>"
                      << "<div class=\"vote-bar\"><div class=\"vote-bar-fill\" style=\"width: "
                      << FormatDouble(clamped, 1) << "%; background-color: " << bar_color << ";\">&#160;</div></div>"
                      << "<div class=\"row\">"
                      << "<button id=\"pa-focus-" << EscapeXml(bid) << "\" class=\"btn-navy-alt btn-sm fill\">Ver votos</button>"
                      << "<button id=\"pa-adv-" << EscapeXml(bid) << "\" class=\"btn-blue btn-sm fill\">Avanzar</button>"
                      << "</div>"
                      << "</div>";
            bill_ids.push_back(bid);
        }
    }
    SetInnerRml(
        "pa-bills-list",
        bills_rml.str().empty()
            ? "<div class=\"list-item-card\"><div class=\"text-muted\">No hay proyectos en trámite ahora. Crea uno en Leyes.</div></div>"
            : bills_rml.str()
    );
    for (const auto& bid : bill_ids) {
        OnClick("pa-focus-" + bid, [this, bid](Rml::Event&) {
            m_chamber_selected_bill_id = bid;
            RefreshParliamentScreen();
        });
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
    const char* seat_field = (m_chamber_kind == "upper") ? "upper_seats" : "lower_seats";
    const char* seat_unit = (m_chamber_kind == "upper") ? "sen." : "dip.";
    std::ostringstream coal_rml;
    std::vector<std::string> coal_ids;
    if (m_summary.contains("parties") && m_summary["parties"].is_array()) {
        for (const auto& p : m_summary["parties"]) {
            std::string pid = JsonString(p, "id");
            if (pid == player_pid) continue;
            std::string pname = JsonString(p, "acronym", JsonString(p, "name", pid));
            int64_t seats = JsonInt(p, seat_field, 0);
            std::string hex = JsonString(p, "color_hex", "#596673");
            bool in_coal = p.contains("in_coalition") && p["in_coalition"].is_boolean() && p["in_coalition"].get<bool>();
            coal_rml << "<div class=\"list-divider-row\">"
                     << "<div class=\"fill text-body\" style=\"font-weight: bold; color: " << EscapeXml(hex) << ";\">"
                     << EscapeXml(pname) << " (" << seats << " " << seat_unit << ")" << (in_coal ? " · Aliado" : "") << "</div>"
                     << "<button id=\"pa-coal-" << EscapeXml(pid) << "\" class=\"btn-navy-alt btn-sm btn-nowrap\">Negociar</button>"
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

void AppController::RefreshCandidatesScreen() {
    if (!m_engine) return;
    RefreshSummaryCache();

    std::string party_hex = "#235382";
    std::string party_name = "Tu partido";
    if (const auto* pp = FindPlayerParty(m_summary)) {
        party_hex = JsonString(*pp, "color_hex", party_hex);
        party_name = JsonString(*pp, "name", party_name);
    }

    int64_t days_left = 0;
    if (m_summary.contains("president") && m_summary["president"].is_object()) {
        int64_t next_elec = static_cast<int64_t>(JsonU64(m_summary["president"], "next_election_day", 0));
        int64_t cur_day = static_cast<int64_t>(JsonU64(m_summary, "day", 0));
        days_left = std::max<int64_t>(0, next_elec - cur_day);
    }

    std::string raw = TakeRustString(pulso_get_deputy_slate_json(m_engine));
    auto slate = ParseJsonSafe(raw, nlohmann::json::object());
    bool active = slate.contains("election_active") && slate["election_active"].is_boolean() && slate["election_active"].get<bool>();
    std::string mode = JsonString(slate, "mode", "auto");
    int64_t max_c = std::max<int64_t>(1, JsonInt(slate, "max_candidates", 10));

    int64_t selected_count = 0;
    if (slate.contains("pool") && slate["pool"].is_array()) {
        for (const auto& c : slate["pool"]) {
            if (c.contains("selected") && c["selected"].is_boolean() && c["selected"].get<bool>()) {
                ++selected_count;
            }
        }
    }

    SetText(
        "ca-election-banner",
        active
            ? ("ELECCIONES EN CURSO · Faltan " + std::to_string(days_left) + " días para votar · " + party_name)
            : ("Preselección abierta · Próxima elección en " + std::to_string(days_left) + " días · " + party_name)
    );
    SetText(
        "ca-quota-summary",
        std::to_string(selected_count) + " / " + std::to_string(max_c) + " candidatos"
    );
    SetText(
        "ca-mode-label",
        mode == "manual" ? "Modo: Manual" : "Modo: Automático"
    );
    SetButtonClass("ca-btn-auto-mode", "btn-green btn-sm btn-nowrap", "btn-navy-alt btn-sm btn-nowrap", mode != "manual");
    SetButtonClass("ca-btn-manual-mode", "btn-ochre btn-sm btn-nowrap", "btn-navy-alt btn-sm btn-nowrap", mode == "manual");

    std::ostringstream list_rml;
    std::vector<int64_t> cand_ids;
    if (slate.contains("pool") && slate["pool"].is_array()) {
        for (const auto& c : slate["pool"]) {
            int64_t cid = JsonInt(c, "id", 0);
            if (cid <= 0) continue;
            uint64_t seed = JsonU64(c, "seed", 1);
            int64_t age = JsonInt(c, "age", 35);
            std::string gender = JsonString(c, "gender", "Neutral");
            std::string fname = JsonString(c, "full_name", "Aspirante");
            std::string occ = JsonString(c, "occupation", "Dirigente");
            std::string st_name = JsonString(c, "state_name", JsonString(c, "state_id", "Nacional"));
            double charisma = JsonDouble(c, "charisma", 0.5) * 100.0;
            double loyalty = JsonDouble(c, "loyalty", 0.5) * 100.0;
            bool selected = c.contains("selected") && c["selected"].is_boolean() && c["selected"].get<bool>();

            std::string portrait_uri = "svg://portrait/" + std::to_string(seed) + "/" + gender + "/" +
                                       std::to_string(age) + "/" + UrlEncodeHash(party_hex) + "/96";

            list_rml << "<div class=\"" << (selected ? "list-item-card-selected" : "list-item-card") << "\">"
                     << "<div class=\"row\" style=\"gap: 8dp;\">"
                     << "<img class=\"avatar-sm\" src=\"" << EscapeXml(portrait_uri) << "\"/>"
                     << "<div class=\"col fill\" style=\"gap: 2dp;\">"
                     << "<div class=\"text-card-title\">" << EscapeXml(fname) << " (" << age << ")</div>"
                     << "<div class=\"text-sm\">" << EscapeXml(occ) << " · " << EscapeXml(st_name) << "</div>"
                     << "<div class=\"text-muted\">Carisma: " << FormatDouble(charisma, 0)
                     << "% · Lealtad: " << FormatDouble(loyalty, 0) << "%</div>"
                     << "</div>"
                     << "<button id=\"ca-tgl-" << cid << "\" class=\""
                     << (selected ? "btn-green btn-sm btn-nowrap" : "btn-navy-alt btn-sm btn-nowrap")
                     << "\">" << (selected ? "Elegido" : "Elegir") << "</button>"
                     << "</div>"
                     << "</div>";
            cand_ids.push_back(cid);
        }
    }

    SetInnerRml(
        "ca-candidates-list",
        list_rml.str().empty()
            ? "<div class=\"text-muted\">No hay aspirantes disponibles todavía.</div>"
            : list_rml.str()
    );
    for (int64_t cid : cand_ids) {
        OnClick("ca-tgl-" + std::to_string(cid), [this, cid](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_toggle_deputy_candidate(m_engine, cid));
            if (res.rfind("ERR:", 0) == 0) {
                SetText("ca-status", res.substr(4));
                return;
            }
            SetText("ca-status", "Lista actualizada manualmente.");
            RefreshCandidatesScreen();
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
            rml << "<div class=\"list-item-card-white\">"
                << "<div class=\"text-card-title mb-4\">" << EscapeXml(title) << "</div>"
                << "<div class=\"text-sm mb-4\">Categoría: " << EscapeXml(CategoryDisplayName(cat)) << "</div>"
                << "<div class=\"text-muted mb-6\">" << EscapeXml(summary) << "</div>"
                << "<button id=\"lw-reform-" << idx << "\" class=\"btn-navy-alt btn-sm btn-block\">Reformar</button>"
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
        rml << "<div class=\"list-item-alt\">"
            << "<div class=\"row\">"
            << "<div class=\"text-body fill\" style=\"font-weight: bold;\">" << EscapeXml(c.label) << "</div>"
            << "<div id=\"lw-cval-" << i << "\" class=\"text-feedback flex-shrink-0\" style=\"font-weight: bold;\">"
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
            desk_rml << "<div class=\"list-item-alt\">"
                     << "<div class=\"text-card-title mb-6\">" << EscapeXml(JsonString(b, "title", "Decreto")) << "</div>"
                     << "<div class=\"row\">"
                     << "<button id=\"pr-sign-" << EscapeXml(bid) << "\" class=\"btn-green btn-sm fill\">Promulgar</button>"
                     << "<button id=\"pr-veto-" << EscapeXml(bid) << "\" class=\"btn-red btn-sm fill\">Vetar</button>"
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
            news_rml << "<div class=\"list-item-alt\">"
                     << "<div class=\"text-card-title mb-4\" style=\"color: #1F3448;\">"
                     << (date_lbl.empty() ? "" : ("[" + EscapeXml(date_lbl) + "] "))
                     << EscapeXml(JsonString(n, "headline", "Noticia")) << "</div>"
                     << "<div class=\"text-sm\">" << EscapeXml(JsonString(n, "impact_summary")) << "</div>"
                     << "</div>";
        }
    }
    SetInnerRml("pr-news-list", news_rml.str().empty() ? "<div class=\"text-sm\">Sin boletines recientes.</div>" : news_rml.str());
}
