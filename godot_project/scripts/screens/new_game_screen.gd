extends Control
## Pantalla horizontal de Nueva Partida: mapa mundial 3D interactivo con acceso rápido a países jugables.
##
## Propósito y lógica:
## - Muestra el mapa político mundial 3D en vista previa (América centrada por defecto) para que
##   el usuario navegue, acerque/aleje y toque directamente cualquiera de los países jugables.
## - Incluye un panel lateral izquierdo de **Acceso Rápido** con los países disponibles
##   (México, Argentina y Colombia): al pulsar un país se enfoca y resalta en el mapa;
##   al pulsar "Jugar" (o volver a tocar el país en el mapa) inicia la partida hacia la
##   selección de partidos y Secretario General.

const MapView3DScript := preload("res://scripts/components/world_map_3d_view.gd")

const PLAYABLE_COUNTRIES := [
	{
		"id": "MEX",
		"name": "México",
		"summary": "República Federal · 32 entidades\n500 Dip. / 128 Sen. · Mandato 6 años",
		"color": "#2E6F4E",
	},
	{
		"id": "ARG",
		"name": "Argentina",
		"summary": "República Federal · 24 provincias/CABA\n257 Dip. / 72 Sen. · Mandato 4 años + balotaje",
		"color": "#2D6A9F",
	},
	{
		"id": "COL",
		"name": "Colombia",
		"summary": "República Unitaria · 33 deptos/Bogotá\n188 Rep. / 108 Sen. · Mandato 4 años + 2da vuelta",
		"color": "#B76E22",
	},
]

var map_view: Control
var status_lbl: Label
var detail_lbl: Label
var btn_confirm: Button
var selected_cid: String = ""
var card_panels: Dictionary = {}

func _ready() -> void:
	_build_ui()

func _build_ui() -> void:
	var root_vbox := VBoxContainer.new()
	root_vbox.set_anchors_preset(Control.PRESET_FULL_RECT)
	root_vbox.add_theme_constant_override("separation", 0)
	add_child(root_vbox)

	# Barra superior compacta
	var top_bar := PanelContainer.new()
	top_bar.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.HEADER_NAVY, ThemePalette.HEADER_NAVY, 0, 8))
	root_vbox.add_child(top_bar)

	var top_row := HBoxContainer.new()
	top_row.add_theme_constant_override("separation", 10)
	top_bar.add_child(top_row)

	var btn_back := Button.new()
	btn_back.text = "< Menú"
	btn_back.pressed.connect(func(): NavigationManager.go_to(NavigationManager.SCREEN_TITLE))
	ThemePalette.style_button(btn_back, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 16)
	top_row.add_child(btn_back)

	var title := Label.new()
	title.text = "Nueva Partida — Elige un país en el mapa o con acceso rápido"
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	title.clip_text = true
	ThemePalette.style_label(title, 19, ThemePalette.TEXT_LIGHT)
	top_row.add_child(title)

	var btn_americas := Button.new()
	btn_americas.text = "América"
	btn_americas.pressed.connect(func(): map_view.focus_americas())
	ThemePalette.style_button(btn_americas, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 15)
	top_row.add_child(btn_americas)

	var btn_world := Button.new()
	btn_world.text = "Mundo"
	btn_world.pressed.connect(func(): map_view.focus_world())
	ThemePalette.style_button(btn_world, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 15)
	top_row.add_child(btn_world)

	var btn_tilt := Button.new()
	btn_tilt.text = "Vista 3D"
	btn_tilt.pressed.connect(func(): map_view.toggle_tilt())
	ThemePalette.style_button(btn_tilt, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 15)
	top_row.add_child(btn_tilt)

	var btn_zin := Button.new()
	btn_zin.text = "+"
	btn_zin.custom_minimum_size = Vector2(38, 0)
	btn_zin.pressed.connect(func(): map_view.zoom_by(1.25))
	ThemePalette.style_button(btn_zin, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 16)
	top_row.add_child(btn_zin)

	var btn_zout := Button.new()
	btn_zout.text = "−"
	btn_zout.custom_minimum_size = Vector2(38, 0)
	btn_zout.pressed.connect(func(): map_view.zoom_by(0.8))
	ThemePalette.style_button(btn_zout, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 16)
	top_row.add_child(btn_zout)

	# Cuerpo principal: panel acceso rápido (izquierda) + mapa 3D amplio (derecha)
	var body := HBoxContainer.new()
	body.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_theme_constant_override("separation", 0)
	root_vbox.add_child(body)

	var side := PanelContainer.new()
	side.custom_minimum_size = Vector2(345, 0)
	side.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 0, 12))
	body.add_child(side)

	var side_vb := VBoxContainer.new()
	side_vb.add_theme_constant_override("separation", 10)
	side.add_child(side_vb)

	var q_title := Label.new()
	q_title.text = "Acceso rápido — Países jugables"
	ThemePalette.style_label(q_title, 18, ThemePalette.HEADER_NAVY)
	side_vb.add_child(q_title)

	var list_scroll := ScrollContainer.new()
	list_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	side_vb.add_child(list_scroll)

	var list_vb := VBoxContainer.new()
	list_vb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	list_vb.add_theme_constant_override("separation", 10)
	list_scroll.add_child(list_vb)

	for c in PLAYABLE_COUNTRIES:
		var cid: String = str(c["id"])
		var cname: String = str(c["name"])
		var csum: String = str(c["summary"])
		var ccol := ThemePalette.safe_color(str(c["color"]))

		var card := PanelContainer.new()
		card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.BG_PAPER, ccol, 10, 10))
		list_vb.add_child(card)
		card_panels[cid] = card

		var cv := VBoxContainer.new()
		cv.add_theme_constant_override("separation", 6)
		card.add_child(cv)

		var row_hdr := HBoxContainer.new()
		row_hdr.add_theme_constant_override("separation", 8)
		cv.add_child(row_hdr)

		var lbl_name := Label.new()
		lbl_name.text = "%s (%s)" % [cname, cid]
		lbl_name.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		ThemePalette.style_label(lbl_name, 19, ccol)
		row_hdr.add_child(lbl_name)

		var btn_focus := Button.new()
		btn_focus.text = "Ver"
		btn_focus.pressed.connect(func(): _preview_country(cid))
		ThemePalette.style_button(btn_focus, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 14)
		row_hdr.add_child(btn_focus)

		var lbl_desc := Label.new()
		lbl_desc.text = csum
		lbl_desc.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(lbl_desc, 13, ThemePalette.TEXT_MUTED)
		cv.add_child(lbl_desc)

		var btn_play := Button.new()
		btn_play.text = "Jugar en %s" % cname
		btn_play.pressed.connect(func(): _start_country(cid))
		ThemePalette.style_button(btn_play, ccol, ThemePalette.TEXT_LIGHT, 15)
		cv.add_child(btn_play)

	var detail_card := PanelContainer.new()
	detail_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_ALT, ThemePalette.BORDER_CRISP, 10, 10))
	side_vb.add_child(detail_card)

	var dv := VBoxContainer.new()
	dv.add_theme_constant_override("separation", 6)
	detail_card.add_child(dv)

	detail_lbl = Label.new()
	detail_lbl.text = "Navega por el mapa 3D o pulsa un país para enfocarlo."
	detail_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(detail_lbl, 14, ThemePalette.TEXT_PRIMARY)
	dv.add_child(detail_lbl)

	btn_confirm = Button.new()
	btn_confirm.text = "Comenzar en país seleccionado"
	btn_confirm.visible = false
	btn_confirm.pressed.connect(func():
		if not selected_cid.is_empty():
			_start_country(selected_cid)
	)
	ThemePalette.style_button(btn_confirm, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 15)
	dv.add_child(btn_confirm)

	status_lbl = Label.new()
	status_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	status_lbl.text = "Arrastra para mover · Pellizca o usa +/- para zoom."
	ThemePalette.style_label(status_lbl, 13, ThemePalette.TEXT_MUTED)
	side_vb.add_child(status_lbl)

	# Contenedor intermedio para evitar redimensionamiento brusco de SubViewportContainer en HBoxContainer.
	var map_wrap := Control.new()
	map_wrap.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	map_wrap.size_flags_vertical = Control.SIZE_EXPAND_FILL
	body.add_child(map_wrap)

	map_view = MapView3DScript.new()
	map_view.preview_mode = true
	map_view.set_anchors_preset(Control.PRESET_FULL_RECT)
	map_view.connect("country_tapped", Callable(self, "_on_country_tapped"))
	map_view.connect("glb_status_changed", Callable(self, "_on_glb_status"))
	map_wrap.add_child(map_view)

