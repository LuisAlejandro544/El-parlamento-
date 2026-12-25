extends Control
## Pantalla para elegir un partido existente o fundar uno nuevo desde cero.
##
## Propósito y lógica:
## - Muestra la lista de partidos existentes del país seleccionado con su retrato
##   SVG procedural, apoyo inicial, escaños proyectados y postura ideológica.
## - Incluye un formulario completo para fundar un partido personalizado (nombre,
##   siglas, color normal, 5 ejes ideológicos y dirigente generado proceduralmente
##   en Rust con botón de aleatorizar rostro SVG y nombre).

var list_container: VBoxContainer
var create_panel: PanelContainer
var existing_panel: PanelContainer
var leader_preview: TextureRect
var leader_name_input: LineEdit
var party_name_input: LineEdit
var acronym_input: LineEdit
var feedback_lbl: Label

var selected_color: String = "#2B6E5B"
var current_leader_seed: int = 202701
var current_gender: String = "Masculine"
var ideo_sliders: Dictionary = {}

func _ready() -> void:
	_build_ui()
	_refresh_existing_parties()
	_randomize_leader()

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

	var top_row := HBoxContainer.new()
	vb.add_child(top_row)

	var btn_back := Button.new()
	btn_back.text = "< Países"
	btn_back.pressed.connect(func(): NavigationManager.go_to(NavigationManager.SCREEN_TITLE))
	ThemePalette.style_button(btn_back, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 20)
	top_row.add_child(btn_back)

	var title := Label.new()
	title.text = "  Elegir o Fundar Partido (%s)" % GameBridge.selected_country_id
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ThemePalette.style_label(title, 28, ThemePalette.TEXT_PRIMARY)
	top_row.add_child(title)

	# Selector de pestaña
	var tab_row := HBoxContainer.new()
	tab_row.add_theme_constant_override("separation", 10)
	vb.add_child(tab_row)

	var btn_tab_exist := Button.new()
	btn_tab_exist.text = "Partidos Existentes"
	btn_tab_exist.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ThemePalette.style_button(btn_tab_exist, ThemePalette.ACCENT_BLUE, ThemePalette.TEXT_LIGHT, 22)
	btn_tab_exist.pressed.connect(func():
		existing_panel.visible = true
		create_panel.visible = false
	)
	tab_row.add_child(btn_tab_exist)

	var btn_tab_new := Button.new()
	btn_tab_new.text = "Fundar Partido Nuevo"
	btn_tab_new.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ThemePalette.style_button(btn_tab_new, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 22)
	btn_tab_new.pressed.connect(func():
		existing_panel.visible = false
		create_panel.visible = true
	)
	tab_row.add_child(btn_tab_new)

	# Panel de partidos existentes
	existing_panel = PanelContainer.new()
	existing_panel.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.BG_PAPER, ThemePalette.BORDER_CRISP, 12, 12))
	vb.add_child(existing_panel)

	list_container = VBoxContainer.new()
	list_container.add_theme_constant_override("separation", 12)
	existing_panel.add_child(list_container)

	# Panel de creación de partido desde cero
	create_panel = PanelContainer.new()
	create_panel.visible = false
	create_panel.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 14, 18))
	vb.add_child(create_panel)

	var cv := VBoxContainer.new()
	cv.add_theme_constant_override("separation", 12)
	create_panel.add_child(cv)

	var h_preview := HBoxContainer.new()
	h_preview.add_theme_constant_override("separation", 16)
	cv.add_child(h_preview)

	leader_preview = TextureRect.new()
	leader_preview.custom_minimum_size = Vector2(128, 128)
	leader_preview.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	leader_preview.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	h_preview.add_child(leader_preview)

	var leader_vb := VBoxContainer.new()
	leader_vb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	leader_vb.add_theme_constant_override("separation", 8)
	h_preview.add_child(leader_vb)

	var lbl_l := Label.new()
	lbl_l.text = "Dirigente Fundador (SVG Procedural)"
	ThemePalette.style_label(lbl_l, 22, ThemePalette.TEXT_PRIMARY)
	leader_vb.add_child(lbl_l)

	leader_name_input = LineEdit.new()
	leader_name_input.placeholder_text = "Nombre completo del dirigente"
	leader_vb.add_child(leader_name_input)

	var btn_rand := Button.new()
	btn_rand.text = "Generar otro rostro y nombre"
	btn_rand.pressed.connect(_randomize_leader)
	ThemePalette.style_button(btn_rand, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 20)
	leader_vb.add_child(btn_rand)

	party_name_input = LineEdit.new()
	party_name_input.placeholder_text = "Nombre del partido (ej: Alianza Cívica del Sur)"
	cv.add_child(party_name_input)

	acronym_input = LineEdit.new()
	acronym_input.placeholder_text = "Siglas (2 a 6 letras, ej: ACS)"
	acronym_input.max_length = 6
	cv.add_child(acronym_input)

	var color_lbl := Label.new()
	color_lbl.text = "Color institucional del partido"
	ThemePalette.style_label(color_lbl, 21, ThemePalette.TEXT_PRIMARY)
	cv.add_child(color_lbl)

	var color_row := HBoxContainer.new()
	color_row.add_theme_constant_override("separation", 8)
	cv.add_child(color_row)

	for hex in ["#2B6E5B", "#234C8A", "#9B2C2C", "#B76E22", "#5B3E7A", "#2D6A9F", "#47593F"]:
		var sw := Button.new()
		sw.text = " "
		sw.custom_minimum_size = Vector2(68, 50)
		ThemePalette.style_button(sw, Color(hex), ThemePalette.TEXT_LIGHT, 18)
		sw.pressed.connect(func():
			selected_color = hex
			_update_leader_svg()
		)
		color_row.add_child(sw)

	var axes := [
		["economic", "Economía (-1 Bienestar ↔ +1 Libre Mercado)"],
		["social", "Social (-1 Tradicional ↔ +1 Progresista)"],
		["institutional", "Institucional (-1 Federal ↔ +1 Centralista)"],
		["environmental", "Ambiente (-1 Productivo ↔ +1 Verde)"],
		["trade", "Comercio (-1 Soberanía ↔ +1 Apertura)"],
	]
	for ax in axes:
		var lbl := Label.new()
		lbl.text = ax[1]
		ThemePalette.style_label(lbl, 19, ThemePalette.TEXT_MUTED)
		cv.add_child(lbl)
		var sl := HSlider.new()
		sl.min_value = -1.0
		sl.max_value = 1.0
		sl.step = 0.05
		sl.value = 0.0
		cv.add_child(sl)
		ideo_sliders[ax[0]] = sl

	var btn_found := Button.new()
	btn_found.text = "Fundar Partido y Entrar al Mapa"
	btn_found.pressed.connect(_on_found_custom)
	ThemePalette.style_button(btn_found, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 24)
	cv.add_child(btn_found)

	feedback_lbl = Label.new()
	feedback_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(feedback_lbl, 20, ThemePalette.ACCENT_RED)
	vb.add_child(feedback_lbl)

