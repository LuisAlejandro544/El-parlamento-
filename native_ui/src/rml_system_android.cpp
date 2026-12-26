/*
 * Implementación de Rml::SystemInterface para Android enlazada a LogManager.
 *
 * Propósito y lógica:
 * - Provee reloj monotónico para animaciones, cursor y scroll inercial táctil de RmlUi 6.2.
 * - Redirige los logs de RmlUi tanto a logcat como a la Consola de Logs interna.
 * - Notifica a Kotlin cuando un campo de texto requiere abrir u ocultar el teclado virtual (IME).
 */

#include "rml_system_android.h"
#include "log_manager.h"

RmlSystemAndroid::RmlSystemAndroid() : m_start(std::chrono::steady_clock::now()) {}

void RmlSystemAndroid::SetKeyboardCallback(KeyboardCallback cb) {
    m_keyboard_cb = std::move(cb);
}

double RmlSystemAndroid::GetElapsedTime() {
    auto now = std::chrono::steady_clock::now();
    std::chrono::duration<double> diff = now - m_start;
    return diff.count();
}

bool RmlSystemAndroid::LogMessage(Rml::Log::Type type, const Rml::String& message) {
    LogLevel lvl = LogLevel::Info;
    switch (type) {
        case Rml::Log::LT_ERROR:
        case Rml::Log::LT_ASSERT:
            lvl = LogLevel::Error;
            break;
        case Rml::Log::LT_WARNING:
            lvl = LogLevel::Warn;
            break;
        case Rml::Log::LT_DEBUG:
            lvl = LogLevel::Debug;
            break;
        default:
            lvl = LogLevel::Info;
            break;
    }
    LogManager::Instance().Log(lvl, "RmlUi", message);
    return true;
}

void RmlSystemAndroid::ActivateKeyboard(Rml::Vector2f /*caret_position*/, float /*line_height*/) {
    if (m_keyboard_cb) {
        m_keyboard_cb(true);
    }
}

void RmlSystemAndroid::DeactivateKeyboard() {
    if (m_keyboard_cb) {
        m_keyboard_cb(false);
    }
}
