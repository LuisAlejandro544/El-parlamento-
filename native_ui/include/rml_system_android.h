#ifndef RML_SYSTEM_ANDROID_H
#define RML_SYSTEM_ANDROID_H

/*
 * Implementación de Rml::SystemInterface para Android.
 *
 * Propósito y lógica:
 * - Provee reloj monotónico en segundos para animaciones, cursor y scroll inercial.
 * - Redirige mensajes de diagnóstico de RmlUi a Android logcat.
 * - Notifica a Kotlin vía callback cuando un campo `<input>` gana o pierde el foco
 *   para abrir/ocultar automáticamente el teclado virtual (IME).
 */

#include <RmlUi/Core/SystemInterface.h>
#include <chrono>
#include <functional>

class RmlSystemAndroid : public Rml::SystemInterface {
public:
    using KeyboardCallback = std::function<void(bool visible)>;

    RmlSystemAndroid();
    void SetKeyboardCallback(KeyboardCallback cb);

    double GetElapsedTime() override;
    bool LogMessage(Rml::Log::Type type, const Rml::String& message) override;
    void ActivateKeyboard(Rml::Vector2f caret_position, float line_height) override;
    void DeactivateKeyboard() override;

private:
    std::chrono::steady_clock::time_point m_start;
    KeyboardCallback m_keyboard_cb;
};

#endif // RML_SYSTEM_ANDROID_H
