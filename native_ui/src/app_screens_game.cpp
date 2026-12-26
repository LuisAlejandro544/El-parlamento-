/*
 * Pantallas activas de simulación y gobierno de `AppController`.
 *
 * Propósito y lógica:
 * - Implementa el refresco y la lógica de dominio para:
 *     - `world_map_screen.rml` (inspector territorial)
 *     - `party_screen.rml` (relaciones y campañas)
 *     - `calendar_screen.rml` (calendario de 30 días y discursos programados en medios)
 *     - `parliament_screen.rml` (sala parlamentaria 3D con diputados low-poly, votaciones y coaliciones)
 *     - `candidates_screen.rml` (selección manual o automática de candidatos a diputados)
 *     - `presidential_ticket_screen.rml` (selección de fórmula presidencial: presidente y vicepresidente)
 *     - `laws_screen.rml` (editor de proyectos normales/constitucionales, umbrales y vista previa Lua 5.5.1)
 *     - `presidency_screen.rml` (despacho presidencial, vicepresidencia, macroeconomía y boletines)
 */

#include "app_controller.h"
#include "app_internal.h"

#include <RmlUi/Core/Elements/ElementFormControlSelect.h>

#include <algorithm>
#include <cmath>
#include <cstdlib>
#include <set>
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

void AppController::PopulateCalendarSpeechTargets() {
    std::string action = m_calendar_action_kind;
    if (auto* act_sel = dynamic_cast<Rml::ElementFormControlSelect*>(El("cal-action-opt"))) {
        std::string cur = act_sel->GetValue();
        if (!cur.empty()) action = cur;
    }
    m_calendar_action_kind = action;

    bool needs_target = (action != "encourage_vote");
    SetVisible("cal-target-row", needs_target);
    if (!needs_target) return;

    auto* sel = dynamic_cast<Rml::ElementFormControlSelect*>(El("cal-target-opt"));
    if (!sel) return;
    std::string prev = sel->GetValue();
    sel->RemoveAll();

    if (action == "praise_party" || action == "attack_party") {
        if (m_summary.contains("parties") && m_summary["parties"].is_array()) {
            for (const auto& p : m_summary["parties"]) {
                std::string pid = JsonString(p, "id");
                if (pid.empty()) continue;
                std::string label = JsonString(p, "name", pid) + " (" + JsonString(p, "acronym", pid) + ")";
                sel->Add(EscapeXml(label), pid);
            }
        }
    } else {
        if (m_ideologies.empty()) {
            std::string raw = TakeRustString(pulso_get_ideology_catalog_json());
            m_ideologies = ParseJsonSafe(raw, nlohmann::json::array());
        }
        if (m_ideologies.is_array()) {
            for (const auto& item : m_ideologies) {
                std::string iid = JsonString(item, "id");
                if (iid.empty()) continue;
                std::string label = JsonString(item, "label", iid);
                sel->Add(EscapeXml(label), iid);
            }
        }
    }

    if (!prev.empty() && sel->GetValue() != prev) {
        sel->SetValue(prev);
    }
    if (sel->GetValue().empty() && sel->GetNumOptions() > 0) {
        sel->SetSelection(0);
    }
}

