extends Control
## Pantalla horizontal para elegir un partido existente (y su Secretario General) o fundar uno nuevo.
##
## Propósito y lógica:
## - Diseñada en 2 columnas para pantalla horizontal (1280×720).
## - Cada partido muestra su logotipo SVG de silueta de personas (3 figuras coloreadas) y
##   1 o 2 ideologías declaradas.
## - Al seleccionar un partido existente, la columna derecha permite:
##   1) Elegir una persona existente de ese mismo partido como Secretario General, o
##   2) Crear una persona personalizada (nombre, edad, ocupación/trabajo, sueldo mensual e
##      ideología 1 o 2) que automáticamente pasará a Secretario General.
## - Al fundar un partido nuevo, permite elegir **1 o 2 ideologías** (principal + secundaria opcional),
##   color, siglas, logo en vivo y los datos completos del fundador/Secretario.

var mode_existing_root: HBoxContainer
var mode_create_root: HBoxContainer
var parties_list_box: VBoxContainer

# Panel derecho (miembros / secretario del partido elegido)
var sel_party_logo: TextureRect
var sel_party_title: Label
var sel_party_ideo: Label
var members_panel: ScrollContainer
var members_box: VBoxContainer
var custom_sec_panel: ScrollContainer
var cs_preview: TextureRect
var cs_name: LineEdit
var cs_age: SpinBox
var cs_occupation: LineEdit
var cs_salary: SpinBox
var cs_gender: OptionButton
var cs_ideo1: OptionButton
var cs_ideo2: OptionButton

# Panel fundar partido nuevo
var np_logo_preview: TextureRect
var np_name: LineEdit
var np_acronym: LineEdit
var np_ideo1: OptionButton
var np_ideo2: OptionButton
var np_sec_preview: TextureRect
var np_sec_name: LineEdit
var np_sec_age: SpinBox
var np_sec_occ: LineEdit
var np_sec_salary: SpinBox
var np_sec_gender: OptionButton
var np_sec_ideo1: OptionButton
var np_sec_ideo2: OptionButton

var feedback_lbl: Label

var ideology_catalog: Array = []
var selected_party_id: String = ""
var selected_party_color: String = "#235382"
var selected_new_color: String = "#2B6E5B"
var cs_seed: int = 40271
var np_seed: int = 80519

func _ready() -> void:
	ideology_catalog = GameBridge.get_ideology_catalog()
	_build_ui()
	_refresh_existing_parties()
	_randomize_custom_secretary()
	_randomize_new_party_leader()

