extends Control
## Pantalla de Configuración Gráfica (Vulkan 1.1 / OpenGL ES 3.0) y Sistema.
##
## Propósito y lógica:
## - Permite al usuario elegir explícitamente qué motor de renderizado usar:
##   * Vulkan 1.1 (`mobile`) — mayor eficiencia en dispositivos modernos Android 10+.
##   * OpenGL ES 3.0 (`gl_compatibility`) — máxima compatibilidad en teléfonos antiguos.
## - Administra FPS objetivo, guardado/carga manual, recarga de scripts Lua 5.5.1
##   y botón para volver al menú de países.

var btn_vulkan: Button
var btn_gles3: Button
var fps_opt: OptionButton
var active_lbl: Label
var status_lbl: Label
var btn_restart: Button

var pending_backend: String = RendererManager.BACKEND_VULKAN

func _ready() -> void:
	pending_backend = RendererManager.selected_backend
	_build_ui()
	_refresh_selection_visuals()

func _build_ui() -> void:
	var scroll := ScrollContainer.new()
	scroll.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(scroll)

	var m := MarginContainer.new()
	m.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	m.add_theme_constant_override("margin_left", 24)
	m.add_theme_constant_override("margin_right", 24)
	m.add_theme_constant_override("margin_top", 24)
	m.add_theme_constant_override("margin_bottom", 30)
	scroll.add_child(m)

	var vb := VBoxContainer.new()
	vb.add_theme_constant_override("separation", 16)
	m.add_child(vb)

	var hdr := HBoxContainer.new()
	vb.add_child(hdr)
	var b_back := Button.new()
	b_back.text = "< Volver"
	b_back.pressed.connect(func(): NavigationManager.go_back())
	ThemePalette.style_button(b_back, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 20)
	hdr.add_child(b_back)

	var title := Label.new()
	title.text = "  Gráficos y Sistema"
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ThemePalette.style_label(title, 28, ThemePalette.HEADER_NAVY)
	hdr.add_child(title)

	# Selector de backend Vulkan 1.1 / OpenGL ES 3.0
	var gfx_card := PanelContainer.new()
	gfx_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 14, 18))
	vb.add_child(gfx_card)

	var gv := VBoxContainer.new()
	gv.add_theme_constant_override("separation", 12)
	gfx_card.add_child(gv)

	var g_title := Label.new()
	g_title.text = "Motor de Renderizado"
	ThemePalette.style_label(g_title, 24, ThemePalette.HEADER_NAVY)
	gv.add_child(g_title)

	active_lbl = Label.new()
	active_lbl.text = "Activo ahora: %s" % RendererManager.get_active_renderer_label()
	ThemePalette.style_label(active_lbl, 20, ThemePalette.TEXT_MUTED)
	gv.add_child(active_lbl)

	btn_vulkan = Button.new()
	btn_vulkan.text = "Vulkan 1.1 (Mobile)\nRecomendado para Android moderno"
	btn_vulkan.pressed.connect(func():
		pending_backend = RendererManager.BACKEND_VULKAN
		_refresh_selection_visuals()
	)
	gv.add_child(btn_vulkan)

	btn_gles3 = Button.new()
	btn_gles3.text = "OpenGL ES 3.0 (Compatibility)\nMáxima compatibilidad en gama baja / antigua"
	btn_gles3.pressed.connect(func():
		pending_backend = RendererManager.BACKEND_GLES3
		_refresh_selection_visuals()
	)
	gv.add_child(btn_gles3)

	var fps_row := HBoxContainer.new()
	gv.add_child(fps_row)
	var fl := Label.new()
	fl.text = "Límite FPS: "
	fl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ThemePalette.style_label(fl, 21, ThemePalette.TEXT_PRIMARY)
	fps_row.add_child(fl)

	fps_opt = OptionButton.new()
	fps_opt.add_item("30 FPS (Ahorro batería)", 30)
	fps_opt.add_item("60 FPS (Equilibrado)", 60)
	fps_opt.add_item("120 FPS (Fluidez máxima)", 120)
	fps_opt.select(1 if RendererManager.target_fps == 60 else (0 if RendererManager.target_fps == 30 else 2))
	fps_row.add_child(fps_opt)

	var btn_apply := Button.new()
	btn_apply.text = "Guardar Preferencia Gráfica"
	btn_apply.pressed.connect(_on_apply_graphics)
	ThemePalette.style_button(btn_apply, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 22)
	gv.add_child(btn_apply)

	btn_restart = Button.new()
	btn_restart.text = "Reiniciar ahora con el nuevo motor"
	btn_restart.visible = false
	btn_restart.pressed.connect(func(): RendererManager.restart_with_selected_backend())
	ThemePalette.style_button(btn_restart, ThemePalette.ACCENT_OCHRE, ThemePalette.TEXT_LIGHT, 21)
	gv.add_child(btn_restart)

	# Partida y scripts Lua 5.5.1
	var sys_card := PanelContainer.new()
	sys_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 14, 18))
	vb.add_child(sys_card)

	var sv := VBoxContainer.new()
	sv.add_theme_constant_override("separation", 10)
	sys_card.add_child(sv)

	var s_title := Label.new()
	s_title.text = "Partida y Scripts Lua 5.5.1"
	ThemePalette.style_label(s_title, 24, ThemePalette.HEADER_NAVY)
	sv.add_child(s_title)

	var save_row := HBoxContainer.new()
	save_row.add_theme_constant_override("separation", 10)
	sv.add_child(save_row)

	var btn_save := Button.new()
	btn_save.text = "Guardar"
	btn_save.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_save.pressed.connect(func():
		status_lbl.text = "Partida guardada correctamente." if GameBridge.save_game("autosave") else "No hay partida activa para guardar."
	)
	ThemePalette.style_button(btn_save, ThemePalette.ACCENT_BLUE, ThemePalette.TEXT_LIGHT, 20)
	save_row.add_child(btn_save)

	var btn_load := Button.new()
	btn_load.text = "Cargar"
	btn_load.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_load.pressed.connect(func():
		status_lbl.text = "Partida cargada." if GameBridge.load_game("autosave") else "Sin partida guardada."
	)
	ThemePalette.style_button(btn_load, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 20)
	save_row.add_child(btn_load)

	var btn_lua := Button.new()
	btn_lua.text = "Recargar mods Lua 5.5.1 (user://lua_scripts)"
	btn_lua.pressed.connect(func():
		var cnt := GameBridge.reload_lua_mods()
		status_lbl.text = "Scripts Lua 5.5.1 recargados desde usuario: %d" % cnt
	)
	ThemePalette.style_button(btn_lua, ThemePalette.ACCENT_PLUM, ThemePalette.TEXT_LIGHT, 20)
	sv.add_child(btn_lua)

	var btn_menu := Button.new()
	btn_menu.text = "Cambiar País / Menú Principal"
	btn_menu.pressed.connect(func(): NavigationManager.go_to(NavigationManager.SCREEN_TITLE))
	ThemePalette.style_button(btn_menu, ThemePalette.ACCENT_RED, ThemePalette.TEXT_LIGHT, 20)
	sv.add_child(btn_menu)

	status_lbl = Label.new()
	status_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(status_lbl, 20, ThemePalette.ACCENT_BLUE)
	vb.add_child(status_lbl)

