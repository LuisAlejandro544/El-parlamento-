extends Control
## Pantalla de inicio y selección de país jugable (México, Argentina, Colombia).
##
## Propósito y lógica:
## - Presenta el título del simulador con paleta institucional normal (sin neón).
## - Permite elegir uno de los 3 países latinoamericanos con sus datos reales de
##   estados/provincias, cámara baja, senado y periodo presidencial.
## - Incluye acceso directo a cargar partida guardada y a Configuración Gráfica
##   (Vulkan 1.1 / OpenGL ES 3.0).

var status_lbl: Label

func _ready() -> void:
	_build_ui()

func _build_ui() -> void:
	var scroll := ScrollContainer.new()
	scroll.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(scroll)

	var margin := MarginContainer.new()
	margin.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	margin.add_theme_constant_override("margin_left", 28)
	margin.add_theme_constant_override("margin_right", 28)
	margin.add_theme_constant_override("margin_top", 38)
	margin.add_theme_constant_override("margin_bottom", 38)
	scroll.add_child(margin)

	var vbox := VBoxContainer.new()
	vbox.add_theme_constant_override("separation", 20)
	margin.add_child(vbox)

	# Encabezado institucional
	var hero := PanelContainer.new()
	hero.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.HEADER_NAVY, ThemePalette.HEADER_NAVY, 16, 26))
	vbox.add_child(hero)

	var hero_vb := VBoxContainer.new()
	hero_vb.add_theme_constant_override("separation", 10)
	hero.add_child(hero_vb)

	var t := Label.new()
	t.text = "PULSO CÍVICO"
	ThemePalette.style_label(t, 44, ThemePalette.TEXT_LIGHT)
	hero_vb.add_child(t)

	var sub := Label.new()
	sub.text = "Simulador político y legislativo en tiempo real.\nDirige o funda un partido, organiza campañas, reforma leyes y conquista el parlamento."
	sub.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(sub, 22, Color("#D7E0E8"))
	hero_vb.add_child(sub)

	var tech := Label.new()
	tech.text = "Motor: Rust 1.101.0 · Lua 5.5.1 · Godot 4.8\nGráficos activos: %s" % RendererManager.get_active_renderer_label()
	tech.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(tech, 19, Color("#E7D8B6"))
	hero_vb.add_child(tech)

	var section_lbl := Label.new()
	section_lbl.text = "Selecciona un país jugable (Latinoamérica)"
	ThemePalette.style_label(section_lbl, 26, ThemePalette.TEXT_PRIMARY)
	vbox.add_child(section_lbl)

	var countries := [
		["MEX", "México", "República Federal · 32 entidades · 500 Diputados / 128 Senadores · Mandato 6 años", Color("#2E6F4E")],
		["ARG", "Argentina", "República Federal · 24 provincias/CABA · 257 Diputados / 72 Senadores · Mandato 4 años + balotaje", Color("#2D6A9F")],
		["COL", "Colombia", "República Unitaria · 33 deptos/Bogotá D.C. · 188 Representantes / 108 Senadores · Mandato 4 años + 2da vuelta", Color("#B76E22")],
	]

	for c in countries:
		var cid: String = c[0]
		var cname: String = c[1]
		var cdesc: String = c[2]
		var ccol: Color = c[3]
		var card := PanelContainer.new()
		card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 14, 18))
		vbox.add_child(card)

		var cv := VBoxContainer.new()
		cv.add_theme_constant_override("separation", 10)
		card.add_child(cv)

		var l_name := Label.new()
		l_name.text = cname
		ThemePalette.style_label(l_name, 30, ccol)
		cv.add_child(l_name)

		var l_desc := Label.new()
		l_desc.text = cdesc
		l_desc.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(l_desc, 20, ThemePalette.TEXT_MUTED)
		cv.add_child(l_desc)

		var btn := Button.new()
		btn.text = "Jugar en %s" % cname
		btn.pressed.connect(func(): _start_country(cid))
		ThemePalette.style_button(btn, ccol, ThemePalette.TEXT_LIGHT, 24)
		cv.add_child(btn)

	# Acciones secundarias
	var row_actions := HBoxContainer.new()
	row_actions.add_theme_constant_override("separation", 14)
	vbox.add_child(row_actions)

	var btn_load := Button.new()
	btn_load.text = "Cargar partida"
	btn_load.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_load.pressed.connect(_on_load_pressed)
	ThemePalette.style_button(btn_load, ThemePalette.ACCENT_BLUE, ThemePalette.TEXT_LIGHT, 22)
	row_actions.add_child(btn_load)

	var btn_gfx := Button.new()
	btn_gfx.text = "Gráficos (Vulkan / GLES3)"
	btn_gfx.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_gfx.pressed.connect(func(): NavigationManager.go_to(NavigationManager.SCREEN_SETTINGS))
	ThemePalette.style_button(btn_gfx, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 22)
	row_actions.add_child(btn_gfx)

	status_lbl = Label.new()
	status_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	if not GameBridge.is_ready():
		status_lbl.text = "Aviso: El núcleo nativo Rust (.so) aún no está compilado en este entorno. Usa el flujo de GitHub Actions incluido para compilar e instalar el APK."
	else:
		status_lbl.text = GameBridge.get_engine_info()
	ThemePalette.style_label(status_lbl, 19, ThemePalette.TEXT_MUTED)
	vbox.add_child(status_lbl)

func _start_country(country_id: String) -> void:
	if GameBridge.start_country(country_id):
		NavigationManager.go_to(NavigationManager.SCREEN_PARTY_SETUP)
	else:
		status_lbl.text = "No se pudo iniciar %s: verifica que la biblioteca Rust GDExtension esté compilada." % country_id

func _on_load_pressed() -> void:
	if GameBridge.load_game("autosave"):
		NavigationManager.go_to(NavigationManager.SCREEN_WORLD_MAP)
	else:
		status_lbl.text = "No existe partida guardada todavía."