func _build_ui() -> void:
	var root_m := MarginContainer.new()
	root_m.set_anchors_preset(Control.PRESET_FULL_RECT)
	root_m.add_theme_constant_override("margin_left", 16)
	root_m.add_theme_constant_override("margin_right", 16)
	root_m.add_theme_constant_override("margin_top", 12)
	root_m.add_theme_constant_override("margin_bottom", 12)
	add_child(root_m)

	var main_vb := VBoxContainer.new()
	main_vb.add_theme_constant_override("separation", 10)
	root_m.add_child(main_vb)

	# Encabezado superior con pestañas
	var top := HBoxContainer.new()
	top.add_theme_constant_override("separation", 10)
	main_vb.add_child(top)

	var btn_back := Button.new()
	btn_back.text = "< Países"
	btn_back.pressed.connect(func(): NavigationManager.go_to(NavigationManager.SCREEN_NEW_GAME))
	ThemePalette.style_button(btn_back, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 16)
	top.add_child(btn_back)

	var title := Label.new()
	title.text = "Partidos y Secretario (%s)" % GameBridge.selected_country_id
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ThemePalette.style_label(title, 23, ThemePalette.HEADER_NAVY)
	top.add_child(title)

	var btn_tab_exist := Button.new()
	btn_tab_exist.text = "Partidos Existentes"
	ThemePalette.style_button(btn_tab_exist, ThemePalette.ACCENT_BLUE, ThemePalette.TEXT_LIGHT, 16)
	btn_tab_exist.pressed.connect(func():
		mode_existing_root.visible = true
		mode_create_root.visible = false
	)
	top.add_child(btn_tab_exist)

	var btn_tab_new := Button.new()
	btn_tab_new.text = "+ Fundar Partido Nuevo"
	ThemePalette.style_button(btn_tab_new, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 16)
	btn_tab_new.pressed.connect(func():
		mode_existing_root.visible = false
		mode_create_root.visible = true
	)
	top.add_child(btn_tab_new)

	# =========================
	# MODO 1: PARTIDOS EXISTENTES (2 columnas)
	# =========================
	mode_existing_root = HBoxContainer.new()
	mode_existing_root.size_flags_vertical = Control.SIZE_EXPAND_FILL
	mode_existing_root.add_theme_constant_override("separation", 14)
	main_vb.add_child(mode_existing_root)

	# Columna izquierda: lista de partidos con logo de siluetas de personas
	var left_card := PanelContainer.new()
	left_card.custom_minimum_size = Vector2(470, 0)
	left_card.size_flags_vertical = Control.SIZE_EXPAND_FILL
	left_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 10))
	mode_existing_root.add_child(left_card)

	var left_scroll := ScrollContainer.new()
	left_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	left_card.add_child(left_scroll)

	parties_list_box = VBoxContainer.new()
	parties_list_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	parties_list_box.add_theme_constant_override("separation", 8)
	left_scroll.add_child(parties_list_box)

	# Columna derecha: elegir persona del partido o crear Secretario personalizado
	var right_card := PanelContainer.new()
	right_card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	right_card.size_flags_vertical = Control.SIZE_EXPAND_FILL
	right_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 12))
	mode_existing_root.add_child(right_card)

	var rv := VBoxContainer.new()
	rv.add_theme_constant_override("separation", 8)
	right_card.add_child(rv)

	var sel_hdr := HBoxContainer.new()
	sel_hdr.add_theme_constant_override("separation", 12)
	rv.add_child(sel_hdr)

	sel_party_logo = TextureRect.new()
	sel_party_logo.custom_minimum_size = Vector2(56, 56)
	sel_party_logo.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	sel_party_logo.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	sel_hdr.add_child(sel_party_logo)

	var sel_txt_vb := VBoxContainer.new()
	sel_txt_vb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	sel_hdr.add_child(sel_txt_vb)

	sel_party_title = Label.new()
	sel_party_title.text = "Selecciona un partido"
	ThemePalette.style_label(sel_party_title, 21, ThemePalette.HEADER_NAVY)
	sel_txt_vb.add_child(sel_party_title)

	sel_party_ideo = Label.new()
	sel_party_ideo.text = "Podrás elegir un integrante o crear un Secretario General."
	ThemePalette.style_label(sel_party_ideo, 15, ThemePalette.TEXT_MUTED)
	sel_txt_vb.add_child(sel_party_ideo)

	var sub_tabs := HBoxContainer.new()
	sub_tabs.add_theme_constant_override("separation", 8)
	rv.add_child(sub_tabs)

	var b_pick_m := Button.new()
	b_pick_m.text = "Persona del partido"
	b_pick_m.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ThemePalette.style_button(b_pick_m, ThemePalette.ACCENT_BLUE, ThemePalette.TEXT_LIGHT, 16)
	b_pick_m.pressed.connect(func():
		members_panel.visible = true
		custom_sec_panel.visible = false
	)
	sub_tabs.add_child(b_pick_m)

	var b_custom_m := Button.new()
	b_custom_m.text = "Crear persona (Secretario)"
	b_custom_m.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ThemePalette.style_button(b_custom_m, ThemePalette.ACCENT_OCHRE, ThemePalette.TEXT_LIGHT, 16)
	b_custom_m.pressed.connect(func():
		members_panel.visible = false
		custom_sec_panel.visible = true
	)
	sub_tabs.add_child(b_custom_m)

	# Sub-vista: lista de integrantes del partido
	members_panel = ScrollContainer.new()
	members_panel.size_flags_vertical = Control.SIZE_EXPAND_FILL
	rv.add_child(members_panel)

	members_box = VBoxContainer.new()
	members_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	members_box.add_theme_constant_override("separation", 8)
	members_panel.add_child(members_box)

	# Sub-vista: formulario para crear Secretario personalizado
	custom_sec_panel = ScrollContainer.new()
	custom_sec_panel.size_flags_vertical = Control.SIZE_EXPAND_FILL
	custom_sec_panel.visible = false
	rv.add_child(custom_sec_panel)

	var csv := VBoxContainer.new()
	csv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	csv.add_theme_constant_override("separation", 8)
	custom_sec_panel.add_child(csv)

	var cs_top := HBoxContainer.new()
	cs_top.add_theme_constant_override("separation", 12)
	csv.add_child(cs_top)

	cs_preview = TextureRect.new()
	cs_preview.custom_minimum_size = Vector2(88, 88)
	cs_preview.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	cs_preview.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	cs_top.add_child(cs_preview)

	var cs_top_fields := VBoxContainer.new()
	cs_top_fields.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	cs_top_fields.add_theme_constant_override("separation", 6)
	cs_top.add_child(cs_top_fields)

	cs_name = LineEdit.new()
	cs_name.placeholder_text = "Nombre completo del Secretario"
	cs_top_fields.add_child(cs_name)

	var cs_row_meta := HBoxContainer.new()
	cs_row_meta.add_theme_constant_override("separation", 8)
	cs_top_fields.add_child(cs_row_meta)

	var b_rand_cs := Button.new()
	b_rand_cs.text = "Otro rostro / nombre"
	b_rand_cs.pressed.connect(_randomize_custom_secretary)
	ThemePalette.style_button(b_rand_cs, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 15)
	cs_row_meta.add_child(b_rand_cs)

	cs_gender = _make_gender_opt()
	cs_gender.item_selected.connect(func(_idx: int): _update_cs_portrait())
	cs_row_meta.add_child(cs_gender)

	var cs_grid := GridContainer.new()
	cs_grid.columns = 2
	cs_grid.add_theme_constant_override("h_separation", 10)
	cs_grid.add_theme_constant_override("v_separation", 6)
	csv.add_child(cs_grid)

	cs_grid.add_child(_mk_lbl("Edad (22-85):"))
	cs_age = SpinBox.new()
	cs_age.min_value = 22
	cs_age.max_value = 85
	cs_age.value = 38
	cs_age.value_changed.connect(func(_v: float): _update_cs_portrait())
	cs_grid.add_child(cs_age)

	cs_grid.add_child(_mk_lbl("Trabajo / Ocupación:"))
	cs_occupation = LineEdit.new()
	cs_occupation.placeholder_text = "Ej: Abogado, Economista, Docente..."
	cs_occupation.text = "Economista"
	cs_grid.add_child(cs_occupation)

	cs_grid.add_child(_mk_lbl("Sueldo mensual ($):"))
	cs_salary = SpinBox.new()
	cs_salary.min_value = 0
	cs_salary.max_value = 2000000
	cs_salary.step = 1000
	cs_salary.value = 65000
	cs_grid.add_child(cs_salary)

	cs_grid.add_child(_mk_lbl("Ideología principal:"))
	cs_ideo1 = _make_ideology_opt(false)
	cs_grid.add_child(cs_ideo1)

	cs_grid.add_child(_mk_lbl("Ideología secundaria:"))
	cs_ideo2 = _make_ideology_opt(true)
	cs_grid.add_child(cs_ideo2)

	var btn_confirm_cs := Button.new()
	btn_confirm_cs.text = "Designar como Secretario General y Entrar"
	btn_confirm_cs.custom_minimum_size = Vector2(0, 44)
	btn_confirm_cs.pressed.connect(_on_confirm_custom_secretary)
	ThemePalette.style_button(btn_confirm_cs, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 18)
	csv.add_child(btn_confirm_cs)

	# =========================
	# MODO 2: FUNDAR PARTIDO NUEVO (2 columnas, 1 o 2 ideologías + Secretario)
	# =========================
	mode_create_root = HBoxContainer.new()
	mode_create_root.size_flags_vertical = Control.SIZE_EXPAND_FILL
	mode_create_root.add_theme_constant_override("separation", 14)
	mode_create_root.visible = false
	main_vb.add_child(mode_create_root)

	# Izquierda: datos e ideologías (1 o 2) del partido
	var np_left_card := PanelContainer.new()
	np_left_card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	np_left_card.size_flags_vertical = Control.SIZE_EXPAND_FILL
	np_left_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 14))
	mode_create_root.add_child(np_left_card)

	var np_l_scroll := ScrollContainer.new()
	np_left_card.add_child(np_l_scroll)

	var np_lv := VBoxContainer.new()
	np_lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	np_lv.add_theme_constant_override("separation", 8)
	np_l_scroll.add_child(np_lv)

	var np_hdr := HBoxContainer.new()
	np_hdr.add_theme_constant_override("separation", 12)
	np_lv.add_child(np_hdr)

	np_logo_preview = TextureRect.new()
	np_logo_preview.custom_minimum_size = Vector2(68, 68)
	np_logo_preview.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	np_logo_preview.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	np_hdr.add_child(np_logo_preview)

	var np_ht := Label.new()
	np_ht.text = "Identidad del Partido\n(Logo de grupo de personas)"
	ThemePalette.style_label(np_ht, 20, ThemePalette.HEADER_NAVY)
	np_hdr.add_child(np_ht)

	np_name = LineEdit.new()
	np_name.placeholder_text = "Nombre del partido (ej: Alianza Cívica del Sur)"
	np_lv.add_child(np_name)

	np_acronym = LineEdit.new()
	np_acronym.placeholder_text = "Siglas (2 a 6 letras, ej: ACS)"
	np_acronym.max_length = 6
	np_lv.add_child(np_acronym)

	np_lv.add_child(_mk_lbl("Color del partido y logo:"))
	var color_row := HBoxContainer.new()
	color_row.add_theme_constant_override("separation", 6)
	np_lv.add_child(color_row)

	for hex in ["#2B6E5B", "#234C8A", "#9B2C2C", "#B76E22", "#5B3E7A", "#2D6A9F", "#47593F"]:
		var sw := Button.new()
		sw.text = " "
		sw.custom_minimum_size = Vector2(44, 34)
		ThemePalette.style_button(sw, ThemePalette.safe_color(hex), ThemePalette.TEXT_LIGHT, 14)
		sw.pressed.connect(func():
			selected_new_color = hex
			_update_np_previews()
		)
		color_row.add_child(sw)

	np_lv.add_child(_mk_lbl("Ideología principal (obligatoria):"))
	np_ideo1 = _make_ideology_opt(false)
	np_lv.add_child(np_ideo1)

	np_lv.add_child(_mk_lbl("Segunda ideología (opcional — elige 1 o 2):"))
	np_ideo2 = _make_ideology_opt(true)
	np_lv.add_child(np_ideo2)

	# Derecha: fundador / Secretario General
	var np_right_card := PanelContainer.new()
	np_right_card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	np_right_card.size_flags_vertical = Control.SIZE_EXPAND_FILL
	np_right_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 14))
	mode_create_root.add_child(np_right_card)

	var np_r_scroll := ScrollContainer.new()
	np_right_card.add_child(np_r_scroll)

	var np_rv := VBoxContainer.new()
	np_rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	np_rv.add_theme_constant_override("separation", 8)
	np_r_scroll.add_child(np_rv)

	var np_st := Label.new()
	np_st.text = "Fundador / Secretario General"
	ThemePalette.style_label(np_st, 20, ThemePalette.HEADER_NAVY)
	np_rv.add_child(np_st)

	var np_stop := HBoxContainer.new()
	np_stop.add_theme_constant_override("separation", 10)
	np_rv.add_child(np_stop)

	np_sec_preview = TextureRect.new()
	np_sec_preview.custom_minimum_size = Vector2(78, 78)
	np_sec_preview.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	np_sec_preview.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	np_stop.add_child(np_sec_preview)

	var np_sfields := VBoxContainer.new()
	np_sfields.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	np_sfields.add_theme_constant_override("separation", 6)
	np_stop.add_child(np_sfields)

	np_sec_name = LineEdit.new()
	np_sec_name.placeholder_text = "Nombre del Secretario Fundador"
	np_sfields.add_child(np_sec_name)

	var np_smeta := HBoxContainer.new()
	np_smeta.add_theme_constant_override("separation", 6)
	np_sfields.add_child(np_smeta)

	var b_rand_np := Button.new()
	b_rand_np.text = "Aleatorizar"
	b_rand_np.pressed.connect(_randomize_new_party_leader)
	ThemePalette.style_button(b_rand_np, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 15)
	np_smeta.add_child(b_rand_np)

	np_sec_gender = _make_gender_opt()
	np_sec_gender.item_selected.connect(func(_idx: int): _update_np_previews())
	np_smeta.add_child(np_sec_gender)

	var np_grid := GridContainer.new()
	np_grid.columns = 2
	np_grid.add_theme_constant_override("h_separation", 8)
	np_grid.add_theme_constant_override("v_separation", 6)
	np_rv.add_child(np_grid)

	np_grid.add_child(_mk_lbl("Edad:"))
	np_sec_age = SpinBox.new()
	np_sec_age.min_value = 22
	np_sec_age.max_value = 85
	np_sec_age.value = 42
	np_sec_age.value_changed.connect(func(_v: float): _update_np_previews())
	np_grid.add_child(np_sec_age)

	np_grid.add_child(_mk_lbl("Trabajo:"))
	np_sec_occ = LineEdit.new()
	np_sec_occ.text = "Abogado constitucionalista"
	np_grid.add_child(np_sec_occ)

	np_grid.add_child(_mk_lbl("Sueldo ($/mes):"))
	np_sec_salary = SpinBox.new()
	np_sec_salary.min_value = 0
	np_sec_salary.max_value = 2000000
	np_sec_salary.step = 1000
	np_sec_salary.value = 72000
	np_grid.add_child(np_sec_salary)

	np_grid.add_child(_mk_lbl("Ideología persona 1:"))
	np_sec_ideo1 = _make_ideology_opt(false)
	np_grid.add_child(np_sec_ideo1)

	np_grid.add_child(_mk_lbl("Ideología persona 2:"))
	np_sec_ideo2 = _make_ideology_opt(true)
	np_grid.add_child(np_sec_ideo2)

	var btn_found := Button.new()
	btn_found.text = "Fundar Partido y Entrar al Mapa"
	btn_found.custom_minimum_size = Vector2(0, 44)
	btn_found.pressed.connect(_on_found_custom)
	ThemePalette.style_button(btn_found, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 18)
	np_rv.add_child(btn_found)

	feedback_lbl = Label.new()
	feedback_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(feedback_lbl, 16, ThemePalette.ACCENT_RED)
	main_vb.add_child(feedback_lbl)

