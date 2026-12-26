/*
 * Puente JNI entre Kotlin (`org.pulsocivico.simulador.NativeBridge`) y el motor C++/RmlUi/Rust.
 *
 * Propósito y lógica:
 * - Protege el acceso entre el hilo UI y el hilo gráfico (OpenGL ES 3.0 o Vulkan 1.1)
 *   mediante una cola de eventos thread-safe.
 * - Instala `CrashGuard` para capturar señales fatales (`SIGSEGV`/`SIGABRT`/`SIGBUS`/`SIGFPE`).
 * - Expone callbacks hacia Kotlin para teclado IME, FPS, portapapeles, reinicio de backend
 *   gráfico y pantalla de error fatal (`CrashReportActivity`).
 */

#include "app_controller.h"
#include "crash_guard.h"
#include "log_manager.h"

#include <RmlUi/Core/Input.h>
#include <android/asset_manager_jni.h>
#include <android/native_window_jni.h>
#include <jni.h>

#include <deque>
#include <exception>
#include <functional>
#include <memory>
#include <mutex>
#include <string>

namespace {

JavaVM* g_vm = nullptr;
jclass g_bridge_global = nullptr;
jmethodID g_mid_keyboard = nullptr;
jmethodID g_mid_fps = nullptr;
jmethodID g_mid_copy = nullptr;
jmethodID g_mid_restart = nullptr;
jmethodID g_mid_fatal = nullptr;

std::mutex g_state_mutex;
std::unique_ptr<AppController> g_controller;
std::deque<std::function<void(AppController&)>> g_event_queue;
jobject g_asset_mgr_global = nullptr;
AAssetManager* g_asset_mgr = nullptr;
std::string g_files_dir;
std::string g_cache_dir;
ANativeWindow* g_vk_window = nullptr;

void EnqueueEvent(std::function<void(AppController&)> fn) {
    std::lock_guard<std::mutex> lock(g_state_mutex);
    g_event_queue.push_back(std::move(fn));
}

void DrainEvents(AppController& ctrl) {
    std::deque<std::function<void(AppController&)>> local;
    {
        std::lock_guard<std::mutex> lock(g_state_mutex);
        local.swap(g_event_queue);
    }
    for (auto& fn : local) {
        try {
            fn(ctrl);
        } catch (const std::exception& e) {
            LogManager::Instance().Log(LogLevel::Error, "JNI", std::string("Excepción procesando evento: ") + e.what());
        }
    }
}

JNIEnv* GetEnv(bool& out_attached) {
    out_attached = false;
    if (!g_vm) return nullptr;
    JNIEnv* env = nullptr;
    if (g_vm->GetEnv(reinterpret_cast<void**>(&env), JNI_VERSION_1_6) != JNI_OK) {
        if (g_vm->AttachCurrentThread(&env, nullptr) != JNI_OK) return nullptr;
        out_attached = true;
    }
    return env;
}

void CallJavaKeyboard(bool visible) {
    bool attached = false;
    JNIEnv* env = GetEnv(attached);
    if (!env || !g_bridge_global || !g_mid_keyboard) return;
    env->CallStaticVoidMethod(g_bridge_global, g_mid_keyboard, static_cast<jboolean>(visible));
    if (attached) g_vm->DetachCurrentThread();
}

void CallJavaFps(int fps) {
    bool attached = false;
    JNIEnv* env = GetEnv(attached);
    if (!env || !g_bridge_global || !g_mid_fps) return;
    env->CallStaticVoidMethod(g_bridge_global, g_mid_fps, static_cast<jint>(fps));
    if (attached) g_vm->DetachCurrentThread();
}

void CallJavaCopyText(const std::string& text) {
    bool attached = false;
    JNIEnv* env = GetEnv(attached);
    if (!env || !g_bridge_global || !g_mid_copy) return;
    jstring js = env->NewStringUTF(text.c_str());
    env->CallStaticVoidMethod(g_bridge_global, g_mid_copy, js);
    env->DeleteLocalRef(js);
    if (attached) g_vm->DetachCurrentThread();
}

void CallJavaRestart() {
    bool attached = false;
    JNIEnv* env = GetEnv(attached);
    if (!env || !g_bridge_global || !g_mid_restart) return;
    env->CallStaticVoidMethod(g_bridge_global, g_mid_restart);
    if (attached) g_vm->DetachCurrentThread();
}

void CallJavaFatalError(const std::string& title, const std::string& details) {
    bool attached = false;
    JNIEnv* env = GetEnv(attached);
    if (!env || !g_bridge_global || !g_mid_fatal) return;
    jstring jt = env->NewStringUTF(title.c_str());
    jstring jd = env->NewStringUTF(details.c_str());
    env->CallStaticVoidMethod(g_bridge_global, g_mid_fatal, jt, jd);
    env->DeleteLocalRef(jt);
    env->DeleteLocalRef(jd);
    if (attached) g_vm->DetachCurrentThread();
}

std::string JStringToUtf8(JNIEnv* env, jstring js) {
    if (!js) return {};
    const char* chars = env->GetStringUTFChars(js, nullptr);
    if (!chars) return {};
    std::string out(chars);
    env->ReleaseStringUTFChars(js, chars);
    return out;
}

} // namespace

