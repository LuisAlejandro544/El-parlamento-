extends Control
## Contenedor principal (shell) de Pulso Cívico.
##
## Propósito y lógica:
## - Construye la barra superior fija (país, fecha, partido, fondos y controles de
##   velocidad en tiempo real: Pausa / 1x / 2x / 5x) y la barra inferior móvil de navegación
##   para cambiar entre Mapa, Partido, Parlamento, Leyes, Presidencia y Gráficos.
## - Carga dinámicamente solo la escena de la pantalla activa dentro de `content_host`.

var top_bar: PanelContainer
var bottom_bar: PanelContainer
var content_host: Control
var active_screen_node: Node = null

var lbl_title_top: Label
var lbl_date: Label
var lbl_stats: Label
var btn_pause: Button
var btn_1x: Button
var btn_2x: Button
var btn_5x: Button
var nav_buttons: Dictionary = {}

func _ready() -> void:
	_build_layout()
	NavigationManager.connect("screen_changed", Callable(self, "_on_screen_changed"))
	GameBridge.connect("state_updated", Callable(self, "_on_state_updated"))
	_on_screen_changed(NavigationManager.current_screen)

func _build_layout() -> void:
	var bg := ColorRect.new()
	bg.color = ThemePalette.BG_PAPER
	bg.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(bg)

	var root_vbox := VBoxContainer.new()
	root_vbox.set_anchors_preset(Control.PRESET_FULL_RECT)
	root_vbox.add_theme_constant_override("separation", 0)
	add_child(root_vbox)

	# Barra superior institucional con controles del reloj en tiempo real
	top_bar = PanelContainer.new()
	top_bar.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.HEADER_NAVY, ThemePalette.HEADER_NAVY, 0, 14))
	root_vbox.add_child(top_bar)

	var top_vbox := VBoxContainer.new()
	top_vbox.add_theme_constant_override("separation", 6)
	top_bar.add_child(top_vbox)

	var row1 := HBoxContainer.new()
	row1.add_theme_constant_override("separation", 10)
	top_vbox.add_child(row1)

	lbl_title_top = Label.new()
	lbl_title_top.text = "Pulso Cívico"
	lbl_title_top.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ThemePalette.style_label(lbl_title_top, 26, ThemePalette.TEXT_LIGHT)
	row1.add_child(lbl_title_top)

	lbl_date = Label.new()
	lbl_date.text = "01 Ene 2027"
	ThemePalette.style_label(lbl_date, 22, Color("#E7D8B6"))
	row1.add_child(lbl_date)

	var row2 := HBoxContainer.new()
	row2.add_theme_constant_override("separation", 8)
	top_vbox.add_child(row2)

	lbl_stats = Label.new()
	lbl_stats.text = "Apoyo --% | Fondos $--"
	lbl_stats.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ThemePalette.style_label(lbl_stats, 20, Color("#D5DEE7"))
	row2.add_child(lbl_stats)

	btn_pause = _make_speed_btn("||", func(): GameBridge.set_time_control(true, 1.0))
	btn_1x = _make_speed_btn("1x", func(): GameBridge.set_time_control(false, 1.0))
	btn_2x = _make_speed_btn("2x", func(): GameBridge.set_time_control(false, 2.0))
	btn_5x = _make_speed_btn("5x", func(): GameBridge.set_time_control(false, 5.0))
	row2.add_child(btn_pause)
	row2.add_child(btn_1x)
	row2.add_child(btn_2x)
	row2.add_child(btn_5x)

	# Área central de la pantalla activa
	content_host = Control.new()
	content_host.size_flags_vertical = Control.SIZE_EXPAND_FILL
	content_host.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	content_host.clip_contents = true
	root_vbox.add_child(content_host)

	# Barra de navegación inferior para pantallas separadas (ergonomía móvil)
	bottom_bar = PanelContainer.new()
	bottom_bar.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.HEADER_NAVY, ThemePalette.HEADER_NAVY, 0, 8))
	root_vbox.add_child(bottom_bar)

	var nav_hbox := HBoxContainer.new()
	nav_hbox.add_theme_constant_override("separation", 6)
	nav_hbox.alignment = BoxContainer.ALIGNMENT_CENTER
	bottom_bar.add_child(nav_hbox)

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
		b.custom_minimum_size = Vector2(0, 68)
		b.pressed.connect(func(): NavigationManager.go_to(sid))
		ThemePalette.style_button(b, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 20)
		nav_hbox.add_child(b)
		nav_buttons[sid] = b

func _make_speed_btn(txt: String, handler: Callable) -> Button:
	var b := Button.new()
	b.text = txt
	b.custom_minimum_size = Vector2(62, 46)
	b.pressed.connect(handler)
	ThemePalette.style_button(b, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 18)
	return b

func _on_screen_changed(screen_id: String) -> void:
	if active_screen_node != null:
		active_screen_node.queue_free()
		active_screen_node = null

	var path: String = NavigationManager.SCENE_PATHS.get(screen_id, "")
	if not path.is_empty():
		var packed: PackedScene = load(path)
		if packed != null:
			active_screen_node = packed.instantiate()
			content_host.add_child(active_screen_node)

	var in_game: bool = NavigationManager.is_in_game_screen(screen_id)
	top_bar.visible = in_game
	bottom_bar.visible = in_game

	for sid in nav_buttons.keys():
		var b: Button = nav_buttons[sid]
		var bg := ThemePalette.ACCENT_OCHRE if sid == screen_id else ThemePalette.HEADER_NAVY_ALT
		ThemePalette.style_button(b, bg, ThemePalette.TEXT_LIGHT, 20)

	_on_state_updated(GameBridge.cached_summary)

func _on_state_updated(summary: Dictionary) -> void:
	if summary.is_empty():
		return
	var country_name := str(summary.get("country_name", ""))
	var p_name := str(summary.get("player_party_name", ""))
	lbl_title_top.text = "%s · %s" % [country_name, p_name]
	lbl_date.text = str(summary.get("date_label", ""))
	var sup := float(summary.get("player_support", 0.0))
	var seats := int(summary.get("player_lower_seats", 0))
	var funds := float(summary.get("player_funds", 0.0)) / 1000000.0
	lbl_stats.text = "Apoyo %.1f%% · Curules %d · Fondos $%.2fM" % [sup, seats, funds]

	var paused := bool(summary.get("paused", true))
	var spd := float(summary.get("speed_multiplier", 1.0))
	ThemePalette.style_button(btn_pause, ThemePalette.ACCENT_RED if paused else ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 18)
	ThemePalette.style_button(btn_1x, ThemePalette.ACCENT_GREEN if (not paused and spd < 1.5) else ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 18)
	ThemePalette.style_button(btn_2x, ThemePalette.ACCENT_GREEN if (not paused and spd >= 1.5 and spd < 3.5) else ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 18)
	ThemePalette.style_button(btn_5x, ThemePalette.ACCENT_GREEN if (not paused and spd >= 3.5) else ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 18)