func _mk_lbl(txt: String) -> Label:
	var l := Label.new()
	l.text = txt
	ThemePalette.style_label(l, 15, ThemePalette.TEXT_MUTED)
	return l

func _make_gender_opt() -> OptionButton:
	var opt := OptionButton.new()
	opt.add_item("Masculino")
	opt.set_item_metadata(0, "Masculine")
	opt.add_item("Femenino")
	opt.set_item_metadata(1, "Feminine")
	opt.add_item("Neutral")
	opt.set_item_metadata(2, "Neutral")
	return opt

func _make_ideology_opt(include_none: bool) -> OptionButton:
	var opt := OptionButton.new()
	if include_none:
		opt.add_item("Ninguna (solo 1 ideología)")
		opt.set_item_metadata(0, "")
	for item in ideology_catalog:
		var idx := opt.item_count
		opt.add_item(str(item.get("label", "")))
		opt.set_item_metadata(idx, str(item.get("id", "")))
	return opt

func _get_opt_meta(opt: OptionButton) -> String:
	if opt == null or opt.item_count == 0 or opt.selected < 0:
		return ""
	return str(opt.get_item_metadata(opt.selected))

func _refresh_existing_parties() -> void:
	for ch in parties_list_box.get_children():
		ch.queue_free()
	var parties: Array = GameBridge.cached_full_state.get("parties", [])
	for p in parties:
		var pid := str(p.get("id", ""))
		var color_hex := str(p.get("color_hex", "#235382"))
		var pcol := ThemePalette.safe_color(color_hex)
		var is_sel := pid == selected_party_id

		var card := PanelContainer.new()
		var bg := ThemePalette.SURFACE_ALT if is_sel else ThemePalette.SURFACE_CARD
		card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(bg, pcol, 10, 10))
		parties_list_box.add_child(card)

		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 10)
		card.add_child(row)

		# Logo SVG de partido: silueta de grupo de personas
		var logo := TextureRect.new()
		logo.custom_minimum_size = Vector2(56, 56)
		logo.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		logo.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
		logo.texture = GameBridge.get_party_logo_texture(color_hex, 80)
		row.add_child(logo)

		var info := VBoxContainer.new()
		info.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		row.add_child(info)

		var nm := Label.new()
		nm.text = "%s (%s)" % [str(p.get("name", "")), str(p.get("acronym", ""))]
		ThemePalette.style_label(nm, 18, pcol)
		info.add_child(nm)

		var ideo_txt := GameBridge.format_ideologies(
			str(p.get("primary_ideology", "centrismo")),
			p.get("secondary_ideology", null)
		)
		var meta := Label.new()
		meta.text = "%s\nApoyo %.1f%% · %d Dip. / %d Sen." % [
			ideo_txt,
			float(p.get("national_support", 0.0)),
			int(p.get("lower_seats", 0)),
			int(p.get("upper_seats", 0)),
		]
		meta.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(meta, 14, ThemePalette.TEXT_MUTED)
		info.add_child(meta)

		var btn := Button.new()
		btn.text = "Elegir" if not is_sel else "Abierto"
		ThemePalette.style_button(btn, pcol, ThemePalette.TEXT_LIGHT, 16)
		btn.pressed.connect(func(): _open_party_members(p))
		row.add_child(btn)

	if selected_party_id.is_empty() and parties.size() > 0:
		_open_party_members(parties[0])