extern "C" JNIEXPORT jint JNICALL JNI_OnLoad(JavaVM* vm, void* /*reserved*/) {
    g_vm = vm;
    return JNI_VERSION_1_6;
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeInit(
    JNIEnv* env,
    jclass clazz,
    jobject asset_manager,
    jstring files_dir,
    jstring cache_dir
) {
    std::lock_guard<std::mutex> lock(g_state_mutex);

    if (!g_bridge_global) {
        g_bridge_global = static_cast<jclass>(env->NewGlobalRef(clazz));
        g_mid_keyboard = env->GetStaticMethodID(clazz, "onKeyboardVisibilityChanged", "(Z)V");
        g_mid_fps = env->GetStaticMethodID(clazz, "onFpsLimitChanged", "(I)V");
        g_mid_copy = env->GetStaticMethodID(clazz, "onCopyTextRequested", "(Ljava/lang/String;)V");
        g_mid_restart = env->GetStaticMethodID(clazz, "onRendererRestartRequested", "()V");
        g_mid_fatal = env->GetStaticMethodID(clazz, "onFatalError", "(Ljava/lang/String;Ljava/lang/String;)V");
    }

    if (g_asset_mgr_global) {
        env->DeleteGlobalRef(g_asset_mgr_global);
        g_asset_mgr_global = nullptr;
    }
    if (asset_manager) {
        g_asset_mgr_global = env->NewGlobalRef(asset_manager);
        g_asset_mgr = AAssetManager_fromJava(env, g_asset_mgr_global);
    }

    g_files_dir = JStringToUtf8(env, files_dir);
    g_cache_dir = JStringToUtf8(env, cache_dir);
    CrashGuard::Install(g_files_dir);

    if (!g_controller) {
        g_controller = std::make_unique<AppController>();
        g_controller->SetKeyboardCallback(CallJavaKeyboard);
        g_controller->SetFpsLimitCallback(CallJavaFps);
        g_controller->SetCopyTextCallback(CallJavaCopyText);
        g_controller->SetRestartCallback(CallJavaRestart);
        g_controller->SetFatalErrorCallback(CallJavaFatalError);
    }
    g_controller->InitEngine(g_asset_mgr, g_files_dir, g_cache_dir);
}

extern "C" JNIEXPORT jstring JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeGetPreferredRenderer(JNIEnv* env, jclass /*clazz*/) {
    std::string val = g_controller ? g_controller->GetPreferredRenderer() : "gles3";
    return env->NewStringUTF(val.c_str());
}

extern "C" JNIEXPORT jboolean JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeIsVulkanValidationEnabled(JNIEnv* /*env*/, jclass /*clazz*/) {
    return static_cast<jboolean>(g_controller ? g_controller->IsVulkanValidationEnabled() : true);
}

extern "C" JNIEXPORT jstring JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeConsumeLastCrash(JNIEnv* env, jclass /*clazz*/) {
    if (g_files_dir.empty()) return env->NewStringUTF("");
    std::string report = CrashGuard::ConsumeLastCrashReport(g_files_dir);
    return env->NewStringUTF(report.c_str());
}

// Instantánea sin bloquear `g_state_mutex` para que `FreezeWatchdog` pueda leerla ante un deadlock.
extern "C" JNIEXPORT jstring JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeGetDiagnosticSnapshot(JNIEnv* env, jclass /*clazz*/) {
    std::string out = "Última acción nativa: " + CrashGuard::GetBreadcrumb() +
                      "\n\n--- Últimos registros ---\n" +
                      LogManager::Instance().ExportPlainTextTryLock(80);
    return env->NewStringUTF(out.c_str());
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeLog(
    JNIEnv* env,
    jclass /*clazz*/,
    jint level,
    jstring tag,
    jstring message
) {
    LogLevel lvl = LogLevel::Info;
    if (level == 0) lvl = LogLevel::Debug;
    else if (level == 2) lvl = LogLevel::Warn;
    else if (level == 3) lvl = LogLevel::Error;
    else if (level == 4) lvl = LogLevel::Vulkan;
    LogManager::Instance().Log(lvl, JStringToUtf8(env, tag), JStringToUtf8(env, message));
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeSurfaceCreated(JNIEnv* /*env*/, jclass /*clazz*/, jint width, jint height) {
    if (!g_controller) return;
    try {
        g_controller->InitGL(static_cast<int>(width), static_cast<int>(height));
    } catch (const std::exception& e) {
        std::string details = std::string("Excepción C++ en InitGL: ") + e.what() + "\n\n" + LogManager::Instance().ExportPlainText(120);
        CallJavaFatalError("Error inicializando OpenGL ES 3.0", details);
    }
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeSurfaceChanged(JNIEnv* /*env*/, jclass /*clazz*/, jint width, jint height) {
    if (g_controller) {
        g_controller->Resize(static_cast<int>(width), static_cast<int>(height));
    }
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeRenderFrame(JNIEnv* /*env*/, jclass /*clazz*/, jfloat delta_sec) {
    if (!g_controller) return;
    DrainEvents(*g_controller);
    try {
        g_controller->RenderFrame(static_cast<float>(delta_sec));
    } catch (const std::exception& e) {
        std::string details = std::string("Excepción C++ en RenderFrame (GLES3): ") + e.what() + "\n\n" + LogManager::Instance().ExportPlainText(120);
        CallJavaFatalError("Error de renderizado OpenGL ES 3.0", details);
    }
}

extern "C" JNIEXPORT jboolean JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeInitVulkan(
    JNIEnv* env,
    jclass /*clazz*/,
    jobject surface,
    jint width,
    jint height
) {
    if (!g_controller || !surface) return JNI_FALSE;
    if (g_vk_window) {
        ANativeWindow_release(g_vk_window);
        g_vk_window = nullptr;
    }
    g_vk_window = ANativeWindow_fromSurface(env, surface);
    if (!g_vk_window) return JNI_FALSE;
    try {
        return static_cast<jboolean>(g_controller->InitVulkan(g_vk_window, static_cast<int>(width), static_cast<int>(height)));
    } catch (const std::exception& e) {
        std::string details = std::string("Excepción C++ en InitVulkan: ") + e.what() + "\n\n" + LogManager::Instance().ExportPlainText(120);
        CallJavaFatalError("Error inicializando Vulkan 1.1", details);
        return JNI_FALSE;
    }
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeResizeVulkan(JNIEnv* /*env*/, jclass /*clazz*/, jint width, jint height) {
    if (g_controller) {
        g_controller->ResizeVulkan(static_cast<int>(width), static_cast<int>(height));
    }
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeRenderVulkanFrame(JNIEnv* /*env*/, jclass /*clazz*/, jfloat delta_sec) {
    if (!g_controller) return;
    DrainEvents(*g_controller);
    try {
        g_controller->RenderFrameVulkan(static_cast<float>(delta_sec));
    } catch (const std::exception& e) {
        std::string details = std::string("Excepción C++ en RenderFrameVulkan: ") + e.what() + "\n\n" + LogManager::Instance().ExportPlainText(120);
        CallJavaFatalError("Error de renderizado Vulkan 1.1", details);
    }
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeDestroyVulkan(JNIEnv* /*env*/, jclass /*clazz*/) {
    if (g_controller) {
        g_controller->DestroyVulkan();
    }
    if (g_vk_window) {
        ANativeWindow_release(g_vk_window);
        g_vk_window = nullptr;
    }
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeTouchDown(JNIEnv* /*env*/, jclass /*clazz*/, jint pointer_id, jfloat x, jfloat y) {
    EnqueueEvent([pointer_id, x, y](AppController& ctrl) { ctrl.OnTouchDown(pointer_id, x, y); });
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeTouchMove(JNIEnv* /*env*/, jclass /*clazz*/, jint pointer_id, jfloat x, jfloat y) {
    EnqueueEvent([pointer_id, x, y](AppController& ctrl) { ctrl.OnTouchMove(pointer_id, x, y); });
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeTouchUp(JNIEnv* /*env*/, jclass /*clazz*/, jint pointer_id, jfloat x, jfloat y) {
    EnqueueEvent([pointer_id, x, y](AppController& ctrl) { ctrl.OnTouchUp(pointer_id, x, y); });
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativePinchZoom(JNIEnv* /*env*/, jclass /*clazz*/, jfloat scale_factor, jfloat focus_x, jfloat focus_y) {
    EnqueueEvent([scale_factor, focus_x, focus_y](AppController& ctrl) { ctrl.OnPinchZoom(scale_factor, focus_x, focus_y); });
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeTextInput(JNIEnv* env, jclass /*clazz*/, jstring utf8_text) {
    std::string text = JStringToUtf8(env, utf8_text);
    EnqueueEvent([text = std::move(text)](AppController& ctrl) { ctrl.OnTextInput(text); });
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeKeyDown(JNIEnv* /*env*/, jclass /*clazz*/, jint semantic_key, jint modifiers) {
    int rml_key = Rml::Input::KI_UNKNOWN;
    switch (semantic_key) {
        case 1: rml_key = Rml::Input::KI_BACK; break;
        case 2: rml_key = Rml::Input::KI_RETURN; break;
        case 3: rml_key = Rml::Input::KI_DELETE; break;
        case 4: rml_key = Rml::Input::KI_LEFT; break;
        case 5: rml_key = Rml::Input::KI_RIGHT; break;
        case 6: rml_key = Rml::Input::KI_UP; break;
        case 7: rml_key = Rml::Input::KI_DOWN; break;
        case 8: rml_key = Rml::Input::KI_ESCAPE; break;
        default: return;
    }
    EnqueueEvent([rml_key, modifiers](AppController& ctrl) { ctrl.OnKeyDown(rml_key, modifiers); });
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeBackPressed(JNIEnv* /*env*/, jclass /*clazz*/) {
    EnqueueEvent([](AppController& ctrl) { ctrl.OnBackPressed(); });
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeDestroyGL(JNIEnv* /*env*/, jclass /*clazz*/) {
    if (g_controller) g_controller->DestroyGL();
}

extern "C" JNIEXPORT void JNICALL
Java_org_pulsocivico_simulador_NativeBridge_nativeShutdown(JNIEnv* env, jclass /*clazz*/) {
    std::lock_guard<std::mutex> lock(g_state_mutex);
    g_event_queue.clear();
    if (g_controller) {
        g_controller->Shutdown();
        g_controller.reset();
    }
    if (g_vk_window) {
        ANativeWindow_release(g_vk_window);
        g_vk_window = nullptr;
    }
    if (g_asset_mgr_global) {
        env->DeleteGlobalRef(g_asset_mgr_global);
        g_asset_mgr_global = nullptr;
        g_asset_mgr = nullptr;
    }
}