void AppController::RefreshCalendarScreen() {
    RefreshSummaryCache();

    uint32_t start_year = static_cast<uint32_t>(JsonU64(m_summary, "start_year", 2027));
    uint64_t cur_day = JsonU64(m_summary, "day", 0);
    uint64_t parl_start_day = 0;
    uint64_t parl_vote_day = cur_day + 30;
    uint64_t pres_vote_day = cur_day + 30;
    if (m_summary.contains("president") && m_summary["president"].is_object()) {
        const auto& pr = m_summary["president"];
        parl_start_day = JsonU64(pr, "parliament_election_start_day", 0);
        parl_vote_day = JsonU64(pr, "next_election_day", cur_day + 30);
        pres_vote_day = JsonU64(pr, "presidential_election_day", parl_vote_day);
    }
    bool dissolved = m_summary.contains("parliament_dissolved") &&
                     m_summary["parliament_dissolved"].is_boolean() &&
                     m_summary["parliament_dissolved"].get<bool>();
    double personal_sup = JsonDouble(m_summary, "leader_personal_support", 50.0);
    double party_sup = 0.0;
    if (const auto* pp = FindPlayerParty(m_summary)) {
        party_sup = JsonDouble(*pp, "national_support", 0.0);
    }

    if (!m_calendar_day_initialized || m_calendar_selected_day <= cur_day) {
        m_calendar_selected_day = cur_day + 1;
        m_calendar_day_initialized = true;
    }

    // Carga perezosa del catálogo de medios de comunicación (radio, TV, redes).
    if (!m_media_outlets.is_array() || m_media_outlets.empty()) {
        std::string raw = TakeRustString(pulso_get_media_outlets_json());
        m_media_outlets = ParseJsonSafe(raw, nlohmann::json::array());
    }
    if (auto* osel = dynamic_cast<Rml::ElementFormControlSelect*>(El("cal-outlet-opt"))) {
        std::string prev = osel->GetValue();
        if (osel->GetNumOptions() == 0 && m_media_outlets.is_array()) {
            for (const auto& o : m_media_outlets) {
                std::string oid = JsonString(o, "id");
                if (oid.empty()) continue;
                std::string label = JsonString(o, "channel_label", "Medio") + " · " +
                                    JsonString(o, "name", oid) + " (" +
                                    JsonString(o, "leaning_label", "Centro") + " · " +
                                    FormatMoney(JsonDouble(o, "cost", 0.0)) + ")";
                osel->Add(EscapeXml(label), oid);
            }
        }
        if (!prev.empty() && osel->GetValue() != prev) {
            osel->SetValue(prev);
        } else if (osel->GetValue().empty() && osel->GetNumOptions() > 0) {
            osel->SetSelection(0);
        }
    }

    if (auto* asel = dynamic_cast<Rml::ElementFormControlSelect*>(El("cal-action-opt"))) {
        if (!m_calendar_action_kind.empty() && asel->GetValue() != m_calendar_action_kind) {
            asel->SetValue(m_calendar_action_kind);
        }
    }
    PopulateCalendarSpeechTargets();

    // Indexar días con discursos pendientes y campañas para colorear celdas del calendario.
    std::set<uint64_t> speech_days;
    int pending_speeches = 0;
    if (m_summary.contains("scheduled_speeches") && m_summary["scheduled_speeches"].is_array()) {
        for (const auto& s : m_summary["scheduled_speeches"]) {
            bool done = s.contains("completed") && s["completed"].is_boolean() && s["completed"].get<bool>();
            if (!done) {
                speech_days.insert(JsonU64(s, "scheduled_day", 0));
                ++pending_speeches;
            }
        }
    }
    std::set<uint64_t> campaign_days;
    if (m_summary.contains("campaigns") && m_summary["campaigns"].is_array()) {
        for (const auto& c : m_summary["campaigns"]) {
            bool done = c.contains("completed") && c["completed"].is_boolean() && c["completed"].get<bool>();
            if (!done) campaign_days.insert(JsonU64(c, "scheduled_day", 0));
        }
    }
    std::set<uint64_t> law_days;
    if (m_summary.contains("law_drafts") && m_summary["law_drafts"].is_array()) {
        for (const auto& ld : m_summary["law_drafts"]) {
            std::string st = JsonString(ld, "status");
            if ((st == "scheduled" || st == "postponed") && ld.contains("scheduled_day") && ld["scheduled_day"].is_number()) {
                law_days.insert(JsonU64(ld, "scheduled_day", 0));
            }
        }
    }

    int64_t days_to_parl = std::max<int64_t>(0, static_cast<int64_t>(parl_vote_day) - static_cast<int64_t>(cur_day));
    int64_t days_to_pres = std::max<int64_t>(0, static_cast<int64_t>(pres_vote_day) - static_cast<int64_t>(cur_day));
    std::ostringstream stats;
    stats << "Personal: " << FormatDouble(personal_sup, 1) << "% · "
          << "Partido: " << FormatDouble(party_sup, 1) << "% · "
          << "Discursos: " << pending_speeches << " · "
          << (dissolved ? "Congreso disuelto · " : "")
          << "Parl.: " << days_to_parl << " d · Pres.: " << days_to_pres << " d";
    SetText("cal-personal-support", stats.str());

    // Cálculo mensual sincronizado con `FormatGameDate` (11 meses de 30 días + Dic de 35 días).
    static constexpr const char* kMonthNames[12] = {
        "Enero", "Febrero", "Marzo", "Abril", "Mayo", "Junio",
        "Julio", "Agosto", "Septiembre", "Octubre", "Noviembre", "Diciembre"
    };
    uint64_t cur_year_off = cur_day / 365ULL;
    size_t cur_doy = static_cast<size_t>(cur_day % 365ULL);
    int64_t cur_month_idx = static_cast<int64_t>((cur_doy / 30 < 12) ? (cur_doy / 30) : 11);
    int64_t abs_month = std::max<int64_t>(0, static_cast<int64_t>(cur_year_off) * 12 + cur_month_idx + m_calendar_month_offset);
    int64_t disp_year_off = abs_month / 12;
    int64_t disp_month_idx = abs_month % 12;
    uint32_t disp_year = start_year + static_cast<uint32_t>(disp_year_off);
    uint64_t month_start_day = static_cast<uint64_t>(disp_year_off) * 365ULL + static_cast<uint64_t>(disp_month_idx) * 30ULL;
    int days_in_month = (disp_month_idx == 11) ? 35 : 30;

    SetText("cal-month-title", std::string(kMonthNames[disp_month_idx]) + " " + std::to_string(disp_year));
    SetText("cal-selected-date", "Día seleccionado: " + FormatGameDate(start_year, m_calendar_selected_day));

    std::ostringstream grid_rml;
    std::vector<uint64_t> cell_days;
    const int total_cells = (days_in_month > 30) ? 36 : 30;
    for (int i = 0; i < total_cells; ++i) {
        if (i % 6 == 0) grid_rml << "<div class=\"cal-week-row\">";
        if (i < days_in_month) {
            uint64_t d = month_start_day + static_cast<uint64_t>(i);
            std::string cls = "cal-day-btn";
            if (d == parl_vote_day || d == pres_vote_day) cls += " cal-day-election";
            else if (d == parl_start_day) cls += " cal-day-dissolve";
            else if (law_days.count(d) > 0) cls += " cal-day-law";
            else if (speech_days.count(d) > 0) cls += " cal-day-speech";
            else if (campaign_days.count(d) > 0) cls += " cal-day-campaign";
            else if (d == cur_day) cls += " cal-day-today";
            else if (d < cur_day) cls += " cal-day-past";
            if (d == m_calendar_selected_day) cls += " cal-day-selected";
            grid_rml << "<button id=\"cal-day-" << d << "\" class=\"" << cls << "\">" << (i + 1) << "</button>";
            cell_days.push_back(d);
        } else {
            grid_rml << "<div class=\"fill\"/>";
        }
        if (i % 6 == 5) grid_rml << "</div>";
    }
    SetInnerRml("cal-grid", grid_rml.str());
    for (uint64_t d : cell_days) {
        OnClick("cal-day-" + std::to_string(d), [this, d](Rml::Event&) {
            m_calendar_selected_day = d;
            RefreshCalendarScreen();
        });
    }

    // Eventos del día seleccionado.
    std::ostringstream day_ev;
    bool bind_go_cands = false;
    bool bind_go_pres_ticket = false;
    if (m_calendar_selected_day == parl_start_day) {
        day_ev << "<div class=\"list-item-alt\"><strong>Inicio de Elecciones Parlamentarias</strong> · "
               << "Parlamento disuelto y selección de candidatos abierta."
               << "<button id=\"cal-go-cands\" class=\"btn-green btn-sm btn-block mt-4\">Llenar Candidatos a Diputados</button>"
               << "</div>";
        bind_go_cands = true;
    }
    if (m_calendar_selected_day == parl_vote_day) {
        day_ev << "<div class=\"list-item-alt\"><strong>Votación Parlamentaria</strong> · "
               << (dissolved ? "Constitución del nuevo Parlamento." : "Renovación de curules del Congreso.")
               << "<button id=\"cal-go-cands\" class=\"btn-navy-alt btn-sm btn-block mt-4\">Revisar Candidatos</button>"
               << "</div>";
        bind_go_cands = true;
    }
    if (m_calendar_selected_day == pres_vote_day) {
        bool has_vp = m_summary.contains("country") && m_summary["country"].is_object()
            ? m_summary["country"].value("has_vice_president", true)
            : true;
        day_ev << "<div class=\"list-item-alt\"><strong>Votación Presidencial</strong> · "
               << (has_vp ? "Presidente y Vicepresidente." : "Presidente de la República.")
               << "<button id=\"cal-go-pres-ticket\" class=\"btn-plum btn-sm btn-block mt-4\">Fórmula Presidencial</button>"
               << "</div>";
        bind_go_pres_ticket = true;
    }
    if (m_calendar_selected_day == cur_day) {
        day_ev << "<div class=\"text-sm mb-4\">• Hoy (" << EscapeXml(FormatGameDate(start_year, cur_day)) << ")</div>";
    }
    if (m_summary.contains("scheduled_speeches") && m_summary["scheduled_speeches"].is_array()) {
        for (const auto& s : m_summary["scheduled_speeches"]) {
            if (JsonU64(s, "scheduled_day", 0) != m_calendar_selected_day) continue;
            bool done = s.contains("completed") && s["completed"].is_boolean() && s["completed"].get<bool>();
            day_ev << "<div class=\"list-item-alt\"><strong>"
                   << EscapeXml(JsonString(s, "outlet_name", "Medio"))
                   << "</strong> · " << EscapeXml(JsonString(s, "target_label", "Discurso"))
                   << (done ? " [Emitido]" : " [Programado]") << "</div>";
        }
    }
    if (m_summary.contains("campaigns") && m_summary["campaigns"].is_array()) {
        for (const auto& c : m_summary["campaigns"]) {
            if (JsonU64(c, "scheduled_day", 0) != m_calendar_selected_day) continue;
            bool done = c.contains("completed") && c["completed"].is_boolean() && c["completed"].get<bool>();
            day_ev << "<div class=\"text-sm mb-4\">• Campaña: "
                   << EscapeXml(JsonString(c, "title", "Campaña"))
                   << (done ? " [Realizada]" : " [Programada]") << "</div>";
        }
    }
    bool bind_go_law_drafts = false;
    if (m_summary.contains("law_drafts") && m_summary["law_drafts"].is_array()) {
        for (const auto& ld : m_summary["law_drafts"]) {
            std::string st = JsonString(ld, "status");
            if ((st != "scheduled" && st != "postponed") ||
                !ld.contains("scheduled_day") || !ld["scheduled_day"].is_number()) continue;
            if (JsonU64(ld, "scheduled_day", 0) != m_calendar_selected_day) continue;
            day_ev << "<div class=\"list-item-alt\"><strong>Debate de Ley</strong> · "
                   << EscapeXml(JsonString(ld, "title", "Proyecto"))
                   << " (Ponente: " << EscapeXml(JsonString(ld, "presenter_name", "Titular")) << ")"
                   << (st == "postponed" ? " [Prórroga]" : " [Agendada]")
                   << "<button id=\"cal-go-drafts\" class=\"btn-ochre btn-sm btn-block mt-4\">Ver Agenda de Leyes</button>"
                   << "</div>";
            bind_go_law_drafts = true;
        }
    }
    SetInnerRml(
        "cal-day-events",
        day_ev.str().empty()
            ? "<div class=\"text-muted\">Sin eventos en este día. Puedes agendar un discurso a la derecha.</div>"
            : day_ev.str()
    );
    if (bind_go_cands) {
        OnClick("cal-go-cands", [this](Rml::Event&) {
            NavigateTo("candidates", true);
        });
    }
    if (bind_go_pres_ticket) {
        OnClick("cal-go-pres-ticket", [this](Rml::Event&) {
            NavigateTo("presidential_ticket", true);
        });
    }
    if (bind_go_law_drafts) {
        OnClick("cal-go-drafts", [this](Rml::Event&) {
            NavigateTo("law_drafts", true);
        });
    }

    // Lista de discursos agendados y emitidos (con botón Cancelar para los pendientes).
    std::ostringstream sp_rml;
    std::vector<int64_t> cancel_ids;
    if (m_summary.contains("scheduled_speeches") && m_summary["scheduled_speeches"].is_array()) {
        int shown = 0;
        for (const auto& s : m_summary["scheduled_speeches"]) {
            int64_t sid = JsonInt(s, "id", 0);
            uint64_t sday = JsonU64(s, "scheduled_day", 0);
            bool done = s.contains("completed") && s["completed"].is_boolean() && s["completed"].get<bool>();
            std::string action_kind = JsonString(s, "action_kind", "encourage_vote");
            std::string action_lbl = "Llamado al voto";
            if (action_kind == "praise_party") action_lbl = "Elogiar partido";
            else if (action_kind == "attack_party") action_lbl = "Criticar partido";
            else if (action_kind == "praise_ideology") action_lbl = "Defender ideología";
            else if (action_kind == "attack_ideology") action_lbl = "Criticar ideología";

            std::string leaning = JsonString(s, "audience_leaning", "centro");
            std::string channel = JsonString(s, "channel", "radio");
            sp_rml << "<div class=\"" << (done ? "list-item-alt" : "list-item-card") << "\">"
                   << "<div class=\"text-card-title mb-4\">"
                   << EscapeXml(FormatGameDate(start_year, sday)) << " · "
                   << EscapeXml(JsonString(s, "outlet_name", "Medio")) << "</div>"
                   << "<div class=\"text-sm mb-4\">"
                   << EscapeXml(channel) << " (" << EscapeXml(leaning) << ") · "
                   << EscapeXml(action_lbl) << ": " << EscapeXml(JsonString(s, "target_label"))
                   << "</div>";
            if (done) {
                std::string rs = JsonString(s, "result_summary");
                sp_rml << "<div class=\"text-muted\">[Emitido] " << EscapeXml(rs) << "</div>";
            } else if (sid > 0) {
                sp_rml << "<button id=\"cal-cancel-" << sid << "\" class=\"btn-red btn-sm btn-block\">Cancelar (reembolso 50%)</button>";
                cancel_ids.push_back(sid);
            }
            sp_rml << "</div>";
            if (++shown >= 14) break;
        }
    }
    SetInnerRml(
        "cal-speeches-list",
        sp_rml.str().empty()
            ? "<div class=\"text-muted\">No tienes discursos programados todavía.</div>"
            : sp_rml.str()
    );
    for (int64_t sid : cancel_ids) {
        OnClick("cal-cancel-" + std::to_string(sid), [this, sid](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_cancel_scheduled_speech(m_engine, sid));
            if (res.rfind("ERR:", 0) == 0) {
                SetText("cal-feedback", res.substr(4));
                return;
            }
            SetText("cal-feedback", res.empty() ? "Discurso cancelado." : res);
            RefreshSummaryCache();
            UpdateTopBarStats();
            RefreshCalendarScreen();
        });
    }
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
    bool dissolved = j.contains("parliament_dissolved") &&
                     j["parliament_dissolved"].is_boolean() &&
                     j["parliament_dissolved"].get<bool>();
    int64_t total_seats = std::max<int64_t>(0, JsonInt(j, "total_seats", 0));
    int64_t present_seats = std::max<int64_t>(0, JsonInt(j, "present_seats", 0));
    int64_t absent_seats = std::max<int64_t>(0, JsonInt(j, "absent_seats", 0));
    int64_t majority_req = dissolved ? 0 : std::max<int64_t>(1, JsonInt(j, "majority_required", (total_seats / 2) + 1));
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

    int64_t days_to_elec = 0;
    if (m_summary.contains("president") && m_summary["president"].is_object()) {
        int64_t next_elec = static_cast<int64_t>(JsonU64(m_summary["president"], "next_election_day", 0));
        int64_t cur_day = static_cast<int64_t>(JsonU64(m_summary, "day", 0));
        days_to_elec = std::max<int64_t>(0, next_elec - cur_day);
    }

    SetText("pa-btn-house", m_chamber_kind == "upper" ? "Cámara: Alta" : "Cámara: Baja");
    SetText("pa-btn-layout", "Sala: " + layout_label);
    SetText("pa-chamber-badge", dissolved ? (chamber_name + " (Disuelto)") : chamber_name);
    SetText(
        "pa-presence-summary",
        dissolved
            ? "0/0 (Disuelto)"
            : (std::to_string(present_seats) + "/" + std::to_string(total_seats) +
               (absent_seats > 0 ? (" (" + std::to_string(absent_seats) + " aus.)") : ""))
    );
    SetText("pa-majority-summary", std::to_string(majority_req));
    SetText(
        "pa-bill-title-active",
        dissolved
            ? ("Parlamento disuelto hasta elecciones (" + std::to_string(days_to_elec) + " días)")
            : (bill_title.empty() ? "Sesión ordinaria (sin votación activa)" : bill_title)
    );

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
    if (dissolved) {
        SetInnerRml("pa-legend-row", "<div class=\"hemi-chip\">Sin bancadas hasta las elecciones</div>");
        SetText("pa-seat-summary", "Sala vacía · Elecciones en " + std::to_string(days_to_elec) + " días");
        m_chamber_selected_seat = -1;
        SetVisible("pa-seat-panel", false);
        return;
    }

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

    auto threshold_short = [](const std::string& key) -> const char* {
        if (key == "simple_majority") return "Simple";
        if (key == "three_fifths") return "3/5";
        if (key == "two_thirds") return "2/3";
        if (key == "supermajority") return "Supermayoría";
        if (key == "unanimity") return "Unanimidad";
        if (key == "plurality") return "Pluralidad";
        return "50%+1";
    };

    std::ostringstream bills_rml;
    std::vector<std::string> bill_ids;
    if (m_summary.contains("active_bills") && m_summary["active_bills"].is_array()) {
        for (const auto& b : m_summary["active_bills"]) {
            std::string bid = JsonString(b, "id");
            std::string title = JsonString(b, "title", "Proyecto de ley");
            std::string stage = BillStageDisplayName(JsonString(b, "stage", "Committee"));
            std::string ltype = JsonString(b, "law_type", "normal");
            std::string ltype_lbl = (ltype == "constitutional") ? "Constitucional" : "Normal";
            std::string thr_key = JsonString(b, "voting_threshold", "absolute_majority");
            double support = JsonDouble(b, "projected_yes_pct", 50.0);
            double clamped = std::clamp(support, 0.0, 100.0);
            const char* bar_color = clamped >= 50.0 ? "#2E6F4E" : (clamped >= 40.0 ? "#B76E22" : "#9B2C2C");
            bool is_selected = (!m_chamber_selected_bill_id.empty() && m_chamber_selected_bill_id == bid);
            bills_rml << "<div class=\"" << (is_selected ? "list-item-card-selected" : "list-item-card") << "\">"
                      << "<div class=\"text-card-title mb-4\">" << EscapeXml(title) << "</div>"
                      << "<div class=\"text-sm\">[" << ltype_lbl << " · " << threshold_short(thr_key) << "] "
                      << EscapeXml(stage) << " · Est.: " << FormatDouble(support, 1) << "%</div>"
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
    bool dissolved = m_summary.contains("parliament_dissolved") &&
                     m_summary["parliament_dissolved"].is_boolean() &&
                     m_summary["parliament_dissolved"].get<bool>();
    int64_t days_to_elec = std::max<int64_t>(0, next_elec - cur_day);
    std::string empty_bills_msg = dissolved
        ? ("<div class=\"list-item-card\"><div class=\"text-card-title mb-4\">Parlamento disuelto</div>"
           "<div class=\"text-muted\">Votación parlamentaria en " + std::to_string(days_to_elec) +
           " días. La lista de candidatos a diputados está abierta en Candidatos.</div></div>")
        : "<div class=\"list-item-card\"><div class=\"text-muted\">No hay proyectos en trámite ahora. Crea uno en Leyes.</div></div>";
    SetInnerRml(
        "pa-bills-list",
        bills_rml.str().empty() ? empty_bills_msg : bills_rml.str()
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

void AppController::RefreshPresidentialTicketScreen() {
    if (!m_engine) return;
    RefreshSummaryCache();

    std::string party_hex = "#235382";
    std::string party_name = "Tu partido";
    if (const auto* pp = FindPlayerParty(m_summary)) {
        party_hex = JsonString(*pp, "color_hex", party_hex);
        party_name = JsonString(*pp, "name", party_name);
    }

    bool has_vp = m_summary.contains("country") && m_summary["country"].is_object()
        ? m_summary["country"].value("has_vice_president", true)
        : true;
    SetVisible("pt-vp-card", has_vp);
    SetVisible("pt-vp-disabled-note", !has_vp);

    int64_t cur_day = static_cast<int64_t>(JsonU64(m_summary, "day", 0));
    int64_t pres_day = cur_day + 30;
    if (m_summary.contains("president") && m_summary["president"].is_object()) {
        pres_day = static_cast<int64_t>(JsonU64(m_summary["president"], "presidential_election_day", cur_day + 30));
    }
    int64_t days_left = std::max<int64_t>(0, pres_day - cur_day);

    std::string raw = TakeRustString(pulso_get_presidential_ticket_json(m_engine));
    auto ticket = ParseJsonSafe(raw, nlohmann::json::object());
    std::string mode = JsonString(ticket, "mode", "auto");
    int64_t pres_id = (ticket.contains("president_candidate_id") && ticket["president_candidate_id"].is_number())
        ? ticket["president_candidate_id"].get<int64_t>()
        : -1;
    int64_t vp_id = (ticket.contains("vice_president_candidate_id") && ticket["vice_president_candidate_id"].is_number())
        ? ticket["vice_president_candidate_id"].get<int64_t>()
        : -1;

    SetText(
        "pt-banner",
        "Fórmula " + party_name + " · Elección en " + std::to_string(days_left) +
        " d · Modo: " + (mode == "manual" ? "Manual" : "Automático")
    );

    const nlohmann::json* pres_obj = nullptr;
    const nlohmann::json* vp_obj = nullptr;
    if (ticket.contains("pool") && ticket["pool"].is_array()) {
        for (const auto& c : ticket["pool"]) {
            int64_t cid = JsonInt(c, "id", 0);
            if (cid == pres_id) pres_obj = &c;
            if (cid == vp_id) vp_obj = &c;
        }
    }

    auto render_slot = [&](const nlohmann::json* c, const char* portrait_id, const char* info_id, const char* empty_lbl) {
        if (!c) {
            SetText(info_id, empty_lbl);
            return;
        }
        uint64_t seed = JsonU64(*c, "seed", 1);
        int64_t age = JsonInt(*c, "age", 45);
        std::string gender = JsonString(*c, "gender", "Neutral");
        std::string fname = JsonString(*c, "full_name", "Candidato");
        std::string occ = JsonString(*c, "occupation", "Dirigente");
        double charisma = JsonDouble(*c, "charisma", 0.5) * 100.0;
        double loyalty = JsonDouble(*c, "loyalty", 0.5) * 100.0;
        SetImageSrc(
            portrait_id,
            "svg://portrait/" + std::to_string(seed) + "/" + gender + "/" +
            std::to_string(age) + "/" + UrlEncodeHash(party_hex) + "/96"
        );
        SetText(
            info_id,
            fname + " (" + std::to_string(age) + ")\n" +
            occ + "\n" +
            "Carisma: " + FormatDouble(charisma, 0) + "% · Lealtad: " + FormatDouble(loyalty, 0) + "%"
        );
    };

    render_slot(pres_obj, "pt-pres-portrait", "pt-pres-info", "Sin candidato a Presidente");
    if (has_vp) {
        render_slot(vp_obj, "pt-vp-portrait", "pt-vp-info", "Sin candidato a Vicepresidente");
    }

    std::ostringstream pool_rml;
    std::vector<int64_t> pool_ids;
    if (ticket.contains("pool") && ticket["pool"].is_array()) {
        for (const auto& c : ticket["pool"]) {
            int64_t cid = JsonInt(c, "id", 0);
            if (cid <= 0) continue;
            uint64_t seed = JsonU64(c, "seed", 1);
            int64_t age = JsonInt(c, "age", 40);
            std::string gender = JsonString(c, "gender", "Neutral");
            std::string fname = JsonString(c, "full_name", "Precandidato");
            std::string occ = JsonString(c, "occupation", "Dirigente");
            std::string st_name = JsonString(c, "state_name", JsonString(c, "state_id", "Nacional"));
            double charisma = JsonDouble(c, "charisma", 0.5) * 100.0;
            double loyalty = JsonDouble(c, "loyalty", 0.5) * 100.0;
            bool is_pres = (cid == pres_id);
            bool is_vp = has_vp && (cid == vp_id);

            std::string portrait_uri = "svg://portrait/" + std::to_string(seed) + "/" + gender + "/" +
                                       std::to_string(age) + "/" + UrlEncodeHash(party_hex) + "/96";

            pool_rml << "<div class=\"" << ((is_pres || is_vp) ? "list-item-card-selected" : "list-item-card") << "\">"
                     << "<div class=\"row\" style=\"gap: 8dp;\">"
                     << "<img class=\"avatar-sm\" src=\"" << EscapeXml(portrait_uri) << "\"/>"
                     << "<div class=\"col fill\" style=\"gap: 2dp;\">"
                     << "<div class=\"text-card-title\">" << EscapeXml(fname) << " (" << age << ")"
                     << (is_pres ? " [Pres.]" : (is_vp ? " [Vice.]" : "")) << "</div>"
                     << "<div class=\"text-sm\">" << EscapeXml(occ) << " · " << EscapeXml(st_name) << "</div>"
                     << "<div class=\"text-muted\">Carisma: " << FormatDouble(charisma, 0)
                     << "% · Lealtad: " << FormatDouble(loyalty, 0) << "%</div>"
                     << "</div>"
                     << "</div>"
                     << "<div class=\"row mt-4\" style=\"gap: 6dp;\">"
                     << "<button id=\"pt-pick-p-" << cid << "\" class=\""
                     << (is_pres ? "btn-blue btn-sm fill" : "btn-navy-alt btn-sm fill")
                     << "\">" << (is_pres ? "Es Presidente" : "Elegir Presidente") << "</button>";
            if (has_vp) {
                pool_rml << "<button id=\"pt-pick-vp-" << cid << "\" class=\""
                         << (is_vp ? "btn-ochre btn-sm fill" : "btn-alt btn-sm fill")
                         << "\">" << (is_vp ? "Es Vicepres." : "Elegir Vicepres.") << "</button>";
            }
            pool_rml << "</div></div>";
            pool_ids.push_back(cid);
        }
    }

    SetInnerRml(
        "pt-pool-list",
        pool_rml.str().empty()
            ? "<div class=\"text-muted\">No hay precandidatos disponibles en tu partido.</div>"
            : pool_rml.str()
    );
    for (int64_t cid : pool_ids) {
        OnClick("pt-pick-p-" + std::to_string(cid), [this, cid](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_set_presidential_candidate(m_engine, "president", cid));
            if (res.rfind("ERR:", 0) == 0) {
                SetText("pt-status", res.substr(4));
                return;
            }
            SetText("pt-status", "Candidato a Presidente actualizado.");
            RefreshPresidentialTicketScreen();
        });
        if (has_vp) {
            OnClick("pt-pick-vp-" + std::to_string(cid), [this, cid](Rml::Event&) {
                if (!m_engine) return;
                std::string res = TakeRustString(pulso_set_presidential_candidate(m_engine, "vice_president", cid));
                if (res.rfind("ERR:", 0) == 0) {
                    SetText("pt-status", res.substr(4));
                    return;
                }
                SetText("pt-status", "Candidato a Vicepresidente actualizado.");
                RefreshPresidentialTicketScreen();
            });
        }
    }
}

void AppController::RefreshLawsScreen() {
    RefreshSummaryCache();

    // Carga perezosa de categorías (10 con icono SVG) y catálogo de las 30 leyes reales.
    if (!m_law_categories.is_array() || m_law_categories.empty()) {
        std::string raw = TakeRustString(pulso_get_law_categories_json());
        m_law_categories = ParseJsonSafe(raw, nlohmann::json::array());
    }
    if (!m_law_catalog.is_array() || m_law_catalog.empty()) {
        std::string raw = TakeRustString(pulso_get_law_catalog_json());
        m_law_catalog = ParseJsonSafe(raw, nlohmann::json::array());
    }

    auto cat_label_of = [this](const std::string& cid) -> std::string {
        if (m_law_categories.is_array()) {
            for (const auto& c : m_law_categories) {
                if (JsonString(c, "id") == cid) return JsonString(c, "label", cid);
            }
        }
        return CategoryDisplayName(cid);
    };

    auto fmt_delta = [](double v, const char* unit, int prec = 1) -> std::string {
        std::ostringstream o;
        o << (v >= 0.0 ? "+" : "") << FormatDouble(v, prec) << unit;
        return o.str();
    };

    // Franja superior con indicadores reales de la nación.
    std::ostringstream ind_rml;
    if (m_summary.contains("indicators") && m_summary["indicators"].is_object()) {
        const auto& mc = m_summary["indicators"];
        ind_rml << "<div class=\"ind-chip\"><strong>PIB:</strong> $" << FormatDouble(JsonDouble(mc, "gdp_billion_usd", 0.0), 0) << "B</div>"
                << "<div class=\"ind-chip\"><strong>PIB/cáp.:</strong> $" << FormatDouble(JsonDouble(mc, "gdp_per_capita_usd", 0.0), 0) << "</div>"
                << "<div class=\"ind-chip\"><strong>Ingresos:</strong> $" << FormatDouble(JsonDouble(mc, "annual_revenue_b", 0.0), 1) << "B</div>"
                << "<div class=\"ind-chip\"><strong>Gasto:</strong> $" << FormatDouble(JsonDouble(mc, "annual_expense_b", 0.0), 1) << "B</div>"
                << "<div class=\"ind-chip\"><strong>Presupuesto:</strong> $" << FormatDouble(JsonDouble(mc, "national_budget_b", 0.0), 1) << "B</div>"
                << "<div class=\"ind-chip\"><strong>Inflación:</strong> " << FormatDouble(JsonDouble(mc, "inflation", 0.0), 2) << "%</div>"
                << "<div class=\"ind-chip\"><strong>Robo:</strong> " << FormatDouble(JsonDouble(mc, "theft_rate", 0.0), 0) << "/100k</div>"
                << "<div class=\"ind-chip\"><strong>Homicidios:</strong> " << FormatDouble(JsonDouble(mc, "murder_rate", 0.0), 1) << "/100k</div>"
                << "<div class=\"ind-chip\"><strong>Migración:</strong> " << FormatDouble(JsonDouble(mc, "immigration_net_k", 0.0), 0) << "k</div>"
                << "<div class=\"ind-chip\"><strong>Democracia:</strong> " << FormatDouble(JsonDouble(mc, "democracy_index", 0.0), 1) << "/100</div>"
                << "<div class=\"ind-chip\"><strong>Felicidad:</strong> " << FormatDouble(JsonDouble(mc, "happiness_index", 55.0), 1) << "/100</div>";
    }
    SetInnerRml("lw-indicators", ind_rml.str());

    // Filtros de las 10 categorías con icono SVG propio (svg://cat/{id}/32).
    std::ostringstream flt_rml;
    std::vector<std::string> flt_ids;
    flt_rml << "<button id=\"lw-flt-all\" class=\"cat-chip-btn"
            << (m_selected_law_category == "all" ? " cat-chip-active" : "")
            << "\">Todas (" << m_law_catalog.size() << ")</button>";
    flt_ids.push_back("all");
    if (m_law_categories.is_array()) {
        for (const auto& c : m_law_categories) {
            std::string cid = JsonString(c, "id");
            std::string clbl = JsonString(c, "label", cid);
            if (cid.empty()) continue;
            bool active = (m_selected_law_category == cid);
            flt_rml << "<button id=\"lw-flt-" << EscapeXml(cid) << "\" class=\"cat-chip-btn"
                    << (active ? " cat-chip-active" : "") << "\">"
                    << "<img class=\"cat-icon-sm\" src=\"svg://cat/" << EscapeXml(cid) << "/32\"/>"
                    << EscapeXml(clbl) << "</button>";
            flt_ids.push_back(cid);
        }
    }
    SetInnerRml("lw-cat-filters", flt_rml.str());
    for (const auto& cid : flt_ids) {
        OnClick("lw-flt-" + cid, [this, cid](Rml::Event&) {
            m_selected_law_category = cid;
            RefreshLawsScreen();
        });
    }

    // Selector de miembro redactor del partido jugador.
    std::string player_party_id = JsonString(m_summary, "player_party_id");
    nlohmann::json members = nlohmann::json::array();
    if (m_engine && !player_party_id.empty()) {
        std::string raw_m = TakeRustString(pulso_get_party_members_json(m_engine, player_party_id.c_str()));
        members = ParseJsonSafe(raw_m, nlohmann::json::array());
    }
    if (auto* dsel = dynamic_cast<Rml::ElementFormControlSelect*>(El("lw-drafter-opt"))) {
        dsel->RemoveAll();
        if (members.is_array()) {
            for (const auto& m : members) {
                int64_t mid = JsonInt(m, "id", 0);
                if (mid <= 0) continue;
                std::string mname = JsonString(m, "full_name", "Miembro");
                dsel->Add(EscapeXml(mname), std::to_string(mid));
            }
        }
        if (m_selected_drafter_id > 0) {
            dsel->SetValue(std::to_string(m_selected_drafter_id));
        }
        if (dsel->GetValue().empty() && dsel->GetNumOptions() > 0) {
            dsel->SetSelection(0);
            m_selected_drafter_id = std::atoll(dsel->GetValue().c_str());
        }
    }

    // Catálogo de las 21 leyes reales con impactos y botón "Asignar redacción".
    std::ostringstream cat_rml;
    std::vector<std::string> assign_ids;
    if (m_law_catalog.is_array()) {
        for (const auto& law : m_law_catalog) {
            std::string lid = JsonString(law, "id");
            std::string lcat = JsonString(law, "category");
            if (m_selected_law_category != "all" && lcat != m_selected_law_category) continue;
            std::string title = JsonString(law, "title", "Ley");
            std::string summary = JsonString(law, "summary");
            std::string ltype = JsonString(law, "law_type", "normal");
            int64_t base_days = JsonInt(law, "base_draft_days", 20);
            int64_t complexity = JsonInt(law, "complexity", 2);
            const auto& imp = law.contains("impacts") && law["impacts"].is_object()
                ? law["impacts"]
                : nlohmann::json::object();

            cat_rml << "<div class=\"list-item-card-white\">"
                    << "<div class=\"row mb-4\" style=\"gap: 8dp;\">"
                    << "<img class=\"cat-icon-md\" src=\"svg://cat/" << EscapeXml(lcat) << "/48\"/>"
                    << "<div class=\"fill\">"
                    << "<div class=\"text-card-title\">" << EscapeXml(title) << "</div>"
                    << "<div class=\"text-sm\">" << EscapeXml(cat_label_of(lcat))
                    << " · " << (ltype == "constitutional" ? "Constitucional" : "Normal")
                    << " · ~" << base_days << " días (Compl. " << complexity << "/5)</div>"
                    << "</div></div>"
                    << "<div class=\"text-muted mb-4\">" << EscapeXml(summary) << "</div>"
                    << "<div class=\"impact-strip text-sm\">"
                    << "PIB " << fmt_delta(JsonDouble(imp, "gdp_pct_delta", 0.0), "%", 2)
                    << " · Ingresos " << fmt_delta(JsonDouble(imp, "revenue_pct_delta", 0.0), "%", 1)
                    << " · Gasto " << fmt_delta(JsonDouble(imp, "expense_pct_delta", 0.0), "%", 1)
                    << " · Infl. " << fmt_delta(JsonDouble(imp, "inflation_delta", 0.0), "pp", 2)
                    << " · Robo " << fmt_delta(JsonDouble(imp, "theft_delta", 0.0), "", 0)
                    << " · Hom. " << fmt_delta(JsonDouble(imp, "murder_delta", 0.0), "", 1)
                    << " · Dem. " << fmt_delta(JsonDouble(imp, "democracy_delta", 0.0), "", 1)
                    << " · Fel. " << fmt_delta(JsonDouble(imp, "happiness_delta", 0.0), "", 1)
                    << "</div>"
                    << "<button id=\"lw-assign-" << EscapeXml(lid) << "\" class=\"btn-green btn-sm btn-block\">Encargar Redacción</button>"
                    << "</div>";
            assign_ids.push_back(lid);
        }
    }
    SetInnerRml(
        "lw-catalog-list",
        cat_rml.str().empty() ? "<div class=\"text-muted\">Sin leyes en esta categoría.</div>" : cat_rml.str()
    );
    for (const auto& lid : assign_ids) {
        OnClick("lw-assign-" + lid, [this, lid](Rml::Event&) {
            if (!m_engine) return;
            std::string dv = GetSelectValue("lw-drafter-opt");
            int64_t drafter_id = dv.empty() ? m_selected_drafter_id : std::atoll(dv.c_str());
            if (drafter_id <= 0) {
                SetText("lw-feedback", "Selecciona un miembro de tu partido como redactor.");
                return;
            }
            std::string res = TakeRustString(pulso_assign_law_draft(m_engine, lid.c_str(), drafter_id));
            if (res.rfind("ERR:", 0) == 0) {
                SetText("lw-feedback", res.substr(4));
            } else {
                auto parsed = ParseJsonSafe(res, nlohmann::json::object());
                int64_t days = JsonInt(parsed, "total_days", 20);
                SetText("lw-feedback", "Redacción iniciada (~" + std::to_string(days) + " días). Revisa el avance en Redacción y Agenda.");
            }
            RefreshLawsScreen();
        });
    }

    // Resumen de estado de redacción y discusión.
    int drafting = 0, ready = 0, scheduled = 0;
    if (m_summary.contains("law_drafts") && m_summary["law_drafts"].is_array()) {
        for (const auto& d : m_summary["law_drafts"]) {
            std::string st = JsonString(d, "status");
            if (st == "drafting") ++drafting;
            else if (st == "ready") ++ready;
            else if (st == "scheduled" || st == "postponed" || st == "in_discussion") ++scheduled;
        }
    }
    bool disc_open = m_summary.contains("active_discussion") && m_summary["active_discussion"].is_object();
    SetText(
        "lw-draft-summary",
        "En redacción: " + std::to_string(drafting) + "\n" +
        "Listas en biblioteca: " + std::to_string(ready) + "\n" +
        "Agendadas / en trámite: " + std::to_string(scheduled) +
        (disc_open ? "\n¡Hay un debate abierto en cámara!" : "")
    );
    SetButtonClass("lw-btn-discussion", "btn-red btn-sm btn-nowrap", "btn-ochre btn-sm btn-nowrap", disc_open);

    // Leyes base vigentes del país (solo lectura informativa).
    std::ostringstream rml;
    if (m_summary.contains("laws") && m_summary["laws"].is_array()) {
        for (const auto& l : m_summary["laws"]) {
            std::string title = JsonString(l, "title", "Ley vigente");
            std::string cat = JsonString(l, "category", "economia");
            std::string ltype = JsonString(l, "law_type", "normal");
            rml << "<div class=\"list-item-alt\">"
                << "<div class=\"text-card-title\">" << EscapeXml(title) << "</div>"
                << "<div class=\"text-sm\">" << (ltype == "constitutional" ? "Constitucional" : "Normal")
                << " · " << EscapeXml(CategoryDisplayName(cat)) << "</div>"
                << "</div>";
        }
    }
    SetInnerRml("lw-laws-list", rml.str().empty() ? "<div class=\"text-muted\">Sin leyes base cargadas.</div>" : rml.str());
}

void AppController::RefreshCustomLawScreen() {
    RefreshSummaryCache();

    if (!m_law_categories.is_array() || m_law_categories.empty()) {
        std::string raw = TakeRustString(pulso_get_law_categories_json());
        m_law_categories = ParseJsonSafe(raw, nlohmann::json::array());
    }
    if (!m_custom_law_options.is_array() || m_custom_law_options.empty()) {
        std::string raw = TakeRustString(pulso_get_custom_law_options_json("all"));
        m_custom_law_options = ParseJsonSafe(raw, nlohmann::json::array());
    }

    if (auto* csel = dynamic_cast<Rml::ElementFormControlSelect*>(El("cl-category"))) {
        csel->RemoveAll();
        if (m_law_categories.is_array()) {
            for (const auto& c : m_law_categories) {
                std::string cid = JsonString(c, "id");
                if (cid.empty()) continue;
                csel->Add(EscapeXml(JsonString(c, "label", cid)), cid);
            }
        }
        csel->SetValue(m_custom_law_category);
        if (csel->GetValue().empty() && csel->GetNumOptions() > 0) {
            csel->SetSelection(0);
            m_custom_law_category = csel->GetValue();
        }
    }

    if (auto* tsel = dynamic_cast<Rml::ElementFormControlSelect*>(El("cl-law-type"))) {
        tsel->RemoveAll();
        tsel->Add("Normal", "normal");
        tsel->Add("Constitucional", "constitutional");
        tsel->SetValue(m_custom_law_type);
    }

    if (auto* thsel = dynamic_cast<Rml::ElementFormControlSelect*>(El("cl-threshold"))) {
        thsel->RemoveAll();
        thsel->Add("Mayoría simple", "simple_majority");
        thsel->Add("Mayoría absoluta", "absolute_majority");
        thsel->Add("Tres quintos (3/5)", "three_fifths");
        thsel->Add("Dos tercios (2/3)", "two_thirds");
        thsel->SetValue(m_custom_law_threshold);
    }

    std::string player_party_id = JsonString(m_summary, "player_party_id");
    nlohmann::json members = nlohmann::json::array();
    if (m_engine && !player_party_id.empty()) {
        std::string raw_m = TakeRustString(pulso_get_party_members_json(m_engine, player_party_id.c_str()));
        members = ParseJsonSafe(raw_m, nlohmann::json::array());
    }
    if (auto* dsel = dynamic_cast<Rml::ElementFormControlSelect*>(El("cl-drafter"))) {
        dsel->RemoveAll();
        if (members.is_array()) {
            for (const auto& m : members) {
                int64_t mid = JsonInt(m, "id", 0);
                if (mid <= 0) continue;
                dsel->Add(EscapeXml(JsonString(m, "full_name", "Miembro")), std::to_string(mid));
            }
        }
        if (m_custom_law_drafter_id > 0) {
            dsel->SetValue(std::to_string(m_custom_law_drafter_id));
        }
        if (dsel->GetValue().empty() && dsel->GetNumOptions() > 0) {
            dsel->SetSelection(0);
            m_custom_law_drafter_id = std::atoll(dsel->GetValue().c_str());
        }
    }

    SetInputValue("cl-title", m_custom_law_title);
    SetInputValue("cl-summary", m_custom_law_summary);

    auto has_id = [](const std::vector<std::string>& vec, const std::string& id) {
        for (const auto& item : vec) {
            if (item == id) return true;
        }
        return false;
    };
    auto toggle_id = [](std::vector<std::string>& vec, const std::string& id) -> bool {
        for (auto it = vec.begin(); it != vec.end(); ++it) {
            if (*it == id) {
                vec.erase(it);
                return true;
            }
        }
        if (vec.size() >= 3) return false;
        vec.push_back(id);
        return true;
    };

    int ben_pts = 0;
    int sac_pts = 0;
    double d_gdp = 0.0, d_rev = 0.0, d_exp = 0.0, d_inf = 0.0, d_unemp = 0.0;
    double d_theft = 0.0, d_murd = 0.0, d_dem = 0.0, d_app = 0.0, d_hap = 0.0;
    auto acc_imp = [&](const nlohmann::json& opt) {
        if (!opt.contains("impacts") || !opt["impacts"].is_object()) return;
        const auto& im = opt["impacts"];
        d_gdp += JsonDouble(im, "gdp_pct_delta", 0.0);
        d_rev += JsonDouble(im, "revenue_pct_delta", 0.0);
        d_exp += JsonDouble(im, "expense_pct_delta", 0.0);
        d_inf += JsonDouble(im, "inflation_delta", 0.0);
        d_unemp += JsonDouble(im, "unemployment_delta", 0.0);
        d_theft += JsonDouble(im, "theft_delta", 0.0);
        d_murd += JsonDouble(im, "murder_delta", 0.0);
        d_dem += JsonDouble(im, "democracy_delta", 0.0);
        d_app += JsonDouble(im, "approval_delta", 0.0);
        d_hap += JsonDouble(im, "happiness_delta", 0.0);
    };

    std::ostringstream ben_rml;
    std::ostringstream sac_rml;
    std::vector<std::string> ben_bind;
    std::vector<std::string> sac_bind;

    if (m_custom_law_options.is_array()) {
        for (const auto& opt : m_custom_law_options) {
            std::string oid = JsonString(opt, "id");
            std::string ocat = JsonString(opt, "category", "all");
            std::string okind = JsonString(opt, "kind");
            if (ocat != "all" && ocat != m_custom_law_category) continue;
            int pts = static_cast<int>(JsonInt(opt, "points", 1));
            std::string lbl = JsonString(opt, "label", oid);
            std::string desc = JsonString(opt, "description");
            bool is_ben = (okind == "benefit");
            bool selected = is_ben ? has_id(m_custom_law_benefits, oid) : has_id(m_custom_law_sacrifices, oid);

            if (selected) {
                if (is_ben) ben_pts += pts;
                else sac_pts += pts;
                acc_imp(opt);
            }

            std::ostringstream& out = is_ben ? ben_rml : sac_rml;
            out << "<div class=\"" << (selected ? "list-item-card-selected" : "list-item-card-white") << "\">"
                << "<div class=\"row\" style=\"gap: 8dp;\">"
                << "<div class=\"fill\">"
                << "<div class=\"text-card-title\">" << EscapeXml(lbl) << " (" << (is_ben ? "-" : "+") << pts << " pt)</div>"
                << "<div class=\"text-sm\">" << EscapeXml(desc) << "</div>"
                << "</div>"
                << "<button id=\"cl-opt-" << EscapeXml(oid) << "\" class=\""
                << (selected ? (is_ben ? "btn-green" : "btn-red") : "btn-alt")
                << " btn-sm btn-nowrap\">" << (selected ? "Quitar" : "Elegir") << "</button>"
                << "</div></div>";

            if (is_ben) ben_bind.push_back(oid);
            else sac_bind.push_back(oid);
        }
    }

    SetInnerRml("cl-benefits-list", ben_rml.str().empty() ? "<div class=\"text-muted\">Sin beneficios disponibles.</div>" : ben_rml.str());
    SetInnerRml("cl-sacrifices-list", sac_rml.str().empty() ? "<div class=\"text-muted\">Sin sacrificios disponibles.</div>" : sac_rml.str());

    for (const auto& oid : ben_bind) {
        OnClick("cl-opt-" + oid, [this, oid, toggle_id](Rml::Event&) {
            m_custom_law_title = GetInputValue("cl-title");
            m_custom_law_summary = GetInputValue("cl-summary");
            if (!toggle_id(m_custom_law_benefits, oid)) {
                SetText("cl-feedback", "Puedes elegir hasta 3 beneficios.");
                return;
            }
            RefreshCustomLawScreen();
        });
    }
    for (const auto& oid : sac_bind) {
        OnClick("cl-opt-" + oid, [this, oid, toggle_id](Rml::Event&) {
            m_custom_law_title = GetInputValue("cl-title");
            m_custom_law_summary = GetInputValue("cl-summary");
            if (!toggle_id(m_custom_law_sacrifices, oid)) {
                SetText("cl-feedback", "Puedes elegir hasta 3 sacrificios.");
                return;
            }
            RefreshCustomLawScreen();
        });
    }

    bool balanced = (ben_pts > 0 && sac_pts >= ben_pts);
    int pct = (ben_pts > 0) ? std::min(100, (sac_pts * 100) / ben_pts) : 0;
    SetText(
        "cl-balance-text",
        "Beneficios: " + std::to_string(ben_pts) + " pts · Sacrificios: " + std::to_string(sac_pts) + " pts" +
            (balanced ? " · ¡Equilibrada!" : (ben_pts > 0 ? " · Faltan " + std::to_string(std::max(0, ben_pts - sac_pts)) + " pt(s)" : ""))
    );
    if (auto* fill = El("cl-balance-fill")) {
        fill->SetProperty("width", std::to_string(pct) + "%");
        fill->SetProperty("background-color", balanced ? "#2E6F4E" : "#9B2C2C");
    }

    auto fmt_d = [](double v, const char* u, int p = 1) -> std::string {
        return std::string(v >= 0.0 ? "+" : "") + FormatDouble(v, p) + u;
    };
    SetText(
        "cl-impact-preview",
        "PIB " + fmt_d(d_gdp, "%", 2) + " · Ing. " + fmt_d(d_rev, "%", 1) +
            " · Gasto " + fmt_d(d_exp, "%", 1) + " · Infl. " + fmt_d(d_inf, "pp", 2) +
            " · Paro " + fmt_d(d_unemp, "pp", 2) + " · Robo " + fmt_d(d_theft, "", 0) +
            " · Hom. " + fmt_d(d_murd, "", 1) + " · Dem. " + fmt_d(d_dem, "", 1) +
            " · Aprob. " + fmt_d(d_app, "", 1) + " · Fel. " + fmt_d(d_hap, "", 1)
    );
    SetButtonClass("cl-btn-submit", "btn-green btn-sm btn-block", "btn-disabled btn-sm btn-block", balanced);
}

void AppController::RefreshLawDraftsScreen() {
    RefreshSummaryCache();

    uint32_t start_year = static_cast<uint32_t>(JsonU64(m_summary, "start_year", 2027));
    uint64_t cur_day = JsonU64(m_summary, "day", 0);
    std::string player_party_id = JsonString(m_summary, "player_party_id");

    // Carga miembros del partido para puestos de comisión y ponente.
    nlohmann::json members = nlohmann::json::array();
    if (m_engine && !player_party_id.empty()) {
        std::string raw_m = TakeRustString(pulso_get_party_members_json(m_engine, player_party_id.c_str()));
        members = ParseJsonSafe(raw_m, nlohmann::json::array());
    }
    auto fill_member_select = [&members](Rml::ElementFormControlSelect* sel, int64_t& saved_id) {
        if (!sel) return;
        sel->RemoveAll();
        if (members.is_array()) {
            for (const auto& m : members) {
                int64_t mid = JsonInt(m, "id", 0);
                if (mid <= 0) continue;
                sel->Add(EscapeXml(JsonString(m, "full_name", "Miembro")), std::to_string(mid));
            }
        }
        if (saved_id > 0) sel->SetValue(std::to_string(saved_id));
        if (sel->GetValue().empty() && sel->GetNumOptions() > 0) {
            sel->SetSelection(0);
            saved_id = std::atoll(sel->GetValue().c_str());
        }
    };
    fill_member_select(dynamic_cast<Rml::ElementFormControlSelect*>(El("ld-member-opt")), m_selected_committee_member_id);
    fill_member_select(dynamic_cast<Rml::ElementFormControlSelect*>(El("ld-presenter-opt")), m_selected_presenter_id);

    // Puestos en comisiones parlamentarias.
    std::ostringstream com_rml;
    std::vector<std::string> assign_roles;
    if (m_summary.contains("committees") && m_summary["committees"].is_array()) {
        for (const auto& c : m_summary["committees"]) {
            std::string role_id = JsonString(c, "role_id");
            std::string title = JsonString(c, "title", role_id);
            std::string holder_party = JsonString(c, "holder_party_id");
            std::string holder_name = JsonString(c, "holder_name", "Sin titular");
            bool mine = (holder_party == player_party_id);
            std::string party_lbl = holder_party;
            if (const auto* pp = FindPartyById(m_summary, holder_party)) {
                party_lbl = JsonString(*pp, "acronym", holder_party);
            }
            com_rml << "<div class=\"list-item-alt\">"
                    << "<div class=\"text-card-title\">" << EscapeXml(title) << "</div>"
                    << "<div class=\"text-sm mb-4\">Titular: " << EscapeXml(holder_name)
                    << " (" << EscapeXml(party_lbl) << ")</div>";
            if (mine) {
                com_rml << "<button id=\"ld-com-" << EscapeXml(role_id)
                        << "\" class=\"btn-blue btn-sm btn-block\">Asignar Miembro Seleccionado</button>";
                assign_roles.push_back(role_id);
            } else {
                com_rml << "<div class=\"text-muted\">Controlada por otro partido</div>";
            }
            com_rml << "</div>";
        }
    }
    SetInnerRml("ld-committees-list", com_rml.str().empty() ? "<div class=\"text-muted\">Sin comisiones registradas.</div>" : com_rml.str());
    for (const auto& rid : assign_roles) {
        OnClick("ld-com-" + rid, [this, rid](Rml::Event&) {
            if (!m_engine) return;
            std::string mv = GetSelectValue("ld-member-opt");
            int64_t mid = mv.empty() ? m_selected_committee_member_id : std::atoll(mv.c_str());
            std::string res = TakeRustString(pulso_assign_committee_holder(m_engine, rid.c_str(), mid));
            SetText("ld-status", res.rfind("ERR:", 0) == 0 ? res.substr(4) : "Titular de comisión actualizado.");
            RefreshLawDraftsScreen();
        });
    }

    // Progreso de redacciones en curso y biblioteca lista para agendar.
    std::ostringstream prog_rml;
    std::ostringstream lib_rml;
    std::vector<int64_t> sched_ids;
    std::vector<int64_t> disc_ids;
    if (m_summary.contains("law_drafts") && m_summary["law_drafts"].is_array()) {
        for (const auto& d : m_summary["law_drafts"]) {
            int64_t did = JsonInt(d, "id", 0);
            std::string st = JsonString(d, "status");
            std::string title = JsonString(d, "title", "Ley");
            std::string cat = JsonString(d, "category", "pib");
            int64_t pd = JsonInt(d, "progress_days", 0);
            int64_t td = std::max<int64_t>(1, JsonInt(d, "total_days", 1));
            int pct = static_cast<int>(std::clamp<int64_t>((pd * 100) / td, 0, 100));

            if (st == "drafting") {
                prog_rml << "<div class=\"list-item-card-white\">"
                         << "<div class=\"row mb-4\" style=\"gap: 6dp;\">"
                         << "<img class=\"cat-icon-sm\" src=\"svg://cat/" << EscapeXml(cat) << "/32\"/>"
                         << "<div class=\"text-card-title fill\">" << EscapeXml(title) << "</div></div>"
                         << "<div class=\"text-sm\">Redactor: " << EscapeXml(JsonString(d, "drafter_name", "-"))
                         << " · " << pd << "/" << td << " días (" << pct << "%)</div>"
                         << "<div class=\"progress-track\"><div class=\"progress-fill\" style=\"width: " << pct << "%;\"/></div>"
                         << "</div>";
            } else {
                std::string st_lbl = (st == "ready") ? "Lista en biblioteca"
                    : (st == "scheduled") ? "Agendada"
                    : (st == "postponed") ? "Prórroga (mañana)"
                    : (st == "in_discussion") ? "En discusión"
                    : (st == "passed") ? "Aprobada"
                    : "Rechazada";
                lib_rml << "<div class=\"list-item-card-white\">"
                        << "<div class=\"row mb-4\" style=\"gap: 6dp;\">"
                        << "<img class=\"cat-icon-sm\" src=\"svg://cat/" << EscapeXml(cat) << "/32\"/>"
                        << "<div class=\"text-card-title fill\">" << EscapeXml(title) << "</div></div>"
                        << "<div class=\"text-sm mb-4\">Estado: " << st_lbl;
                if (d.contains("scheduled_day") && d["scheduled_day"].is_number()) {
                    lib_rml << " · Día: " << EscapeXml(FormatGameDate(start_year, JsonU64(d, "scheduled_day", cur_day)));
                }
                std::string pname = JsonString(d, "presenter_name");
                if (!pname.empty()) {
                    bool has_post = d.contains("presenter_has_committee_post") &&
                                    d["presenter_has_committee_post"].is_boolean() &&
                                    d["presenter_has_committee_post"].get<bool>();
                    lib_rml << " · Ponente: " << EscapeXml(pname) << (has_post ? " [Comisión]" : "");
                }
                lib_rml << "</div>";
                if (st == "ready" || st == "scheduled" || st == "postponed") {
                    lib_rml << "<div class=\"row\" style=\"gap: 6dp;\">"
                            << "<button id=\"ld-sched-" << did << "\" class=\"btn-blue btn-sm fill\">Agendar</button>"
                            << "<button id=\"ld-disc-" << did << "\" class=\"btn-ochre btn-sm fill\">Discutir hoy</button>"
                            << "</div>";
                    sched_ids.push_back(did);
                    disc_ids.push_back(did);
                }
                lib_rml << "</div>";
            }
        }
    }
    SetInnerRml(
        "ld-progress-list",
        prog_rml.str().empty() ? "<div class=\"text-muted\">No hay leyes en redacción. Elige una en el catálogo de Leyes.</div>" : prog_rml.str()
    );
    SetInnerRml(
        "ld-library-list",
        lib_rml.str().empty() ? "<div class=\"text-muted\">Tu biblioteca aún está vacía. Espera a que termine una redacción.</div>" : lib_rml.str()
    );

    for (int64_t did : sched_ids) {
        OnClick("ld-sched-" + std::to_string(did), [this, did, cur_day](Rml::Event&) {
            if (!m_engine) return;
            int64_t ahead = std::max<int64_t>(0, std::atoll(GetInputValue("ld-days-ahead").c_str()));
            uint64_t target_day = cur_day + static_cast<uint64_t>(ahead);
            std::string pv = GetSelectValue("ld-presenter-opt");
            int64_t pid = pv.empty() ? m_selected_presenter_id : std::atoll(pv.c_str());
            std::string res = TakeRustString(
                pulso_schedule_draft_presentation(m_engine, did, static_cast<int64_t>(target_day), pid)
            );
            if (res.rfind("ERR:", 0) == 0) {
                SetText("ld-status", res.substr(4));
                RefreshLawDraftsScreen();
            } else {
                RefreshSummaryCache();
                if (m_summary.contains("active_discussion") && m_summary["active_discussion"].is_object()) {
                    m_last_discussion_active = true;
                    m_paused = true;
                    pulso_set_time_control(m_engine, true, m_speed);
                    UpdateTopBarStats();
                    NavigateTo("law_discussion", true);
                } else {
                    SetText("ld-status", "Presentación agendada correctamente.");
                    RefreshLawDraftsScreen();
                }
            }
        });
    }
    for (int64_t did : disc_ids) {
        OnClick("ld-disc-" + std::to_string(did), [this, did](Rml::Event&) {
            if (!m_engine) return;
            std::string res = TakeRustString(pulso_start_law_discussion(m_engine, did));
            if (res.rfind("ERR:", 0) == 0) {
                SetText("ld-status", res.substr(4));
            } else {
                m_last_discussion_active = true;
                m_paused = true;
                pulso_set_time_control(m_engine, true, m_speed);
                RefreshSummaryCache();
                UpdateTopBarStats();
                NavigateTo("law_discussion", true);
            }
        });
    }

    bool disc_open = m_summary.contains("active_discussion") && m_summary["active_discussion"].is_object();
    SetButtonClass("ld-btn-discussion", "btn-red btn-sm btn-nowrap", "btn-ochre btn-sm btn-nowrap", disc_open);
}

void AppController::RefreshLawDiscussionScreen() {
    RefreshSummaryCache();
    bool has_disc = m_summary.contains("active_discussion") && m_summary["active_discussion"].is_object();
    if (!has_disc) {
        SetText("dc-title", "Discusión Parlamentaria");
        SetText("dc-subtitle", "No hay ninguna ley en discusión en este momento.");
        SetText("dc-tally-text", "A favor: -- · En contra: -- · Abstención: --");
        SetText("dc-note", "Agenda una ley lista desde Redacción y Agenda para abrir el debate.");
        SetInnerRml("dc-lines-list", "<div class=\"text-muted\">Sin intervenciones activas.</div>");
        SetInnerRml("dc-parties-list", "<div class=\"text-muted\">Sin votación activa.</div>");
        SetInnerRml("dc-impacts", "<div class=\"text-muted\">-</div>");
        return;
    }

    const auto& ds = m_summary["active_discussion"];
    std::string cat = JsonString(ds, "category", "pib");
    std::string title = JsonString(ds, "title", "Proyecto de ley");
    std::string chamber = JsonString(ds, "chamber_name", "Cámara");
    std::string presenter = JsonString(ds, "presenter_name", "Ponente");
    bool has_post = ds.contains("presenter_has_committee_post") &&
                    ds["presenter_has_committee_post"].is_boolean() &&
                    ds["presenter_has_committee_post"].get<bool>();
    bool resolved = ds.contains("resolved") && ds["resolved"].is_boolean() && ds["resolved"].get<bool>();
    bool can_postpone = ds.contains("can_postpone") && ds["can_postpone"].is_boolean() && ds["can_postpone"].get<bool>();

    SetImageSrc("dc-cat-icon", "svg://cat/" + cat + "/48");
    SetText("dc-title", title);
    SetText(
        "dc-subtitle",
        chamber + " · Ponente: " + presenter + (has_post ? " [Titular de comisión]" : "")
    );
    SetText(
        "dc-tally-text",
        "A favor: " + std::to_string(JsonInt(ds, "votes_yes", 0)) +
        " · En contra: " + std::to_string(JsonInt(ds, "votes_no", 0)) +
        " · Abstención: " + std::to_string(JsonInt(ds, "votes_abstain", 0)) +
        " (Req.: " + std::to_string(JsonInt(ds, "required_votes", 0)) +
        " / " + std::to_string(JsonInt(ds, "total_seats", 0)) + ")"
    );
    SetText("dc-note", JsonString(ds, "last_note", "Sesión en curso."));

    // Diálogos leídos desde archivos .txt
    auto stance_info = [](const std::string& st) -> std::pair<const char*, const char*> {
        if (st == "approve") return { "A favor", "stance-approve" };
        if (st == "reject") return { "En contra", "stance-reject" };
        if (st == "free_vote") return { "Voto libre", "stance-free" };
        return { "Abstención", "stance-abstain" };
    };

    std::ostringstream lines_rml;
    if (ds.contains("lines") && ds["lines"].is_array()) {
        for (const auto& ln : ds["lines"]) {
            std::string col = JsonString(ln, "color_hex", "#235382");
            auto [st_lbl, st_cls] = stance_info(JsonString(ln, "stance", "abstain"));
            lines_rml << "<div class=\"debate-line\" style=\"border-left-color: " << EscapeXml(col) << ";\">"
                      << "<div class=\"text-sm mb-2\"><strong>"
                      << EscapeXml(JsonString(ln, "speaker_name", "Diputado"))
                      << "</strong> (" << EscapeXml(JsonString(ln, "party_acronym", ""))
                      << ") · <span class=\"" << st_cls << "\">" << st_lbl << "</span></div>"
                      << "<div class=\"text-body\">" << EscapeXml(JsonString(ln, "text", "")) << "</div>"
                      << "</div>";
        }
    }
    SetInnerRml("dc-lines-list", lines_rml.str());

    // Impactos reales sobre la nación.
    if (ds.contains("impacts") && ds["impacts"].is_object()) {
        const auto& imp = ds["impacts"];
        auto fd = [](double v, const char* u, int p = 1) {
            return (v >= 0.0 ? std::string("+") : std::string()) + FormatDouble(v, p) + u;
        };
        SetText(
            "dc-impacts",
            "PIB: " + fd(JsonDouble(imp, "gdp_pct_delta", 0.0), "%", 2) + "\n" +
            "Ingresos fiscales: " + fd(JsonDouble(imp, "revenue_pct_delta", 0.0), "%", 1) + "\n" +
            "Gasto público: " + fd(JsonDouble(imp, "expense_pct_delta", 0.0), "%", 1) + "\n" +
            "Inflación: " + fd(JsonDouble(imp, "inflation_delta", 0.0), " pp", 2) + "\n" +
            "Robo: " + fd(JsonDouble(imp, "theft_delta", 0.0), " /100k", 0) + "\n" +
            "Homicidios: " + fd(JsonDouble(imp, "murder_delta", 0.0), " /100k", 1) + "\n" +
            "Migración neta: " + fd(JsonDouble(imp, "immigration_delta", 0.0), "k", 0) + "\n" +
            "Democracia: " + fd(JsonDouble(imp, "democracy_delta", 0.0), " pts", 1) + "\n" +
            "Felicidad: " + fd(JsonDouble(imp, "happiness_delta", 0.0), " pts", 1)
        );
    }

    // Postura por partido con factores reales (amistad, beneficio nacional, ideología).
    std::ostringstream p_rml;
    if (ds.contains("party_stances") && ds["party_stances"].is_array()) {
        for (const auto& ps : ds["party_stances"]) {
            auto [st_lbl, st_cls] = stance_info(JsonString(ps, "stance", "abstain"));
            p_rml << "<div class=\"list-item-alt\">"
                  << "<div class=\"row\">"
                  << "<div class=\"text-card-title fill\">" << EscapeXml(JsonString(ps, "acronym", ""))
                  << " (" << JsonInt(ps, "seats", 0) << " dip.)</div>"
                  << "<div class=\"" << st_cls << " flex-shrink-0\">" << st_lbl << "</div>"
                  << "</div>"
                  << "<div class=\"text-sm\">Amistad " << FormatDouble(JsonDouble(ps, "friendliness", 0.0) * 100.0, 0)
                  << "% · Benef. nac. " << FormatDouble(JsonDouble(ps, "nation_benefit", 0.0) * 100.0, 0)
                  << "% · Afinidad " << FormatDouble(JsonDouble(ps, "party_alignment", 0.0) * 100.0, 0) << "%</div>"
                  << "<div class=\"text-muted\">" << EscapeXml(JsonString(ps, "reason", "")) << "</div>"
                  << "</div>";
        }
    }
    SetInnerRml("dc-parties-list", p_rml.str());

    SetVisible("dc-act-data", !resolved);
    SetVisible("dc-act-concession", !resolved);
    SetVisible("dc-act-nation", !resolved);
    SetVisible("dc-act-postpone", !resolved && can_postpone);
    SetVisible("dc-act-vote", !resolved);
    SetVisible("dc-btn-close", resolved);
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

        bool has_vp = m_summary.contains("country") && m_summary["country"].is_object()
            ? m_summary["country"].value("has_vice_president", true)
            : true;
        SetVisible("pr-vp-card", has_vp);
        if (has_vp) {
            if (pr.contains("vice_president") && pr["vice_president"].is_object()) {
                const auto& vp = pr["vice_president"];
                uint64_t vp_seed = JsonU64(vp, "seed", 2);
                int64_t vp_age = JsonInt(vp, "age", 44);
                std::string vp_gender = JsonString(vp, "gender", "Feminine");
                std::string vp_name = JsonString(vp, "full_name", "Vicepresidente/a");
                std::string vp_party_id = JsonString(vp, "party_id", party_id);
                std::string vp_hex = hex;
                std::string vp_party_name = party_name;
                if (const auto* vpp = FindPartyById(m_summary, vp_party_id)) {
                    vp_hex = JsonString(*vpp, "color_hex", vp_hex);
                    vp_party_name = JsonString(*vpp, "name", vp_party_name);
                }
                SetImageSrc(
                    "pr-vp-portrait",
                    "svg://portrait/" + std::to_string(vp_seed) + "/" + vp_gender + "/" +
                    std::to_string(vp_age) + "/" + UrlEncodeHash(vp_hex) + "/96"
                );
                SetText(
                    "pr-vp-info",
                    "Vicepresidencia: " + vp_name + "\n" +
                    "Partido: " + vp_party_name
                );
            } else {
                SetText("pr-vp-info", "Vicepresidencia: Vacante hasta elecciones");
            }
        }
    }

    if (m_summary.contains("indicators") && m_summary["indicators"].is_object()) {
        const auto& mc = m_summary["indicators"];
        SetText(
            "pr-macro",
            "PIB total: $" + FormatDouble(JsonDouble(mc, "gdp_billion_usd", 0.0), 1) + "B\n" +
            "PIB per cápita: $" + FormatDouble(JsonDouble(mc, "gdp_per_capita_usd", 0.0), 0) + "\n" +
            "Ingresos anuales: $" + FormatDouble(JsonDouble(mc, "annual_revenue_b", 0.0), 1) + "B\n" +
            "Gasto público: $" + FormatDouble(JsonDouble(mc, "annual_expense_b", 0.0), 1) + "B\n" +
            "Presupuesto / balance: $" + FormatDouble(JsonDouble(mc, "national_budget_b", 0.0), 1) + "B\n" +
            "Crecimiento PIB: " + FormatDouble(JsonDouble(mc, "gdp_growth", 2.0), 2) + "%\n" +
            "Inflación anual: " + FormatDouble(JsonDouble(mc, "inflation", 4.0), 2) + "%\n" +
            "Desempleo: " + FormatDouble(JsonDouble(mc, "unemployment", 4.5), 2) + "%\n" +
            "Tasa de robo: " + FormatDouble(JsonDouble(mc, "theft_rate", 0.0), 0) + " /100k\n" +
            "Tasa de homicidios: " + FormatDouble(JsonDouble(mc, "murder_rate", 0.0), 1) + " /100k\n" +
            "Migración neta: " + FormatDouble(JsonDouble(mc, "immigration_net_k", 0.0), 0) + "k/año\n" +
            "Representación democrática: " + FormatDouble(JsonDouble(mc, "democracy_index", 0.0), 1) + "/100\n" +
            "Confianza institucional: " + FormatDouble(JsonDouble(mc, "institutional_trust", 50.0), 1) + "/100\n" +
            "Índice de felicidad: " + FormatDouble(JsonDouble(mc, "happiness_index", 55.0), 1) + "/100"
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