func _open_party_members(p: Dictionary) -> void:
	selected_party_id = str(p.get("id", ""))
	selected_party_color = str(p.get("color_hex", "#235382"))
	sel_party_logo.texture = GameBridge.get_party_logo_texture(selected_party_color, 80)
	sel_party_title.text = "%s (%s)" % [str(p.get("name", "")), str(p.get("acronym", ""))]
	var ideo_str := GameBridge.format_ideologies(
		str(p.get("primary_ideology", "centrismo")),
		p.get("secondary_ideology", null)
	)
	var rels: Array = GameBridge.get_party_relations(selected_party_id)
	var rel_hint := ""
	if rels.size() >= 2:
		var best: Dictionary = rels[0]
		var worst: Dictionary = rels[rels.size() - 1]
		rel_hint = "\nAfinidad inicial: + %s (%s %.0f%%) · − %s (%s %.0f%%)" % [
			str(best.get("acronym", "")),
			str(best.get("tier", "")),
			float(best.get("relation", 0.0)) * 100.0,
			str(worst.get("acronym", "")),
			str(worst.get("tier", "")),
			float(worst.get("relation", 0.0)) * 100.0,
		]
	sel_party_ideo.text = "Ideología: %s%s" % [ideo_str, rel_hint]
	_update_cs_portrait()

	for ch in members_box.get_children():
		ch.queue_free()

	var members: Array = GameBridge.get_party_members(selected_party_id)
	for m in members:
		var mid := int(m.get("id", 0))
		var card := PanelContainer.new()
		card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.BG_PAPER, ThemePalette.BORDER_CRISP, 10, 10))
		members_box.add_child(card)

		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 10)
		card.add_child(row)

		var bust := TextureRect.new()
		bust.custom_minimum_size = Vector2(56, 56)
		bust.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		bust.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
		bust.texture = GameBridge.get_mini_person_texture(
			int(m.get("seed", 1)),
			str(m.get("gender", "Masculine")),
			int(m.get("age", 40)),
			selected_party_color,
			72
		)
		row.add_child(bust)

		var mv := VBoxContainer.new()
		mv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		row.add_child(mv)

		var mname := Label.new()
		mname.text = "%s (%d años) — %s" % [str(m.get("full_name", "")), int(m.get("age", 40)), str(m.get("role", ""))]
		ThemePalette.style_label(mname, 16, ThemePalette.TEXT_PRIMARY)
		mv.add_child(mname)

		var mideo := GameBridge.format_ideologies(
			str(m.get("ideology_primary", "centrismo")),
			m.get("ideology_secondary", null)
		)
		var mdet := Label.new()
		mdet.text = "Trabajo: %s · Sueldo: $%.0f/mes · %s" % [
			str(m.get("occupation", "Político")),
			float(m.get("monthly_salary", 55000.0)),
			mideo,
		]
		mdet.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(mdet, 14, ThemePalette.TEXT_MUTED)
		mv.add_child(mdet)

		var btn_use := Button.new()
		btn_use.text = "Secretario\ny Jugar"
		ThemePalette.style_button(btn_use, ThemePalette.safe_color(selected_party_color), ThemePalette.TEXT_LIGHT, 14)
		btn_use.pressed.connect(func():
			var res := GameBridge.select_party_with_member({
				"party_id": selected_party_id,
				"member_id": mid,
			})
			if res.begins_with("ERR:"):
				feedback_lbl.text = res.substr(4)
			else:
				NavigationManager.go_to(NavigationManager.SCREEN_WORLD_MAP)
		)
		row.add_child(btn_use)

	_refresh_existing_parties_selection_style()

