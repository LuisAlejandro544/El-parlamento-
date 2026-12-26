package org.pulsocivico.simulador

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.Intent
import android.content.res.Configuration
import android.graphics.Color
import android.graphics.Typeface
import android.os.Build
import android.os.Bundle
import android.util.TypedValue
import android.view.Gravity
import android.view.ViewGroup
import android.widget.Button
import android.widget.LinearLayout
import android.widget.ScrollView
import android.widget.TextView
import android.widget.Toast
import androidx.appcompat.app.AppCompatActivity
import org.json.JSONObject
import java.io.File

/*
 * Pantalla de diagnóstico y recuperación ante fallos (`:crash` process) para Pulso Cívico.
 *
 * Propósito y lógica:
 * - Se ejecuta en un proceso aislado (`android:process=":crash"`) para abrirse incluso si
 *   el motor gráfico (Vulkan 1.1 / OpenGL ES 3.0), Rust o RmlUi fallan de forma fatal.
 * - Muestra el error exacto seleccionable con botones de 1 toque para:
 *     1) Copiar el reporte completo al portapapeles.
 *     2) Cambiar automáticamente a OpenGL ES 3.0 en `graphics_settings.json` y reabrir.
 *     3) Reiniciar la aplicación conservando la configuración actual.
 */
class CrashReportActivity : AppCompatActivity() {

    companion object {
        const val EXTRA_TITLE = "extra_crash_title"
        const val EXTRA_DETAILS = "extra_crash_details"
    }

    override fun attachBaseContext(newBase: Context) {
        val fixedConfig = Configuration(newBase.resources.configuration)
        fixedConfig.fontScale = 1.0f
        super.attachBaseContext(newBase.createConfigurationContext(fixedConfig))
    }

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)

        val titleText = intent.getStringExtra(EXTRA_TITLE)
            ?: "Error detectado en Pulso Cívico"
        val rawDetails = intent.getStringExtra(EXTRA_DETAILS)
            ?: "No se recibieron detalles adicionales del fallo."

        val reportText = buildString {
            appendLine("=== REPORTE DE ERROR · PULSO CÍVICO ===")
            appendLine("Título: $titleText")
            appendLine("Android API: ${Build.VERSION.SDK_INT} (${Build.VERSION.RELEASE})")
            appendLine("Equipo: ${Build.MANUFACTURER} ${Build.MODEL}")
            appendLine("ABIs: ${Build.SUPPORTED_ABIS.joinToString(", ")}")
            appendLine()
            append(rawDetails)
        }

        val dp = { v: Int ->
            TypedValue.applyDimension(
                TypedValue.COMPLEX_UNIT_DIP,
                v.toFloat(),
                resources.displayMetrics
            ).toInt()
        }

        // Paleta institucional idéntica a theme.rcss (#F4F2EC, #1F3448, #9B2C2C, #235382, #2E6F4E)
        val root = LinearLayout(this).apply {
            orientation = LinearLayout.VERTICAL
            setBackgroundColor(Color.parseColor("#F4F2EC"))
            setPadding(dp(20), dp(14), dp(20), dp(14))
        }

        val header = TextView(this).apply {
            text = titleText
            setTextColor(Color.parseColor("#9B2C2C"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 20f)
            typeface = Typeface.DEFAULT_BOLD
            setPadding(0, 0, 0, dp(4))
        }
        root.addView(header)

        val subtitle = TextView(this).apply {
            text = "En lugar de cerrarse o quedarse congelada, la app capturó el error exacto. Puedes copiarlo para compartirlo o cambiar a OpenGL ES 3.0."
            setTextColor(Color.parseColor("#596673"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
            setPadding(0, 0, 0, dp(8))
        }
        root.addView(subtitle)

        val scroll = ScrollView(this).apply {
            setBackgroundColor(Color.WHITE)
            setPadding(dp(12), dp(10), dp(12), dp(10))
            layoutParams = LinearLayout.LayoutParams(
                ViewGroup.LayoutParams.MATCH_PARENT,
                0,
                1f
            )
        }

        val detailsView = TextView(this).apply {
            text = reportText
            setTextColor(Color.parseColor("#1E2730"))
            setTextSize(TypedValue.COMPLEX_UNIT_SP, 12f)
            typeface = Typeface.MONOSPACE
            setTextIsSelectable(true)
        }
        scroll.addView(detailsView)
        root.addView(scroll)

        val btnRow = LinearLayout(this).apply {
            orientation = LinearLayout.HORIZONTAL
            gravity = Gravity.CENTER_VERTICAL
            setPadding(0, dp(10), 0, 0)
        }

        fun makeBtn(label: String, bgHex: String, onClick: () -> Unit): Button {
            return Button(this).apply {
                text = label
                isAllCaps = false
                setTextColor(Color.WHITE)
                setBackgroundColor(Color.parseColor(bgHex))
                setTextSize(TypedValue.COMPLEX_UNIT_SP, 13f)
                setPadding(dp(12), dp(8), dp(12), dp(8))
                layoutParams = LinearLayout.LayoutParams(
                    0,
                    ViewGroup.LayoutParams.WRAP_CONTENT,
                    1f
                ).apply {
                    setMargins(dp(4), 0, dp(4), 0)
                }
                setOnClickListener { onClick() }
            }
        }

        btnRow.addView(makeBtn("Copiar error", "#2E6F4E") {
            val cm = getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
            cm?.setPrimaryClip(ClipData.newPlainText("PulsoCivicoError", reportText))
            Toast.makeText(this, "Error copiado al portapapeles.", Toast.LENGTH_SHORT).show()
        })

        btnRow.addView(makeBtn("Cambiar a OpenGL ES 3.0 y reabrir", "#235382") {
            forceGles3InPrefs()
            relaunchMain()
        })

        btnRow.addView(makeBtn("Reiniciar app", "#1F3448") {
            relaunchMain()
        })

        root.addView(btnRow)
        setContentView(root)
    }

    private fun forceGles3InPrefs() {
        try {
            val file = File(filesDir, "graphics_settings.json")
            val obj = if (file.exists()) {
                runCatching { JSONObject(file.readText(Charsets.UTF_8)) }.getOrDefault(JSONObject())
            } else {
                JSONObject()
            }
            obj.put("renderer", "gles3")
            if (!obj.has("fps_limit")) obj.put("fps_limit", 60)
            if (!obj.has("vulkan_validation")) obj.put("vulkan_validation", true)
            file.writeText(obj.toString(2), Charsets.UTF_8)
        } catch (_: Throwable) {
            // Ignora errores de escritura para permitir al menos reintentar el arranque.
        }
    }

    private fun relaunchMain() {
        val intent = Intent(this, MainActivity::class.java).apply {
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TASK)
        }
        startActivity(intent)
        finish()
    }
}
