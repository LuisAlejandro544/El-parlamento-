extends Control
## Contenedor principal (shell) horizontal/landscape de Pulso Cívico.
##
## Propósito y lógica:
## - Diseñado específicamente para orientación horizontal móvil (1280×720, sensor landscape).
## - Barra superior compacta en una sola fila: logotipo de silueta de personas del partido,
##   país, fecha, apoyo, curules, fondos y controles de velocidad (Pausa / 1x / 2x / 5x).
## - Barra inferior estilizada inspirada en simuladores parlamentarios horizontales:
##   acceso a Mapa, Partido, Congreso, Leyes, Ejecutivo y Ajustes más busto del Secretario.
## - Usa `call_deferred` + `remove_child` antes de `queue_free()` al cambiar de pantalla para
##   eliminar el cierre/crash que ocurría al destruir `party_setup_screen` dentro de `pressed`.

var top_bar: PanelContainer
var bottom_bar: PanelContainer
var content_host: Control
var active_screen_node: Node = null

var logo_top: TextureRect
var sec_mini_bottom: TextureRect
var lbl_title_top: Label
var lbl_date: Label
var lbl_stats: Label
var btn_pause: Button
var btn_1x: Button
var btn_2x: Button
var btn_5x: Button
var nav_buttons: Dictionary = {}
var _pending_screen_id: String = ""

func _ready() -> void:
	_build_layout()
	NavigationManager.connect("screen_changed", Callable(self, "_on_screen_changed"))
	GameBridge.connect("state_updated", Callable(self, "_on_state_updated"))
	_apply_screen_change(NavigationManager.current_screen)

func _build_layout() -> void:
	var bg := ColorRect.new()
	bg.color = ThemePalette.BG_PAPER
	bg.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(bg)

	var root_vbox := VBoxContainer.new()
	root_vbox.set_anchors_preset(Control.PRESET_FULL_RECT)
	root_vbox.add_theme_constant_override("separation", 0)
	add_child(root_vbox)

	# Barra superior compacta en una sola línea (aprovecha el ancho horizontal)
	top_bar = PanelContainer.new()
	top_bar.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.HEADER_NAVY, ThemePalette.HEADER_NAVY, 0, 8))
	root_vbox.add_child(top_bar)

	var top_hbox := HBoxContainer.new()
	top_hbox.add_theme_constant_override("separation", 10)
	top_hbox.alignment = BoxContainer.ALIGNMENT_CENTER
	top_bar.add_child(top_hbox)

	logo_top = TextureRect.new()
	logo_top.custom_minimum_size = Vector2(36, 36)
	logo_top.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	logo_top.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	top_hbox.add_child(logo_top)

	lbl_title_top = Label.new()
	lbl_title_top.text = "Pulso Cívico"
	lbl_title_top.clip_text = true
	lbl_title_top.custom_minimum_size = Vector2(210, 0)
	lbl_title_top.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ThemePalette.style_label(lbl_title_top, 19, ThemePalette.TEXT_LIGHT)
	top_hbox.add_child(lbl_title_top)

	lbl_stats = Label.new()
	lbl_stats.text = "Apoyo --% · Curules -- · Fondos $--"
	lbl_stats.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ThemePalette.style_label(lbl_stats, 16, Color("#D5DEE7"))
	top_hbox.add_child(lbl_stats)

	lbl_date = Label.new()
	lbl_date.text = "01 Ene 2027"
	ThemePalette.style_label(lbl_date, 17, Color("#E7D8B6"))
	top_hbox.add_child(lbl_date)

	btn_pause = _make_speed_btn("||", func(): GameBridge.set_time_control(true, 1.0))
	btn_1x = _make_speed_btn("1x", func(): GameBridge.set_time_control(false, 1.0))
	btn_2x = _make_speed_btn("2x", func(): GameBridge.set_time_control(false, 2.0))
	btn_5x = _make_speed_btn("5x", func(): GameBridge.set_time_control(false, 5.0))
	top_hbox.add_child(btn_pause)
	top_hbox.add_child(btn_1x)
	top_hbox.add_child(btn_2x)
	top_hbox.add_child(btn_5x)

	# Área central amplia para la pantalla activa
	content_host = Control.new()
	content_host.size_flags_vertical = Control.SIZE_EXPAND_FILL
	content_host.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	content_host.clip_contents = true
	root_vbox.add_child(content_host)

	# Barra inferior horizontal compacta con busto del Secretario y pestañas
	bottom_bar = PanelContainer.new()
	bottom_bar.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.HEADER_NAVY, ThemePalette.HEADER_NAVY, 0, 6))
	root_vbox.add_child(bottom_bar)

	var nav_hbox := HBoxContainer.new()
	nav_hbox.add_theme_constant_override("separation", 6)
	nav_hbox.alignment = BoxContainer.ALIGNMENT_CENTER
	bottom_bar.add_child(nav_hbox)

	sec_mini_bottom = TextureRect.new()
	sec_mini_bottom.custom_minimum_size = Vector2(44, 44)
	sec_mini_bottom.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	sec_mini_bottom.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	nav_hbox.add_child(sec_mini_bottom)

	var tabs := [
		[NavigationManager.SCREEN_WORLD_MAP, "Mapa"],
		[NavigationManager.SCREEN_PARTY, "Partido"],
		[NavigationManager.SCREEN_PARLIAMENT, "Congreso"],
		[NavigationManager.SCREEN_LAWS, "Leyes"],
		[NavigationManager.SCREEN_PRESIDENCY, "Ejecutivo"],
		[NavigationManager.SCREEN_SETTINGS, "Ajustes"],
	]
	for item in tabs:
		var sid: String = item[0]
		var label: String = item[1]
		var b := Button.new()
		b.text = label
		b.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		b.custom_minimum_size = Vector2(0, 44)
		b.pressed.connect(func(): NavigationManager.go_to(sid))
		ThemePalette.style_button(b, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 17)
		nav_hbox.add_child(b)
		nav_buttons[sid] = b