func _refresh_existing_parties_selection_style() -> void:
	var parties: Array = GameBridge.cached_full_state.get("parties", [])
	var children := parties_list_box.get_children()
	for i in range(mini(parties.size(), children.size())):
		var p: Dictionary = parties[i]
		var pid := str(p.get("id", ""))
		var pcol := ThemePalette.safe_color(str(p.get("color_hex", "#235382")))
		var bg := ThemePalette.SURFACE_ALT if pid == selected_party_id else ThemePalette.SURFACE_CARD
		(children[i] as PanelContainer).add_theme_stylebox_override("panel", ThemePalette.make_card_style(bg, pcol, 10, 10))

func _randomize_custom_secretary() -> void:
	cs_seed = randi() + 500
	var gen := GameBridge.get_random_name(cs_seed, GameBridge.selected_country_id)
	cs_name.text = str(gen.get("name", "Secretario"))
	var g := str(gen.get("gender", "Masculine"))
	cs_gender.select(1 if g == "Feminine" else (2 if g == "Neutral" else 0))
	_update_cs_portrait()

func _update_cs_portrait() -> void:
	cs_preview.texture = GameBridge.get_portrait_texture(
		cs_seed,
		_get_opt_meta(cs_gender),
		int(cs_age.value),
		selected_party_color,
		128
	)

