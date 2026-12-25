extends Node
## Gestor de backend gráfico: permite elegir entre Vulkan 1.1 y OpenGL ES 3.0.
##
## Propósito y lógica:
## - Guarda la preferencia del jugador en `user://graphics_settings.cfg`.
## - Escribe `user://override.cfg` con el `rendering_method` correspondiente
##   (`mobile` para Vulkan 1.1 o `gl_compatibility` para OpenGL ES 3.0).
## - En escritorio puede reiniciar automáticamente el ejecutable con
##   `OS.set_restart_on_exit()`. En Android informa al usuario que reinicie la app
##   (o aplica el cambio en el próximo arranque mediante override de configuración).

const CONFIG_PATH := "user://graphics_settings.cfg"
const OVERRIDE_PATH := "user://override.cfg"

const BACKEND_VULKAN := "vulkan_1_1"
const BACKEND_GLES3 := "gles_3_0"

var selected_backend: String = BACKEND_VULKAN
var target_fps: int = 60
var ui_scale: float = 1.0

func _ready() -> void:
	load_settings()
	Engine.max_fps = target_fps

func load_settings() -> void:
	var cfg := ConfigFile.new()
	if cfg.load(CONFIG_PATH) == OK:
		selected_backend = str(cfg.get_value("graphics", "backend", BACKEND_VULKAN))
		target_fps = int(cfg.get_value("graphics", "target_fps", 60))
		ui_scale = float(cfg.get_value("graphics", "ui_scale", 1.0))

func save_and_prepare_backend(backend_id: String, fps: int, scale_val: float) -> Dictionary:
	selected_backend = backend_id if backend_id in [BACKEND_VULKAN, BACKEND_GLES3] else BACKEND_VULKAN
	target_fps = clampi(fps, 30, 120)
	ui_scale = clampf(scale_val, 0.85, 1.20)
	Engine.max_fps = target_fps

	var cfg := ConfigFile.new()
	cfg.set_value("graphics", "backend", selected_backend)
	cfg.set_value("graphics", "target_fps", target_fps)
	cfg.set_value("graphics", "ui_scale", ui_scale)
	cfg.save(CONFIG_PATH)

	# Prepara override.cfg para que Godot aplique el renderizador elegido al reiniciar
	var ov := ConfigFile.new()
	if selected_backend == BACKEND_VULKAN:
		ov.set_value("rendering", "renderer/rendering_method", "mobile")
		ov.set_value("rendering", "renderer/rendering_method.mobile", "mobile")
		ov.set_value("rendering", "rendering_device/driver", "vulkan")
		ov.set_value("rendering", "rendering_device/driver.android", "vulkan")
	else:
		ov.set_value("rendering", "renderer/rendering_method", "gl_compatibility")
		ov.set_value("rendering", "renderer/rendering_method.mobile", "gl_compatibility")
		ov.set_value("rendering", "rendering_device/driver", "opengl3_es")
		ov.set_value("rendering", "rendering_device/driver.android", "opengl3_es")
	ov.save(OVERRIDE_PATH)

	var active := get_active_renderer_label()
	return {
		"saved_backend": selected_backend,
		"active_now": active,
		"needs_restart": _needs_restart(),
		"can_auto_restart": OS.has_feature("desktop") and not OS.has_feature("editor"),
	}

func restart_with_selected_backend() -> void:
	if OS.has_feature("desktop") and not OS.has_feature("editor"):
		var args: PackedStringArray
		if selected_backend == BACKEND_VULKAN:
			args = PackedStringArray(["--rendering-method", "mobile", "--rendering-driver", "vulkan"])
		else:
			args = PackedStringArray(["--rendering-method", "gl_compatibility", "--rendering-driver", "opengl3"])
		OS.set_restart_on_exit(true, args)
		get_tree().quit()

func get_active_renderer_label() -> String:
	var method := str(RenderingServer.get_current_rendering_method())
	var driver := str(RenderingServer.get_current_rendering_driver_name())
	if method == "gl_compatibility" or driver.contains("opengl"):
		return "OpenGL ES 3.0 (%s)" % driver
	return "Vulkan 1.1 (%s)" % driver

func _needs_restart() -> bool:
	var method := str(RenderingServer.get_current_rendering_method())
	if selected_backend == BACKEND_GLES3:
		return method != "gl_compatibility"
	return method == "gl_compatibility"