func _refresh_existing_parties() -> void:
	for ch in list_container.get_children():
		ch.queue_free()
	var parties: Array = GameBridge.cached_full_state.get("parties", [])
	for p in parties:
		var pid := str(p.get("id", ""))
		var color_hex := str(p.get("color_hex", "#235382"))
		var leader: Dictionary = p.get("leader", {})
		var card := PanelContainer.new()
		card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, Color(color_hex), 12, 14))
		list_container.add_child(card)

		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 14)
		card.add_child(row)

		var portrait := TextureRect.new()
		portrait.custom_minimum_size = Vector2(96, 96)
		portrait.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		portrait.texture = GameBridge.get_portrait_texture(
			int(leader.get("seed", 1)),
			str(leader.get("gender", "Masculine")),
			int(leader.get("age", 45)),
			color_hex,
			128
		)
		row.add_child(portrait)

		var info := VBoxContainer.new()
		info.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		row.add_child(info)

		var nm := Label.new()
		nm.text = "%s (%s)" % [str(p.get("name", "")), str(p.get("acronym", ""))]
		ThemePalette.style_label(nm, 24, Color(color_hex))
		info.add_child(nm)

		var meta := Label.new()
		meta.text = "Líder: %s\nApoyo: %.1f%% · Diputados: %d · Senado: %d" % [
			str(leader.get("full_name", "")),
			float(p.get("national_support", 0.0)),
			int(p.get("lower_seats", 0)),
			int(p.get("upper_seats", 0)),
		]
		ThemePalette.style_label(meta, 19, ThemePalette.TEXT_MUTED)
		info.add_child(meta)

		var btn := Button.new()
		btn.text = "Dirigir"
		btn.pressed.connect(func():
			if GameBridge.select_party(pid):
				NavigationManager.go_to(NavigationManager.SCREEN_WORLD_MAP)
		)
		ThemePalette.style_button(btn, Color(color_hex), ThemePalette.TEXT_LIGHT, 22)
		row.add_child(btn)

func _randomize_leader() -> void:
	current_leader_seed = randi() + 100
	var gen := GameBridge.get_random_name(current_leader_seed, GameBridge.selected_country_id)
	leader_name_input.text = str(gen.get("name", "Dirigente"))
	current_gender = str(gen.get("gender", "Masculine"))
	_update_leader_svg()

func _update_leader_svg() -> void:
	leader_preview.texture = GameBridge.get_portrait_texture(current_leader_seed, current_gender, 44, selected_color, 160)

func _on_found_custom() -> void:
	var ideo := {}
	for k in ideo_sliders.keys():
		ideo[k] = (ideo_sliders[k] as HSlider).value
	var res := GameBridge.found_custom_party(
		party_name_input.text,
		acronym_input.text,
		selected_color,
		ideo,
		current_leader_seed,
		leader_name_input.text
	)
	if res.begins_with("ERR:"):
		feedback_lbl.text = res.substr(4)
	else:
		NavigationManager.go_to(NavigationManager.SCREEN_WORLD_MAP)
