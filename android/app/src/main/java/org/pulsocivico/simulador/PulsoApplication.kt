package org.pulsocivico.simulador

import android.app.Application
import android.content.Intent
import android.os.Build
import android.os.Process
import org.json.JSONObject
import java.io.File
import java.io.PrintWriter
import java.io.StringWriter
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.system.exitProcess

/*
 * Clase Application de Pulso Cívico con captura global de excepciones JVM/Kotlin.
 *
 * Propósito y lógica:
 * - Intercepta cualquier excepción no controlada en Kotlin/Java antes de que el sistema
 *   cierre silenciosamente la aplicación.
 * - Redirige al usuario hacia `CrashReportActivity` (en el proceso separado `:crash`)
 *   con el error exacto, ABI, versión de Android, backend gráfico y stack trace listo
 *   para copiar y diagnosticar.
 */
class PulsoApplication : Application() {

    override fun onCreate() {
        super.onCreate()
        if (currentProcessName().endsWith(":crash")) return
        val previousHandler = Thread.getDefaultUncaughtExceptionHandler()

        Thread.setDefaultUncaughtExceptionHandler { thread, throwable ->
            try {
                // Evita bucles si el propio proceso :crash llegara a fallar.
                val sw = StringWriter()
                throwable.printStackTrace(PrintWriter(sw))
                val stack = sw.toString()
                val ts = SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.US).format(Date())
                val abi = Build.SUPPORTED_ABIS.joinToString(", ")
                val renderer = readConfiguredRenderer()

                val details = buildString {
                    appendLine("Fecha: $ts")
                    appendLine("Hilo: ${thread.name}")
                    appendLine("Android API: ${Build.VERSION.SDK_INT} (${Build.VERSION.RELEASE})")
                    appendLine("Dispositivo: ${Build.MANUFACTURER} ${Build.MODEL}")
                    appendLine("ABIs: $abi")
                    appendLine("Renderer configurado: $renderer")
                    appendLine()
                    appendLine("Excepción: ${throwable.javaClass.name}: ${throwable.message}")
                    appendLine()
                    appendLine("Stack trace:")
                    append(stack)
                }

                // También persiste el reporte por si el sistema mata el proceso antes del Intent.
                File(filesDir, "last_crash.log").writeText(
                    "EXCEPCIÓN NO CONTROLADA (${throwable.javaClass.simpleName})\n\n$details",
                    Charsets.UTF_8
                )

                val intent = Intent(this, CrashReportActivity::class.java).apply {
                    addFlags(
                        Intent.FLAG_ACTIVITY_NEW_TASK or
                            Intent.FLAG_ACTIVITY_CLEAR_TASK or
                            Intent.FLAG_ACTIVITY_NO_ANIMATION
                    )
                    putExtra(CrashReportActivity.EXTRA_TITLE, "Fallo inesperado: ${throwable.javaClass.simpleName}")
                    putExtra(CrashReportActivity.EXTRA_DETAILS, details)
                }
                startActivity(intent)
                Process.killProcess(Process.myPid())
                exitProcess(10)
            } catch (_: Throwable) {
                previousHandler?.uncaughtException(thread, throwable)
            }
        }
    }

    private fun currentProcessName(): String {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.P) {
            return getProcessName()
        }
        return try {
            File("/proc/self/cmdline").readText(Charsets.UTF_8).trim('\u0000', ' ', '\n')
        } catch (_: Throwable) {
            ""
        }
    }

    private fun readConfiguredRenderer(): String {
        return try {
            val prefs = File(filesDir, "graphics_settings.json")
            if (!prefs.exists()) "gles3"
            else JSONObject(prefs.readText(Charsets.UTF_8)).optString("renderer", "gles3")
        } catch (_: Throwable) {
            "desconocido"
        }
    }
}
