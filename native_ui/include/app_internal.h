#ifndef APP_INTERNAL_H
#define APP_INTERNAL_H

/*
 * Utilidades internas compartidas entre los módulos `.cpp` de `AppController`.
 *
 * Propósito y lógica:
 * - Evita duplicar helpers de E/S en disco, parseo JSON seguro, plantillas de leyes,
 *   conversión segura de handles Vulkan 32/64 bits y puente de logs Rust -> `LogManager`.
 */

#include "log_manager.h"

#include <RmlUi/Core/Types.h>
#include <nlohmann/json.hpp>
#include <sys/stat.h>

#include <cstdint>
#include <fstream>
#include <iomanip>
#include <sstream>
#include <string>
#include <type_traits>
#include <vector>

namespace app_internal {

// Convierte handles Vulkan (puntero en 64 bits o uint64_t en 32 bits) sin error en armeabi-v7a.
template <typename T>
inline uint64_t VkHandleToU64(T handle) {
    if constexpr (std::is_pointer_v<T>) {
        return static_cast<uint64_t>(reinterpret_cast<uintptr_t>(handle));
    } else {
        return static_cast<uint64_t>(handle);
    }
}

inline std::vector<Rml::byte> ReadDiskBytes(const std::string& full_path) {
    std::ifstream ifs(full_path, std::ios::binary | std::ios::ate);
    if (!ifs.is_open()) return {};
    const std::streamsize sz = ifs.tellg();
    if (sz <= 0) return {};
    ifs.seekg(0, std::ios::beg);
    std::vector<Rml::byte> buf(static_cast<size_t>(sz));
    if (!ifs.read(reinterpret_cast<char*>(buf.data()), sz)) return {};
    return buf;
}

inline constexpr const char* kPartySwatches[7] = {
    "#2B6E5B", "#234C8A", "#9B2C2C", "#B76E22", "#5B3E7A", "#2D6A9F", "#47593F"
};

inline constexpr const char* kPlayableIds[3] = { "MEX", "ARG", "COL" };

inline constexpr double kPi = 3.14159265358979323846;

inline void RustLogBridge(int32_t level, const char* tag, const char* message) {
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

inline std::vector<BillTemplateItem> GetBillTemplates(const std::string& category) {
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

inline std::string CategoryDisplayName(const std::string& cat) {
    if (cat == "robo") return "Robo";
    if (cat == "asesinato") return "Asesinato";
    if (cat == "pib") return "PIB";
    if (cat == "inmigracion") return "Inmigración";
    if (cat == "representacion") return "Representación democrática";
    if (cat == "inflacion") return "Inflación";
    if (cat == "impuestos") return "Impuestos";
    if (cat == "justicia") return "Justicia y Anticorrupción";
    if (cat == "trabajo") return "Trabajo y Pensiones";
    if (cat == "educacion") return "Educación";
    if (cat == "salud") return "Salud";
    if (cat == "ambiente") return "Ambiente";
    if (cat == "seguridad") return "Seguridad";
    return "Economía";
}

inline std::string CountryDisplayName(const std::string& id) {
    if (id == "MEX") return "México";
    if (id == "ARG") return "Argentina";
    if (id == "COL") return "Colombia";
    return id;
}

inline std::string ScreenFilePath(const std::string& screen_id) {
    return "screens/" + screen_id + "_screen.rml";
}

inline void EnsureDir(const std::string& path) {
    if (path.empty()) return;
    mkdir(path.c_str(), 0755);
}

inline std::string ReadDiskFile(const std::string& full_path) {
    std::ifstream ifs(full_path, std::ios::binary);
    if (!ifs.is_open()) return {};
    std::ostringstream oss;
    oss << ifs.rdbuf();
    return oss.str();
}

inline bool WriteDiskFile(const std::string& full_path, const std::string& content) {
    std::ofstream ofs(full_path, std::ios::binary | std::ios::trunc);
    if (!ofs.is_open()) return false;
    ofs.write(content.data(), static_cast<std::streamsize>(content.size()));
    return ofs.good();
}

inline nlohmann::json ParseJsonSafe(const std::string& text, nlohmann::json fallback) {
    if (text.empty()) return fallback;
    auto parsed = nlohmann::json::parse(text, nullptr, false);
    if (parsed.is_discarded()) return fallback;
    return parsed;
}

inline std::string FormatDouble(double val, int decimals = 1) {
    std::ostringstream oss;
    oss << std::fixed << std::setprecision(decimals) << val;
    return oss.str();
}

// Helpers seguros de lectura JSON para evitar excepciones si un campo viene nulo o con otro tipo.
inline std::string JsonString(const nlohmann::json& obj, const char* key, const std::string& fallback = "") {
    if (!obj.is_object() || !obj.contains(key)) return fallback;
    const auto& v = obj[key];
    if (v.is_string()) return v.get<std::string>();
    if (v.is_number_integer()) return std::to_string(v.get<int64_t>());
    if (v.is_number_unsigned()) return std::to_string(v.get<uint64_t>());
    return fallback;
}

inline double JsonDouble(const nlohmann::json& obj, const char* key, double fallback = 0.0) {
    if (!obj.is_object() || !obj.contains(key)) return fallback;
    const auto& v = obj[key];
    if (v.is_number()) return v.get<double>();
    return fallback;
}

inline int64_t JsonInt(const nlohmann::json& obj, const char* key, int64_t fallback = 0) {
    if (!obj.is_object() || !obj.contains(key)) return fallback;
    const auto& v = obj[key];
    if (v.is_number_integer()) return v.get<int64_t>();
    if (v.is_number_unsigned()) return static_cast<int64_t>(v.get<uint64_t>());
    if (v.is_number_float()) return static_cast<int64_t>(v.get<double>());
    return fallback;
}

inline uint64_t JsonU64(const nlohmann::json& obj, const char* key, uint64_t fallback = 0) {
    if (!obj.is_object() || !obj.contains(key)) return fallback;
    const auto& v = obj[key];
    if (v.is_number_unsigned()) return v.get<uint64_t>();
    if (v.is_number_integer()) {
        int64_t iv = v.get<int64_t>();
        return iv >= 0 ? static_cast<uint64_t>(iv) : fallback;
    }
    return fallback;
}

// Formato de fecha idéntico a `simulation::format_date` en Rust.
inline std::string FormatGameDate(uint32_t start_year, uint64_t day) {
    static constexpr const char* kMonths[12] = {
        "Ene", "Feb", "Mar", "Abr", "May", "Jun", "Jul", "Ago", "Sep", "Oct", "Nov", "Dic"
    };
    uint32_t year = start_year + static_cast<uint32_t>(day / 365ULL);
    size_t doy = static_cast<size_t>(day % 365ULL);
    size_t month_idx = (doy / 30 < 12) ? (doy / 30) : 11;
    uint32_t dom = static_cast<uint32_t>((doy % 30) + 1);
    std::ostringstream oss;
    oss << std::setw(2) << std::setfill('0') << dom << " " << kMonths[month_idx] << " " << year;
    return oss.str();
}

inline std::string BillStageDisplayName(const std::string& stage) {
    if (stage == "Committee") return "Comisión";
    if (stage == "FloorDebate") return "Debate en pleno";
    if (stage == "RollCallVote") return "Votación nominal";
    if (stage == "PresidentialDesk") return "Despacho presidencial";
    if (stage == "Enacted") return "Promulgada";
    if (stage == "Rejected") return "Rechazada";
    if (stage == "Vetoed") return "Vetada";
    return stage;
}

inline const nlohmann::json* FindPartyById(const nlohmann::json& state, const std::string& pid) {
    if (!state.is_object() || !state.contains("parties") || !state["parties"].is_array()) return nullptr;
    for (const auto& p : state["parties"]) {
        if (JsonString(p, "id") == pid) return &p;
    }
    return nullptr;
}

inline const nlohmann::json* FindPlayerParty(const nlohmann::json& state) {
    if (!state.is_object() || !state.contains("parties") || !state["parties"].is_array()) return nullptr;
    std::string pid = JsonString(state, "player_party_id");
    if (const auto* found = FindPartyById(state, pid)) return found;
    return state["parties"].empty() ? nullptr : &state["parties"][0];
}

inline std::string IdeologyDisplayName(const nlohmann::json& catalog, const std::string& id) {
    if (id.empty()) return "";
    if (catalog.is_array()) {
        for (const auto& item : catalog) {
            if (JsonString(item, "id") == id) {
                std::string label = JsonString(item, "label");
                if (!label.empty()) return label;
            }
        }
    }
    return id;
}

inline std::string FormatPartyIdeologies(
    const nlohmann::json& catalog,
    const std::string& primary,
    const std::string& secondary
) {
    std::string p = IdeologyDisplayName(catalog, primary);
    if (p.empty()) p = "Centro Pragmático";
    if (!secondary.empty() && secondary != primary) {
        return p + " · " + IdeologyDisplayName(catalog, secondary);
    }
    return p;
}

} // namespace app_internal

#endif // APP_INTERNAL_H
