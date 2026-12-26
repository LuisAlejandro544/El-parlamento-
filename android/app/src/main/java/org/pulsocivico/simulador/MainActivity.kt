package org.pulsocivico.simulador

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.opengl.GLSurfaceView
import android.os.Bundle
import android.os.Process
import android.os.SystemClock
import android.view.KeyEvent
import android.view.MotionEvent
import android.view.ScaleGestureDetector
import android.view.SurfaceHolder
import android.view.SurfaceView
import android.view.View
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.widget.Toast
import androidx.activity.OnBackPressedCallback
import androidx.appcompat.app.AppCompatActivity
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import androidx.lifecycle.lifecycleScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import java.io.File
import java.util.concurrent.atomic.AtomicBoolean
import javax.microedition.khronos.egl.EGLConfig
import javax.microedition.khronos.opengles.GL10
import kotlin.system.exitProcess

/*
 * Actividad principal horizontal de Pulso Cívico (sin Godot y sin WebView).
 *
 * Propósito y lógica:
 * - Lee la preferencia gráfica (`gles3` o `vulkan`) desde `graphics_settings.json` vía JNI:
 *     1) `gles3`: monta `GLSurfaceView` (OpenGL ES 3.0 + Rust `glow` + `RmlRenderGLES3`).
 *     2) `vulkan`: monta `SurfaceView` + hilo dedicado Vulkan 1.1 (`VulkanContext` +
 *        Khronos Validation opcional + Rust `ash 0.38` + `RmlRenderVK11`).
 * - Si existe un fallo previo (`last_crash.log`) o ocurre un error fatal en runtime,
 *   abre `CrashReportActivity` con el reporte exacto listo para copiar o volver a GLES3.
 * - Prepara carpetas de mods (`mods/lua_scripts`, `mods/ui`, `saves`) usando corrutinas
 *   en `Dispatchers.IO` para no bloquear el hilo principal ni el hilo gráfico.
 */
class MainActivity : AppCompatActivity() {

    private var glView: PulsoGlSurfaceView? = null
    private var vulkanView: PulsoVulkanSurfaceView? = null
    private var activeSurfaceView: View? = null

    @Volatile
    private var targetFps: Int = 60

    @Volatile
    private var activeRendererName: String = "gles3"
    private val fatalLaunched = AtomicBoolean(false)
    private var freezeWatchdog: FreezeWatchdog? = null

    override fun attachBaseContext(newBase: Context) {
        // Mantiene la escala de fuente del sistema fija en 1.0 para evitar colisiones con el diseño.
        val fixedConfig = Configuration(newBase.resources.configuration)
        fixedConfig.fontScale = 1.0f
        super.attachBaseContext(newBase.createConfigurationContext(fixedConfig))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        WindowCompat.setDecorFitsSystemWindows(window, false)
        hideSystemBars()

        NativeBridge.onKeyboardVisibilityListener = { visible ->
            runOnUiThread { toggleSoftKeyboard(visible) }
        }
        NativeBridge.onFpsLimitListener = { fps ->
            targetFps = fps.coerceIn(30, 120)
        }
        NativeBridge.onCopyTextListener = { text ->
            runOnUiThread {
                val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                cm?.setPrimaryClip(ClipData.newPlainText("PulsoCivicoLogs", text))
                Toast.makeText(this, "Logs copiados al portapapeles.", Toast.LENGTH_SHORT).show()
            }
        }
        NativeBridge.onRendererRestartListener = {
            runOnUiThread { recreate() }
        }
        NativeBridge.onFatalErrorListener = { title, details ->
            openCrashScreen(title, details)
        }

        // Inicializa el puente nativo y lee preferencias antes de crear la superficie gráfica.
        NativeBridge.nativeInit(assets, filesDir.absolutePath, cacheDir.absolutePath)

        // Si en la sesión anterior se capturó una señal fatal C++/Rust, muestra el reporte primero.
        val previousCrash = NativeBridge.nativeConsumeLastCrash()
        if (previousCrash.isNotBlank()) {
            openCrashScreen("Fallo detectado en la sesión anterior", previousCrash)
            return
        }

        // Prepara carpetas de partidas, mods y caché regenerable fuera del hilo principal.
        lifecycleScope.launch(Dispatchers.IO) {
            ensureUserDirectories(filesDir, cacheDir)
        }

        val renderer = NativeBridge.nativeGetPreferredRenderer()
        activeRendererName = renderer
        val watchdog = FreezeWatchdog(
            rendererProvider = { activeRendererName },
            onFreezeDetected = { title, details -> handleFreezeDetected(title, details) }
        )
        freezeWatchdog = watchdog
        watchdog.start()

        if (renderer == "vulkan") {
            NativeBridge.nativeLog(1, "MainActivity", "Arrancando superficie Vulkan 1.1...")
            val view = PulsoVulkanSurfaceView(this, { targetFps }, { watchdog.onRenderFrameBeat() })
            vulkanView = view
            activeSurfaceView = view
            setContentView(view)
        } else {
            NativeBridge.nativeLog(1, "MainActivity", "Arrancando superficie OpenGL ES 3.0...")
            val view = PulsoGlSurfaceView(this, { targetFps }, { watchdog.onRenderFrameBeat() })
            glView = view
            activeSurfaceView = view
            setContentView(view)
        }

        onBackPressedDispatcher.addCallback(this, object : OnBackPressedCallback(true) {
            override fun handleOnBackPressed() {
                NativeBridge.nativeBackPressed()
            }
        })
    }