func _refresh_selection_visuals() -> void:
	var vk_sel := pending_backend == RendererManager.BACKEND_VULKAN
	ThemePalette.style_button(btn_vulkan, ThemePalette.ACCENT_BLUE if vk_sel else ThemePalette.SURFACE_ALT, ThemePalette.TEXT_LIGHT if vk_sel else ThemePalette.TEXT_PRIMARY, 21)
	ThemePalette.style_button(btn_gles3, ThemePalette.ACCENT_BLUE if not vk_sel else ThemePalette.SURFACE_ALT, ThemePalette.TEXT_LIGHT if not vk_sel else ThemePalette.TEXT_PRIMARY, 21)

func _on_apply_graphics() -> void:
	var fps_val := fps_opt.get_selected_id()
	if fps_val <= 0:
		fps_val = 60
	var info := RendererManager.save_and_prepare_backend(pending_backend, fps_val, 1.0)
	if bool(info.get("needs_restart", false)):
		if bool(info.get("can_auto_restart", false)):
			status_lbl.text = "Preferencia guardada. Pulsa reiniciar para cambiar el backend gráfico."
			btn_restart.visible = true
		else:
			status_lbl.text = "Preferencia guardada en user://override.cfg. Cierra y vuelve a abrir el APK para aplicar el nuevo renderizador."
			btn_restart.visible = false
	else:
		status_lbl.text = "Configuración aplicada (%s · %d FPS)." % [str(info.get("active_now", "")), fps_val]
		btn_restart.visible = false