func _find_country_info(cid: String) -> Dictionary:
	for c in PLAYABLE_COUNTRIES:
		if str(c["id"]) == cid:
			return c
	return {}

func _preview_country(cid: String) -> void:
	var info := _find_country_info(cid)
	if info.is_empty():
		return
	selected_cid = cid
	map_view.focus_country_by_id(cid)
	map_view.set_preview_highlight(cid)
	for k in card_panels.keys():
		var p: PanelContainer = card_panels[k]
		var cinfo := _find_country_info(str(k))
		var base_col := ThemePalette.safe_color(str(cinfo.get("color", "#64748B")))
		var bg := ThemePalette.SURFACE_ALT if str(k) == cid else ThemePalette.BG_PAPER
		p.add_theme_stylebox_override("panel", ThemePalette.make_card_style(bg, base_col, 10, 10))
	detail_lbl.text = "%s seleccionado.\n%s\nPulsa el botón o toca de nuevo el país en el mapa." % [
		str(info["name"]),
		str(info["summary"]),
	]
	btn_confirm.text = "Iniciar en %s" % str(info["name"])
	btn_confirm.visible = true

func _on_country_tapped(cid: String, cname: String) -> void:
	var info := _find_country_info(cid)
	if info.is_empty():
		status_lbl.text = "%s — aún no jugable. Elige México, Argentina o Colombia." % (cname if not cname.is_empty() else cid)
		return
	if selected_cid == cid:
		_start_country(cid)
	else:
		_preview_country(cid)

func _on_glb_status(msg: String) -> void:
	status_lbl.text = msg

func _start_country(country_id: String) -> void:
	if GameBridge.start_country(country_id):
		NavigationManager.go_to(NavigationManager.SCREEN_PARTY_SETUP)
	else:
		status_lbl.text = "No se pudo iniciar %s: verifica que la biblioteca Rust GDExtension esté compilada." % country_id
