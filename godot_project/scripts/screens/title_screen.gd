extends Control
## Menú principal horizontal/landscape de Pulso Cívico.
##
## Propósito y lógica:
## - Presenta de forma clara y elegante las 3 opciones principales solicitadas:
##   1) **Nueva Partida** (abre el mapa mundial 3D con acceso rápido a países jugables).
##   2) **Cargar Partida** (próximamente).
##   3) **Opciones** (configuración gráfica Vulkan 1.1 / OpenGL ES 3.0 y sistema).

var status_lbl: Label

func _ready() -> void:
	_build_ui()

func _build_ui() -> void:
	var bg_tint := ColorRect.new()
	bg_tint.color = ThemePalette.BG_PAPER
	bg_tint.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(bg_tint)

	var margin := MarginContainer.new()
	margin.set_anchors_preset(Control.PRESET_FULL_RECT)
	margin.add_theme_constant_override("margin_left", 42)
	margin.add_theme_constant_override("margin_right", 42)
	margin.add_theme_constant_override("margin_top", 28)
	margin.add_theme_constant_override("margin_bottom", 24)
	add_child(margin)

	var cols := HBoxContainer.new()
	cols.add_theme_constant_override("separation", 28)
	cols.alignment = BoxContainer.ALIGNMENT_CENTER
	margin.add_child(cols)

	# Panel izquierdo: identidad institucional del juego
	var hero := PanelContainer.new()
	hero.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	hero.size_flags_stretch_ratio = 1.25
	hero.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.HEADER_NAVY, ThemePalette.ACCENT_OCHRE, 18, 28))
	cols.add_child(hero)

	var hv := VBoxContainer.new()
	hv.alignment = BoxContainer.ALIGNMENT_CENTER
	hv.add_theme_constant_override("separation", 16)
	hero.add_child(hv)

	var badge_row := HBoxContainer.new()
	badge_row.add_theme_constant_override("separation", 14)
	badge_row.alignment = BoxContainer.ALIGNMENT_BEGIN
	hv.add_child(badge_row)

	var logo := TextureRect.new()
	logo.custom_minimum_size = Vector2(74, 74)
	logo.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	logo.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	logo.texture = GameBridge.get_party_logo_texture("#E7D8B6", 96)
	badge_row.add_child(logo)

	var title_box := VBoxContainer.new()
	title_box.add_theme_constant_override("separation", 2)
	badge_row.add_child(title_box)

	var t := Label.new()
	t.text = "PULSO CÍVICO"
	ThemePalette.style_label(t, 44, ThemePalette.TEXT_LIGHT)
	title_box.add_child(t)

	var k := Label.new()
	k.text = "Simulador Político y Legislativo en Tiempo Real"
	ThemePalette.style_label(k, 17, Color("#E7D8B6"))
	title_box.add_child(k)

	var desc := Label.new()
	desc.text = "Explora el mapa mundial 3D, dirige o funda un partido con 1 o 2 ideologías, elige tu Secretario General, gestiona relaciones diplomáticas entre bancadas y conquista el Congreso."
	desc.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(desc, 18, Color("#D7E0E8"))
	hv.add_child(desc)

	var tech := Label.new()
	tech.text = "Motor gráfico: %s\nNúcleo: Rust 1.101 · Lua 5.5.1 · Godot 4.8" % RendererManager.get_active_renderer_label()
	ThemePalette.style_label(tech, 14, Color("#AEBECD"))
	hv.add_child(tech)

	# Panel derecho: 3 opciones claras de menú principal
	var menu_card := PanelContainer.new()
	menu_card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	menu_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 18, 28))
	cols.add_child(menu_card)

	var mv := VBoxContainer.new()
	mv.alignment = BoxContainer.ALIGNMENT_CENTER
	mv.add_theme_constant_override("separation", 16)
	menu_card.add_child(mv)

	var m_title := Label.new()
	m_title.text = "Menú Principal"
	m_title.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	ThemePalette.style_label(m_title, 26, ThemePalette.HEADER_NAVY)
	mv.add_child(m_title)

	var btn_new := Button.new()
	btn_new.text = "Nueva Partida"
	btn_new.custom_minimum_size = Vector2(0, 62)
	btn_new.pressed.connect(func(): NavigationManager.go_to(NavigationManager.SCREEN_NEW_GAME))
	ThemePalette.style_button(btn_new, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 22)
	mv.add_child(btn_new)

	var btn_load := Button.new()
	btn_load.text = "Cargar Partida (Próximamente)"
	btn_load.custom_minimum_size = Vector2(0, 56)
	btn_load.disabled = true
	btn_load.pressed.connect(_on_load_soon)
	ThemePalette.style_button(btn_load, ThemePalette.SURFACE_ALT, ThemePalette.TEXT_MUTED, 19)
	mv.add_child(btn_load)

	var btn_opts := Button.new()
	btn_opts.text = "Opciones"
	btn_opts.custom_minimum_size = Vector2(0, 56)
	btn_opts.pressed.connect(func(): NavigationManager.go_to(NavigationManager.SCREEN_SETTINGS))
	ThemePalette.style_button(btn_opts, ThemePalette.ACCENT_BLUE, ThemePalette.TEXT_LIGHT, 20)
	mv.add_child(btn_opts)

	status_lbl = Label.new()
	status_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	status_lbl.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	if not GameBridge.is_ready():
		status_lbl.text = "Aviso: El núcleo nativo Rust (.so) no está compilado en este entorno. Compílalo con GitHub Actions."
	else:
		status_lbl.text = "Países disponibles: México · Argentina · Colombia"
	ThemePalette.style_label(status_lbl, 14, ThemePalette.TEXT_MUTED)
	mv.add_child(status_lbl)

func _on_load_soon() -> void:
	status_lbl.text = "El menú de Cargar Partida estará disponible próximamente."
