/*
 * Implementación del gestor thread-safe de logs de Pulso Cívico.
 *
 * Propósito y lógica:
 * - Refleja cada entrada tanto en Android logcat como en el buffer circular en memoria
 *   para mostrarla dentro de la Consola de Logs y adjuntarla al reporte de errores.
 */

#include "log_manager.h"

#include <android/log.h>

#include <cstdio>
#include <ctime>
#include <sstream>

LogManager& LogManager::Instance() {
    static LogManager s_instance;
    return s_instance;
}

std::string LogManager::NowTimestamp() {
    std::time_t t = std::time(nullptr);
    struct tm tmv {};
    localtime_r(&t, &tmv);
    char buf[16];
    std::snprintf(buf, sizeof(buf), "%02d:%02d:%02d", tmv.tm_hour, tmv.tm_min, tmv.tm_sec);
    return std::string(buf);
}

const char* LogManager::LevelName(LogLevel level) {
    switch (level) {
        case LogLevel::Debug: return "DEBUG";
        case LogLevel::Info: return "INFO";
        case LogLevel::Warn: return "WARN";
        case LogLevel::Error: return "ERROR";
        case LogLevel::Vulkan: return "VULKAN";
    }
    return "INFO";
}

const char* LogManager::LevelColorHex(LogLevel level) {
    switch (level) {
        case LogLevel::Debug: return "#596673";
        case LogLevel::Info: return "#235382";
        case LogLevel::Warn: return "#B76E22";
        case LogLevel::Error: return "#9B2C2C";
        case LogLevel::Vulkan: return "#633B6B";
    }
    return "#1E2730";
}

void LogManager::Log(LogLevel level, const std::string& tag, const std::string& message) {
    int android_prio = ANDROID_LOG_INFO;
    switch (level) {
        case LogLevel::Debug: android_prio = ANDROID_LOG_DEBUG; break;
        case LogLevel::Info: android_prio = ANDROID_LOG_INFO; break;
        case LogLevel::Warn: android_prio = ANDROID_LOG_WARN; break;
        case LogLevel::Error: android_prio = ANDROID_LOG_ERROR; break;
        case LogLevel::Vulkan: android_prio = ANDROID_LOG_INFO; break;
    }
    __android_log_print(android_prio, tag.c_str(), "%s", message.c_str());

    std::lock_guard<std::mutex> lock(m_mutex);
    if (m_entries.size() >= kMaxEntries) {
        m_entries.pop_front();
    }
    m_entries.push_back(LogEntry{ NowTimestamp(), level, tag, message });
    ++m_version;
}

void LogManager::Clear() {
    std::lock_guard<std::mutex> lock(m_mutex);
    m_entries.clear();
    ++m_version;
}

// filter_mode: -1 = Todos, 0 = Debug, 1 = Info, 2 = Warn, 3 = Error, 4 = Vulkan
std::vector<LogEntry> LogManager::Snapshot(int filter_mode) const {
    std::lock_guard<std::mutex> lock(m_mutex);
    std::vector<LogEntry> out;
    out.reserve(m_entries.size());
    for (const auto& e : m_entries) {
        if (filter_mode == -1 || static_cast<int>(e.level) == filter_mode) {
            out.push_back(e);
        }
    }
    return out;
}

std::string LogManager::ExportPlainText(size_t max_entries) const {
    std::lock_guard<std::mutex> lock(m_mutex);
    std::ostringstream oss;
    size_t start = m_entries.size() > max_entries ? m_entries.size() - max_entries : 0;
    for (size_t i = start; i < m_entries.size(); ++i) {
        const auto& e = m_entries[i];
        oss << "[" << e.timestamp << "] [" << LevelName(e.level) << "] [" << e.tag << "] "
            << e.message << "\n";
    }
    return oss.str();
}

std::string LogManager::ExportPlainTextTryLock(size_t max_entries) const {
    if (!m_mutex.try_lock()) {
        return "(Buffer de logs ocupado en el momento del congelamiento)";
    }
    std::ostringstream oss;
    size_t start = m_entries.size() > max_entries ? m_entries.size() - max_entries : 0;
    for (size_t i = start; i < m_entries.size(); ++i) {
        const auto& e = m_entries[i];
        oss << "[" << e.timestamp << "] [" << LevelName(e.level) << "] [" << e.tag << "] "
            << e.message << "\n";
    }
    m_mutex.unlock();
    return oss.str();
}

uint64_t LogManager::GetVersion() const {
    std::lock_guard<std::mutex> lock(m_mutex);
    return m_version;
}