func _randomize_new_party_leader() -> void:
	np_seed = randi() + 900
	var gen := GameBridge.get_random_name(np_seed, GameBridge.selected_country_id)
	np_sec_name.text = str(gen.get("name", "Dirigente"))
	var g := str(gen.get("gender", "Masculine"))
	np_sec_gender.select(1 if g == "Feminine" else (2 if g == "Neutral" else 0))
	_update_np_previews()

func _update_np_previews() -> void:
	np_logo_preview.texture = GameBridge.get_party_logo_texture(selected_new_color, 96)
	np_sec_preview.texture = GameBridge.get_portrait_texture(
		np_seed,
		_get_opt_meta(np_sec_gender),
		int(np_sec_age.value),
		selected_new_color,
		128
	)

func _on_confirm_custom_secretary() -> void:
	if selected_party_id.is_empty():
		feedback_lbl.text = "Primero selecciona un partido de la lista izquierda."
		return
	var payload := {
		"party_id": selected_party_id,
		"custom_person": {
			"full_name": cs_name.text,
			"age": int(cs_age.value),
			"gender": _get_opt_meta(cs_gender),
			"occupation": cs_occupation.text,
			"monthly_salary": float(cs_salary.value),
			"ideology_primary": _get_opt_meta(cs_ideo1),
			"ideology_secondary": _get_opt_meta(cs_ideo2) if not _get_opt_meta(cs_ideo2).is_empty() else null,
			"seed": cs_seed,
		}
	}
	var res := GameBridge.select_party_with_member(payload)
	if res.begins_with("ERR:"):
		feedback_lbl.text = res.substr(4)
	else:
		NavigationManager.go_to(NavigationManager.SCREEN_WORLD_MAP)

func _on_found_custom() -> void:
	var sec2 := _get_opt_meta(np_sec_ideo2)
	var p2 := _get_opt_meta(np_ideo2)
	var payload := {
		"name": np_name.text,
		"acronym": np_acronym.text,
		"color_hex": selected_new_color,
		"primary_ideology": _get_opt_meta(np_ideo1),
		"secondary_ideology": p2 if not p2.is_empty() else null,
		"ideology_override": null,
		"leader": {
			"full_name": np_sec_name.text,
			"age": int(np_sec_age.value),
			"gender": _get_opt_meta(np_sec_gender),
			"occupation": np_sec_occ.text,
			"monthly_salary": float(np_sec_salary.value),
			"ideology_primary": _get_opt_meta(np_sec_ideo1),
			"ideology_secondary": sec2 if not sec2.is_empty() else null,
			"seed": np_seed,
		}
	}
	var res := GameBridge.found_custom_party_v2(payload)
	if res.begins_with("ERR:"):
		feedback_lbl.text = res.substr(4)
	else:
		NavigationManager.go_to(NavigationManager.SCREEN_WORLD_MAP)
