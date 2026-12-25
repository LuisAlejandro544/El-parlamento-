extends Control
## Pantalla horizontal de Configuración Gráfica (Vulkan 1.1 / OpenGL ES 3.0) y Sistema.
##
## Propósito y lógica:
## - Columna izquierda: selector de motor gráfico (Vulkan 1.1 / OpenGL ES 3.0) y límite FPS.
## - Columna derecha: guardado/carga, recarga de scripts Lua 5.5.1 y regreso al menú de países.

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
	var m := MarginContainer.new()
	m.set_anchors_preset(Control.PRESET_FULL_RECT)
	m.add_theme_constant_override("margin_left", 18)
	m.add_theme_constant_override("margin_right", 18)
	m.add_theme_constant_override("margin_top", 14)
	m.add_theme_constant_override("margin_bottom", 14)
	add_child(m)

	var vb := VBoxContainer.new()
	vb.add_theme_constant_override("separation", 12)
	m.add_child(vb)

	var hdr := HBoxContainer.new()
	vb.add_child(hdr)
	var b_back := Button.new()
	b_back.text = "< Volver"
	b_back.pressed.connect(func(): NavigationManager.go_back())
	ThemePalette.style_button(b_back, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 16)
	hdr.add_child(b_back)

	var title := Label.new()
	title.text = "  Gráficos y Sistema (Horizontal)"
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ThemePalette.style_label(title, 24, ThemePalette.HEADER_NAVY)
	hdr.add_child(title)

	var cols := HBoxContainer.new()
	cols.size_flags_vertical = Control.SIZE_EXPAND_FILL
	cols.add_theme_constant_override("separation", 14)
	vb.add_child(cols)

	# Izquierda: gráficos
	var gfx_card := PanelContainer.new()
	gfx_card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	gfx_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 16))
	cols.add_child(gfx_card)

	var gv := VBoxContainer.new()
	gv.add_theme_constant_override("separation", 10)
	gfx_card.add_child(gv)

	var g_title := Label.new()
	g_title.text = "Motor de Renderizado"
	ThemePalette.style_label(g_title, 20, ThemePalette.HEADER_NAVY)
	gv.add_child(g_title)

	active_lbl = Label.new()
	active_lbl.text = "Activo ahora: %s" % RendererManager.get_active_renderer_label()
	ThemePalette.style_label(active_lbl, 16, ThemePalette.TEXT_MUTED)
	gv.add_child(active_lbl)

	btn_vulkan = Button.new()
	btn_vulkan.text = "Vulkan 1.1 (Mobile)\nRecomendado en Android moderno"
	btn_vulkan.pressed.connect(func():
		pending_backend = RendererManager.BACKEND_VULKAN
		_refresh_selection_visuals()
	)
	gv.add_child(btn_vulkan)

	btn_gles3 = Button.new()
	btn_gles3.text = "OpenGL ES 3.0 (Compatibility)\nMáxima compatibilidad gama baja / antigua"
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
	ThemePalette.style_label(fl, 17, ThemePalette.TEXT_PRIMARY)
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
	ThemePalette.style_button(btn_apply, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 17)
	gv.add_child(btn_apply)

	btn_restart = Button.new()
	btn_restart.text = "Reiniciar con nuevo motor"
	btn_restart.visible = false
	btn_restart.pressed.connect(func(): RendererManager.restart_with_selected_backend())
	ThemePalette.style_button(btn_restart, ThemePalette.ACCENT_OCHRE, ThemePalette.TEXT_LIGHT, 16)
	gv.add_child(btn_restart)

	# Derecha: sistema y partidas
	var sys_card := PanelContainer.new()
	sys_card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	sys_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 16))
	cols.add_child(sys_card)

	var sv := VBoxContainer.new()
	sv.add_theme_constant_override("separation", 10)
	sys_card.add_child(sv)

	var s_title := Label.new()
	s_title.text = "Partida y Scripts Lua 5.5.1"
	ThemePalette.style_label(s_title, 20, ThemePalette.HEADER_NAVY)
	sv.add_child(s_title)

	var save_row := HBoxContainer.new()
	save_row.add_theme_constant_override("separation", 8)
	sv.add_child(save_row)

	var btn_save := Button.new()
	btn_save.text = "Guardar"
	btn_save.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_save.pressed.connect(func():
		status_lbl.text = "Partida guardada correctamente." if GameBridge.save_game("autosave") else "No hay partida activa para guardar."
	)
	ThemePalette.style_button(btn_save, ThemePalette.ACCENT_BLUE, ThemePalette.TEXT_LIGHT, 17)
	save_row.add_child(btn_save)

	var btn_load := Button.new()
	btn_load.text = "Cargar"
	btn_load.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_load.pressed.connect(func():
		status_lbl.text = "Partida cargada." if GameBridge.load_game("autosave") else "Sin partida guardada."
	)
	ThemePalette.style_button(btn_load, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 17)
	save_row.add_child(btn_load)

	var btn_lua := Button.new()
	btn_lua.text = "Recargar mods Lua 5.5.1 (user://lua_scripts)"
	btn_lua.pressed.connect(func():
		var cnt := GameBridge.reload_lua_mods()
		status_lbl.text = "Scripts Lua 5.5.1 recargados desde usuario: %d" % cnt
	)
	ThemePalette.style_button(btn_lua, ThemePalette.ACCENT_PLUM, ThemePalette.TEXT_LIGHT, 16)
	sv.add_child(btn_lua)

	var btn_menu := Button.new()
	btn_menu.text = "Volver al Menú Principal"
	btn_menu.pressed.connect(func(): NavigationManager.go_to(NavigationManager.SCREEN_TITLE))
	ThemePalette.style_button(btn_menu, ThemePalette.ACCENT_RED, ThemePalette.TEXT_LIGHT, 17)
	sv.add_child(btn_menu)

	status_lbl = Label.new()
	status_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(status_lbl, 16, ThemePalette.ACCENT_BLUE)
	sv.add_child(status_lbl)

func _refresh_selection_visuals() -> void:
	var vk_sel := pending_backend == RendererManager.BACKEND_VULKAN
	ThemePalette.style_button(btn_vulkan, ThemePalette.ACCENT_BLUE if vk_sel else ThemePalette.SURFACE_ALT, ThemePalette.TEXT_LIGHT if vk_sel else ThemePalette.TEXT_PRIMARY, 16)
	ThemePalette.style_button(btn_gles3, ThemePalette.ACCENT_BLUE if not vk_sel else ThemePalette.SURFACE_ALT, ThemePalette.TEXT_LIGHT if not vk_sel else ThemePalette.TEXT_PRIMARY, 16)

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
