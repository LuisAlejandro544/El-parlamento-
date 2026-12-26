package org.pulsocivico.simulador

import android.content.res.AssetManager
import android.view.Surface

/*
 * Puente JNI entre Kotlin y las librerías nativas `libpulso_civico_core.so` (Rust)
 * y `libpulso_native_ui.so` (C++ / RmlUi 6.2 + Vulkan 1.1 + GLES 3.0).
 *
 * Propósito y lógica:
 * - Declara los métodos externos que controlan ambos motores gráficos reales
 *   (OpenGL ES 3.0 y Vulkan 1.1), logs, detección de crashes previos, entrada táctil,
 *   gestos de pellizco y teclado virtual (IME).
 * - Reenvía callbacks nativos hacia `MainActivity` sin acoplar el núcleo C++ a Android.
 */
object NativeBridge {

    init {
        System.loadLibrary("pulso_civico_core")
        System.loadLibrary("pulso_native_ui")
    }

    @Volatile
    var onKeyboardVisibilityListener: ((Boolean) -> Unit)? = null

    @Volatile
    var onFpsLimitListener: ((Int) -> Unit)? = null

    @Volatile
    var onCopyTextListener: ((String) -> Unit)? = null

    @Volatile
    var onRendererRestartListener: (() -> Unit)? = null

    @Volatile
    var onFatalErrorListener: ((String, String) -> Unit)? = null

    @JvmStatic
    fun onKeyboardVisibilityChanged(visible: Boolean) {
        onKeyboardVisibilityListener?.invoke(visible)
    }

    @JvmStatic
    fun onFpsLimitChanged(fps: Int) {
        onFpsLimitListener?.invoke(fps)
    }

    @JvmStatic
    fun onCopyTextRequested(text: String) {
        onCopyTextListener?.invoke(text)
    }

    @JvmStatic
    fun onRendererRestartRequested() {
        onRendererRestartListener?.invoke()
    }

    @JvmStatic
    fun onFatalError(title: String, details: String) {
        onFatalErrorListener?.invoke(title, details)
    }

    @JvmStatic
    external fun nativeInit(assetManager: AssetManager, filesDir: String, cacheDir: String)

    @JvmStatic
    external fun nativeGetPreferredRenderer(): String

    @JvmStatic
    external fun nativeIsVulkanValidationEnabled(): Boolean

    @JvmStatic
    external fun nativeConsumeLastCrash(): String

    @JvmStatic
    external fun nativeGetDiagnosticSnapshot(): String

    @JvmStatic
    external fun nativeLog(level: Int, tag: String, message: String)

    // Ciclo OpenGL ES 3.0
    @JvmStatic
    external fun nativeSurfaceCreated(width: Int, height: Int)

    @JvmStatic
    external fun nativeSurfaceChanged(width: Int, height: Int)

    @JvmStatic
    external fun nativeRenderFrame(deltaSec: Float)

    @JvmStatic
    external fun nativeDestroyGL()

    // Ciclo Vulkan 1.1
    @JvmStatic
    external fun nativeInitVulkan(surface: Surface, width: Int, height: Int): Boolean

    @JvmStatic
    external fun nativeResizeVulkan(width: Int, height: Int)

    @JvmStatic
    external fun nativeRenderVulkanFrame(deltaSec: Float)

    @JvmStatic
    external fun nativeDestroyVulkan()

    // Entrada táctil, gestos y teclado IME
    @JvmStatic
    external fun nativeTouchDown(pointerId: Int, x: Float, y: Float)

    @JvmStatic
    external fun nativeTouchMove(pointerId: Int, x: Float, y: Float)

    @JvmStatic
    external fun nativeTouchUp(pointerId: Int, x: Float, y: Float)

    @JvmStatic
    external fun nativePinchZoom(scaleFactor: Float, focusX: Float, focusY: Float)

    @JvmStatic
    external fun nativeTextInput(utf8Text: String)

    @JvmStatic
    external fun nativeKeyDown(rmlKeyId: Int, modifiers: Int)

    @JvmStatic
    external fun nativeBackPressed()

    @JvmStatic
    external fun nativeShutdown()
}