func _make_speed_btn(txt: String, handler: Callable) -> Button:
	var b := Button.new()
	b.text = txt
	b.custom_minimum_size = Vector2(44, 34)
	b.pressed.connect(handler)
	ThemePalette.style_button(b, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 14)
	return b

func _on_screen_changed(screen_id: String) -> void:
	# Difiere la transición para no liberar el botón emisor mientras ejecuta su señal `pressed`.
	_pending_screen_id = screen_id
	call_deferred("_apply_screen_change", screen_id)

func _apply_screen_change(screen_id: String) -> void:
	if not _pending_screen_id.is_empty() and screen_id != _pending_screen_id:
		return

	if active_screen_node != null and is_instance_valid(active_screen_node):
		if active_screen_node.get_parent() == content_host:
			content_host.remove_child(active_screen_node)
		active_screen_node.queue_free()
		active_screen_node = null

	var path: String = NavigationManager.SCENE_PATHS.get(screen_id, "")
	if not path.is_empty():
		var packed: PackedScene = load(path)
		if packed != null:
			var inst: Node = packed.instantiate()
			if inst != null:
				active_screen_node = inst
				content_host.add_child(active_screen_node)

	var in_game: bool = NavigationManager.is_in_game_screen(screen_id)
	top_bar.visible = in_game
	bottom_bar.visible = in_game

	for sid in nav_buttons.keys():
		var b: Button = nav_buttons[sid]
		var bg := ThemePalette.ACCENT_OCHRE if sid == screen_id else ThemePalette.HEADER_NAVY_ALT
		ThemePalette.style_button(b, bg, ThemePalette.TEXT_LIGHT, 17)

	_on_state_updated(GameBridge.cached_summary)

func _on_state_updated(summary: Dictionary) -> void:
	if summary.is_empty():
		return
	var country_name := str(summary.get("country_name", ""))
	var p_name := str(summary.get("player_party_name", ""))
	var p_color := str(summary.get("player_party_color", "#235382"))
	lbl_title_top.text = "%s · %s" % [country_name, p_name]
	lbl_date.text = str(summary.get("date_label", ""))
	var sup := float(summary.get("player_support", 0.0))
	var seats := int(summary.get("player_lower_seats", 0))
	var funds := float(summary.get("player_funds", 0.0)) / 1000000.0
	var sec_name := str(summary.get("player_secretary_name", ""))
	lbl_stats.text = "Apoyo %.1f%% · Dip. %d · $%.2fM%s" % [
		sup,
		seats,
		funds,
		(" · Sec: " + sec_name) if not sec_name.is_empty() else "",
	]

	logo_top.texture = GameBridge.get_party_logo_texture(p_color, 56)

	var full := GameBridge.cached_full_state
	var pid := str(summary.get("player_party_id", ""))
	for p in full.get("parties", []):
		if str(p.get("id", "")) == pid:
			var person: Variant = p.get("secretary", null)
			if typeof(person) != TYPE_DICTIONARY or (person as Dictionary).is_empty():
				person = p.get("leader", {})
			var pdict := person as Dictionary
			sec_mini_bottom.texture = GameBridge.get_mini_person_texture(
				int(pdict.get("seed", 1)),
				str(pdict.get("gender", "Masculine")),
				int(pdict.get("age", 40)),
				p_color,
				56
			)
			break

	var paused := bool(summary.get("paused", true))
	var spd := float(summary.get("speed_multiplier", 1.0))
	ThemePalette.style_button(btn_pause, ThemePalette.ACCENT_RED if paused else ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 14)
	ThemePalette.style_button(btn_1x, ThemePalette.ACCENT_GREEN if (not paused and spd < 1.5) else ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 14)
	ThemePalette.style_button(btn_2x, ThemePalette.ACCENT_GREEN if (not paused and spd >= 1.5 and spd < 3.5) else ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 14)
	ThemePalette.style_button(btn_5x, ThemePalette.ACCENT_GREEN if (not paused and spd >= 3.5) else ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 14)