    override fun onResume() {
        super.onResume()
        hideSystemBars()
        glView?.onResume()
        vulkanView?.onHostResume()
        freezeWatchdog?.onHostResume()
    }

    override fun onPause() {
        freezeWatchdog?.onHostPause()
        glView?.onPause()
        vulkanView?.onHostPause()
        super.onPause()
    }

    override fun onDestroy() {
        freezeWatchdog?.stop()
        freezeWatchdog = null
        vulkanView?.stopRenderThread()
        NativeBridge.onKeyboardVisibilityListener = null
        NativeBridge.onFpsLimitListener = null
        NativeBridge.onCopyTextListener = null
        NativeBridge.onRendererRestartListener = null
        NativeBridge.onFatalErrorListener = null
        if (!fatalLaunched.get() && !isChangingConfigurations) {
            NativeBridge.nativeShutdown()
        }
        super.onDestroy()
    }

    private fun handleFreezeDetected(title: String, details: String) {
        if (!fatalLaunched.compareAndSet(false, true)) return
        try {
            File(filesDir, "last_crash.log").writeText("$title\n\n$details", Charsets.UTF_8)
        } catch (_: Throwable) {
            // Continúa para mostrar igualmente la pantalla de error aislada (:crash).
        }
        val intent = Intent(this, CrashReportActivity::class.java).apply {
            addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK or
                    Intent.FLAG_ACTIVITY_CLEAR_TASK or
                    Intent.FLAG_ACTIVITY_NO_ANIMATION
            )
            putExtra(CrashReportActivity.EXTRA_TITLE, title)
            putExtra(CrashReportActivity.EXTRA_DETAILS, details)
        }
        startActivity(intent)
        Process.killProcess(Process.myPid())
        exitProcess(11)
    }

    private fun openCrashScreen(title: String, details: String) {
        if (!fatalLaunched.compareAndSet(false, true)) return
        runOnUiThread {
            val intent = Intent(this, CrashReportActivity::class.java).apply {
                addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
                putExtra(CrashReportActivity.EXTRA_TITLE, title)
                putExtra(CrashReportActivity.EXTRA_DETAILS, details)
            }
            startActivity(intent)
            finish()
        }
    }

    private fun ensureUserDirectories(filesRoot: File, cacheRoot: File) {
        listOf("saves", "mods", "mods/lua_scripts", "mods/ui").forEach { rel ->
            val dir = File(filesRoot, rel)
            if (!dir.exists()) {
                dir.mkdirs()
            }
        }
        listOf("vulkan", "gles_shaders", "map_cache").forEach { rel ->
            val dir = File(cacheRoot, rel)
            if (!dir.exists()) {
                dir.mkdirs()
            }
        }
    }

    private fun hideSystemBars() {
        val controller = WindowInsetsControllerCompat(window, window.decorView)
        controller.systemBarsBehavior =
            WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
        controller.hide(WindowInsetsCompat.Type.systemBars())
    }

    private fun toggleSoftKeyboard(show: Boolean) {
        val target = activeSurfaceView ?: return
        val imm = getSystemService(Context.INPUT_METHOD_SERVICE) as? InputMethodManager ?: return
        if (show) {
            target.requestFocus()
            imm.showSoftInput(target, InputMethodManager.SHOW_IMPLICIT)
        } else {
            imm.hideSoftInputFromWindow(target.windowToken, 0)
            hideSystemBars()
        }
    }

    override fun dispatchKeyEvent(event: KeyEvent): Boolean {
        if (event.action == KeyEvent.ACTION_DOWN) {
            when (event.keyCode) {
                KeyEvent.KEYCODE_DEL -> { NativeBridge.nativeKeyDown(1, 0); return true }
                KeyEvent.KEYCODE_ENTER, KeyEvent.KEYCODE_NUMPAD_ENTER -> { NativeBridge.nativeKeyDown(2, 0); return true }
                KeyEvent.KEYCODE_FORWARD_DEL -> { NativeBridge.nativeKeyDown(3, 0); return true }
                KeyEvent.KEYCODE_DPAD_LEFT -> { NativeBridge.nativeKeyDown(4, 0); return true }
                KeyEvent.KEYCODE_DPAD_RIGHT -> { NativeBridge.nativeKeyDown(5, 0); return true }
                KeyEvent.KEYCODE_DPAD_UP -> { NativeBridge.nativeKeyDown(6, 0); return true }
                KeyEvent.KEYCODE_DPAD_DOWN -> { NativeBridge.nativeKeyDown(7, 0); return true }
                KeyEvent.KEYCODE_ESCAPE -> { NativeBridge.nativeKeyDown(8, 0); return true }
                else -> {
                    val unicode = event.unicodeChar
                    if (unicode > 0 && unicode != '\n'.code && unicode != '\r'.code) {
                        NativeBridge.nativeTextInput(unicode.toChar().toString())
                        return true
                    }
                }
            }
        }
        return super.dispatchKeyEvent(event)
    }

    /*
     * Auxiliar compartido de entrada táctil, pellizco y teclado virtual para GLES3 y Vulkan.
     */
    private class PulsoInputHelper(private val hostView: View) {
        private val scaleDetector = ScaleGestureDetector(
            hostView.context,
            object : ScaleGestureDetector.SimpleOnScaleGestureListener() {
                override fun onScale(detector: ScaleGestureDetector): Boolean {
                    NativeBridge.nativePinchZoom(
                        detector.scaleFactor,
                        detector.focusX,
                        detector.focusY
                    )
                    return true
                }
            }
        )

        fun createInputConnection(outAttrs: EditorInfo): InputConnection {
            outAttrs.imeOptions = EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_ACTION_DONE
            outAttrs.inputType = EditorInfo.TYPE_CLASS_TEXT
            return object : BaseInputConnection(hostView, false) {
                override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
                    if (!text.isNullOrEmpty()) {
                        NativeBridge.nativeTextInput(text.toString())
                    }
                    return true
                }

                override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
                    repeat(beforeLength.coerceAtLeast(0)) {
                        NativeBridge.nativeKeyDown(1, 0)
                    }
                    return true
                }
            }
        }

        fun handleTouchEvent(event: MotionEvent): Boolean {
            scaleDetector.onTouchEvent(event)
            val action = event.actionMasked
            val idx = event.actionIndex

            when (action) {
                MotionEvent.ACTION_DOWN, MotionEvent.ACTION_POINTER_DOWN -> {
                    NativeBridge.nativeTouchDown(event.getPointerId(idx), event.getX(idx), event.getY(idx))
                }
                MotionEvent.ACTION_MOVE -> {
                    for (i in 0 until event.pointerCount) {
                        NativeBridge.nativeTouchMove(event.getPointerId(i), event.getX(i), event.getY(i))
                    }
                }
                MotionEvent.ACTION_UP, MotionEvent.ACTION_POINTER_UP, MotionEvent.ACTION_CANCEL -> {
                    NativeBridge.nativeTouchUp(event.getPointerId(idx), event.getX(idx), event.getY(idx))
                }
            }
            return true
        }
    }

    /*
     * Superficie OpenGL ES 3.0 (Rust glow + RmlRenderGLES3).
     */
    private class PulsoGlSurfaceView(
        context: Context,
        private val fpsProvider: () -> Int,
        private val frameBeat: () -> Unit
    ) : GLSurfaceView(context), GLSurfaceView.Renderer {

        private val input = PulsoInputHelper(this)
        private var lastFrameNanos: Long = 0L

        init {
            setEGLContextClientVersion(3)
            setEGLConfigChooser(8, 8, 8, 8, 24, 8)
            preserveEGLContextOnPause = true
            isFocusable = true
            isFocusableInTouchMode = true
            setRenderer(this)
            renderMode = RENDERMODE_CONTINUOUSLY
        }

        override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection =
            input.createInputConnection(outAttrs)

        override fun onTouchEvent(event: MotionEvent): Boolean =
            input.handleTouchEvent(event)

        override fun onSurfaceCreated(gl: GL10?, config: EGLConfig?) {
            lastFrameNanos = System.nanoTime()
            NativeBridge.nativeSurfaceCreated(width.coerceAtLeast(1), height.coerceAtLeast(1))
        }

        override fun onSurfaceChanged(gl: GL10?, width: Int, height: Int) {
            NativeBridge.nativeSurfaceChanged(width.coerceAtLeast(1), height.coerceAtLeast(1))
        }

        override fun onDrawFrame(gl: GL10?) {
            val now = System.nanoTime()
            val dt = ((now - lastFrameNanos).coerceAtLeast(0L) / 1_000_000_000.0).toFloat()
                .coerceIn(0.001f, 0.1f)
            lastFrameNanos = now

            NativeBridge.nativeRenderFrame(dt)
            frameBeat()

            val targetMs = (1000L / fpsProvider().coerceIn(30, 120)).coerceAtLeast(8L)
            val elapsedMs = (System.nanoTime() - now) / 1_000_000L
            val sleepMs = targetMs - elapsedMs
            if (sleepMs > 1L) {
                SystemClock.sleep(sleepMs)
            }
        }
    }

    /*
     * Superficie Vulkan 1.1 con hilo dedicado de renderizado (Rust ash 0.38 + RmlRenderVK11).
     */
    private class PulsoVulkanSurfaceView(
        context: Context,
        private val fpsProvider: () -> Int,
        private val frameBeat: () -> Unit
    ) : SurfaceView(context), SurfaceHolder.Callback {

        private val input = PulsoInputHelper(this)
        private val running = AtomicBoolean(false)
        private val paused = AtomicBoolean(false)
        private val surfaceReady = AtomicBoolean(false)
        private var renderThread: Thread? = null

        @Volatile
        private var pendingWidth: Int = 0

        @Volatile
        private var pendingHeight: Int = 0

        @Volatile
        private var needResize: Boolean = false

        init {
            isFocusable = true
            isFocusableInTouchMode = true
            holder.addCallback(this)
        }

        override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection =
            input.createInputConnection(outAttrs)

        override fun onTouchEvent(event: MotionEvent): Boolean =
            input.handleTouchEvent(event)

        fun onHostResume() {
            paused.set(false)
        }

        fun onHostPause() {
            paused.set(true)
        }

        fun stopRenderThread() {
            running.set(false)
            surfaceReady.set(false)
            val thread = renderThread
            renderThread = null
            if (thread != null) {
                try {
                    thread.join(1500)
                } catch (_: InterruptedException) {
                    Thread.currentThread().interrupt()
                }
            }
        }

        override fun surfaceCreated(holder: SurfaceHolder) {
            stopRenderThread()
            val w = width.coerceAtLeast(1)
            val h = height.coerceAtLeast(1)
            surfaceReady.set(true)
            running.set(true)

            renderThread = Thread({
                val ok = NativeBridge.nativeInitVulkan(holder.surface, w, h)
                if (!ok) {
                    running.set(false)
                    surfaceReady.set(false)
                    return@Thread
                }

                var lastFrameNanos = System.nanoTime()
                while (running.get() && surfaceReady.get()) {
                    if (paused.get()) {
                        SystemClock.sleep(32)
                        lastFrameNanos = System.nanoTime()
                        continue
                    }

                    if (needResize) {
                        val rw = pendingWidth.coerceAtLeast(1)
                        val rh = pendingHeight.coerceAtLeast(1)
                        needResize = false
                        NativeBridge.nativeResizeVulkan(rw, rh)
                    }

                    val now = System.nanoTime()
                    val dt = ((now - lastFrameNanos).coerceAtLeast(0L) / 1_000_000_000.0).toFloat()
                        .coerceIn(0.001f, 0.1f)
                    lastFrameNanos = now

                    NativeBridge.nativeRenderVulkanFrame(dt)
                    frameBeat()

                    val targetMs = (1000L / fpsProvider().coerceIn(30, 120)).coerceAtLeast(8L)
                    val elapsedMs = (System.nanoTime() - now) / 1_000_000L
                    val sleepMs = targetMs - elapsedMs
                    if (sleepMs > 1L) {
                        SystemClock.sleep(sleepMs)
                    }
                }

                NativeBridge.nativeDestroyVulkan()
            }, "PulsoVulkanThread").apply { start() }
        }

        override fun surfaceChanged(holder: SurfaceHolder, format: Int, width: Int, height: Int) {
            pendingWidth = width.coerceAtLeast(1)
            pendingHeight = height.coerceAtLeast(1)
            needResize = true
        }

        override fun surfaceDestroyed(holder: SurfaceHolder) {
            stopRenderThread()
        }
    }
}
