#ifndef LOG_MANAGER_H
#define LOG_MANAGER_H

/*
 * Gestor centralizado y thread-safe de logs para la consola interna de Pulso Cívico.
 *
 * Propósito y lógica:
 * - Almacena un buffer circular de hasta 600 entradas con marca de tiempo, nivel
 *   (DEBUG / INFO / WARN / ERROR / VULKAN), etiqueta y mensaje.
 * - Recibe eventos desde Rust (incluidos pánicos), Khronos Vulkan Validation Layers,
 *   RmlUi 6.2, C++ y Kotlin.
 * - Permite filtrar en la pantalla `console_screen.rml`, limpiar el historial y copiar
 *   el registro completo al portapapeles o adjuntarlo a la pantalla de error/crash.
 */

#include <cstdint>
#include <deque>
#include <mutex>
#include <string>
#include <vector>

enum class LogLevel : int32_t {
    Debug = 0,
    Info = 1,
    Warn = 2,
    Error = 3,
    Vulkan = 4
};

struct LogEntry {
    std::string timestamp;
    LogLevel level = LogLevel::Info;
    std::string tag;
    std::string message;
};

class LogManager {
public:
    static LogManager& Instance();

    void Log(LogLevel level, const std::string& tag, const std::string& message);
    void Clear();

    std::vector<LogEntry> Snapshot(int filter_mode = -1) const;
    std::string ExportPlainText(size_t max_entries = 250) const;
    std::string ExportPlainTextTryLock(size_t max_entries = 80) const;
    uint64_t GetVersion() const;

    static const char* LevelName(LogLevel level);
    static const char* LevelColorHex(LogLevel level);

private:
    LogManager() = default;
    static std::string NowTimestamp();

    mutable std::mutex m_mutex;
    std::deque<LogEntry> m_entries;
    uint64_t m_version = 0;
    static constexpr size_t kMaxEntries = 600;
};

#endif // LOG_MANAGER_H
