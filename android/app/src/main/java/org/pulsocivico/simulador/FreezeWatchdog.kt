package org.pulsocivico.simulador

import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import java.util.concurrent.atomic.AtomicBoolean
import java.util.concurrent.atomic.AtomicLong
import java.util.concurrent.atomic.AtomicReference

/*
 * Vigilante (Watchdog) de congelamientos / ANR para Pulso Cívico (minSdk = 24).
 *
 * Propósito y lógica:
 * - Supervisa en un hilo demonio liviano dos latidos reales mientras la app está en primer plano:
 *     1) El hilo principal UI (`Looper.getMainLooper()`).
 *     2) El hilo gráfico activo (`GLThread` de OpenGL ES 3.0 o `PulsoVulkanThread` de Vulkan 1.1).
 * - Si cualquiera de los dos deja de responder por más de `freezeTimeoutMs` (8 segundos por
 *   defecto tras haber renderizado el primer frame), recolecta el stack trace del hilo bloqueado,
 *   la última acción nativa (breadcrumb sin mutex) y los últimos logs, y dispara el callback para
 *   abrir `CrashReportActivity` con el reporte exacto.
 */
class FreezeWatchdog(
    private val freezeTimeoutMs: Long = 8000L,
    private val pollIntervalMs: Long = 1000L,
    private val rendererProvider: () -> String,
    private val onFreezeDetected: (title: String, details: String) -> Unit
) {

    private val mainHandler = Handler(Looper.getMainLooper())
    private val running = AtomicBoolean(false)
    private val active = AtomicBoolean(false)
    private val triggered = AtomicBoolean(false)
    private val firstFrameSeen = AtomicBoolean(false)

    private val lastMainBeat = AtomicLong(0L)
    private val lastRenderBeat = AtomicLong(0L)
    private val mainPingPending = AtomicBoolean(false)
    private val renderThreadRef = AtomicReference<Thread?>(null)

    private var watchdogThread: Thread? = null

    private val mainPingRunnable = Runnable {
        lastMainBeat.set(SystemClock.elapsedRealtime())
        mainPingPending.set(false)
    }

    fun start() {
        if (!running.compareAndSet(false, true)) return
        triggered.set(false)
        val now = SystemClock.elapsedRealtime()
        lastMainBeat.set(now)
        lastRenderBeat.set(now)
        mainPingPending.set(false)

        watchdogThread = Thread({
            while (running.get() && !triggered.get()) {
                try {
                    Thread.sleep(pollIntervalMs)
                } catch (_: InterruptedException) {
                    break
                }
                if (!running.get() || triggered.get() || !active.get()) continue

                val nowMs = SystemClock.elapsedRealtime()

                // 1. Verifica si el hilo principal UI quedó bloqueado.
                if (!mainPingPending.getAndSet(true)) {
                    mainHandler.post(mainPingRunnable)
                } else {
                    val mainStall = nowMs - lastMainBeat.get()
                    if (mainStall >= freezeTimeoutMs) {
                        triggerFreeze(
                            "Congelamiento detectado (Hilo UI bloqueado)",
                            "El hilo principal (UI) no respondió durante ${mainStall} ms.",
                            Looper.getMainLooper().thread
                        )
                        return@Thread
                    }
                }

                // 2. Verifica si el hilo gráfico (GLES3 o Vulkan 1.1) quedó congelado.
                if (firstFrameSeen.get()) {
                    val renderStall = nowMs - lastRenderBeat.get()
                    if (renderStall >= freezeTimeoutMs) {
                        triggerFreeze(
                            "Congelamiento detectado (Hilo gráfico bloqueado)",
                            "El hilo de renderizado (${rendererProvider()}) no dibujó frames durante ${renderStall} ms.",
                            renderThreadRef.get()
                        )
                        return@Thread
                    }
                }
            }
        }, "PulsoFreezeWatchdog").apply {
            isDaemon = true
            start()
        }
    }

    fun onHostResume() {
        val now = SystemClock.elapsedRealtime()
        lastMainBeat.set(now)
        lastRenderBeat.set(now)
        mainPingPending.set(false)
        active.set(true)
    }

    fun onHostPause() {
        active.set(false)
        mainHandler.removeCallbacks(mainPingRunnable)
        mainPingPending.set(false)
    }

    fun onRenderFrameBeat() {
        val now = SystemClock.elapsedRealtime()
        renderThreadRef.set(Thread.currentThread())
        lastRenderBeat.set(now)
        firstFrameSeen.set(true)
    }

    fun stop() {
        running.set(false)
        active.set(false)
        mainHandler.removeCallbacks(mainPingRunnable)
        watchdogThread?.interrupt()
        watchdogThread = null
    }

    private fun triggerFreeze(title: String, reason: String, targetThread: Thread?) {
        if (!triggered.compareAndSet(false, true)) return
        val ts = SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.US).format(Date())
        val nativeSnapshot = try {
            NativeBridge.nativeGetDiagnosticSnapshot()
        } catch (t: Throwable) {
            "(No se pudo leer snapshot nativo: ${t.message})"
        }

        val stack = if (targetThread != null) {
            val frames = try {
                targetThread.stackTrace
            } catch (_: Throwable) {
                emptyArray()
            }
            if (frames.isEmpty()) {
                "(Sin frames JVM disponibles; el bloqueo puede estar dentro de código nativo C++/Rust)"
            } else {
                frames.joinToString("\n") { "    at $it" }
            }
        } else {
            "(Referencia al hilo no disponible)"
        }

        val details = buildString {
            appendLine("Fecha: $ts")
            appendLine("Causa: $reason")
            appendLine("Renderer configurado: ${rendererProvider()}")
            if (targetThread != null) {
                appendLine("Hilo afectado: ${targetThread.name} (estado: ${targetThread.state})")
            }
            appendLine()
            appendLine("Stack trace JVM:")
            appendLine(stack)
            appendLine()
            appendLine(nativeSnapshot)
        }

        onFreezeDetected(title, details)
    }
}
