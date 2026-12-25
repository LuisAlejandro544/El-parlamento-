extends Control
## Pantalla horizontal del Mapa Político Mundial y Estatal en tiempo real.
##
## Propósito y lógica:
## - Integra `WorldMap3DView` en pantalla ancha con barra de controles compacta.
## - En formato horizontal (1280×720), el inspector estatal se acopla como panel lateral
##   derecho para que el mapa 3D siga visible mientras revisas encuestas o haces campaña.

const WorldMap3DViewScript := preload("res://scripts/components/world_map_3d_view.gd")

var map_view: Control
var info_popup: PanelContainer
var popup_title: Label
var popup_body: Label
var country_banner: Label
var selected_sid: String = ""

func _ready() -> void:
	_build_ui()
	GameBridge.connect("state_updated", Callable(self, "_on_state_updated"))

func _exit_tree() -> void:
	if GameBridge.is_connected("state_updated", Callable(self, "_on_state_updated")):
		GameBridge.disconnect("state_updated", Callable(self, "_on_state_updated"))

func _build_ui() -> void:
	var vb := VBoxContainer.new()
	vb.set_anchors_preset(Control.PRESET_FULL_RECT)
	vb.add_theme_constant_override("separation", 0)
	add_child(vb)

	# Barra compacta de capas, vista 3D y zoom
	var toolbar := PanelContainer.new()
	toolbar.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 0, 6))
	vb.add_child(toolbar)

	var tb := HBoxContainer.new()
	tb.add_theme_constant_override("separation", 8)
	toolbar.add_child(tb)

	var btn_focus_c := Button.new()
	btn_focus_c.text = "País"
	ThemePalette.style_button(btn_focus_c, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 15)
	btn_focus_c.pressed.connect(func(): map_view.focus_active_country())
	tb.add_child(btn_focus_c)

	var btn_world := Button.new()
	btn_world.text = "Mundo"
	ThemePalette.style_button(btn_world, ThemePalette.HEADER_NAVY_ALT, ThemePalette.TEXT_LIGHT, 15)
	btn_world.pressed.connect(func(): map_view.focus_world())
	tb.add_child(btn_world)

	var btn_tilt := Button.new()
	btn_tilt.text = "3D"
	btn_tilt.custom_minimum_size = Vector2(52, 34)
	ThemePalette.style_button(btn_tilt, ThemePalette.ACCENT_OCHRE, ThemePalette.TEXT_LIGHT, 15)
	btn_tilt.pressed.connect(func():
		var is_3d: bool = map_view.toggle_tilt()
		btn_tilt.text = "2D" if is_3d else "3D"
	)
	tb.add_child(btn_tilt)

	var btn_mode := Button.new()
	btn_mode.text = "Capa: Líder"
	ThemePalette.style_button(btn_mode, ThemePalette.ACCENT_BLUE, ThemePalette.TEXT_LIGHT, 15)
	btn_mode.pressed.connect(func():
		if map_view.overlay_mode == "leading_party":
			map_view.overlay_mode = "player_heatmap"
			btn_mode.text = "Capa: Tu Apoyo"
		elif map_view.overlay_mode == "player_heatmap":
			map_view.overlay_mode = "political"
			btn_mode.text = "Capa: Político"
		else:
			map_view.overlay_mode = "leading_party"
			btn_mode.text = "Capa: Líder"
		map_view.refresh_political_overlay()
	)
	tb.add_child(btn_mode)

	country_banner = Label.new()
	country_banner.text = "Toca una malla 3D de estado/provincia para ver encuestas"
	country_banner.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	country_banner.clip_text = true
	ThemePalette.style_label(country_banner, 15, ThemePalette.HEADER_NAVY)
	tb.add_child(country_banner)

	var btn_zi := Button.new()
	btn_zi.text = "+"
	btn_zi.custom_minimum_size = Vector2(40, 34)
	ThemePalette.style_button(btn_zi, ThemePalette.HEADER_NAVY, ThemePalette.TEXT_LIGHT, 18)
	btn_zi.pressed.connect(func(): map_view.zoom_by(1.3))
	tb.add_child(btn_zi)

	var btn_zo := Button.new()
	btn_zo.text = "-"
	btn_zo.custom_minimum_size = Vector2(40, 34)
	ThemePalette.style_button(btn_zo, ThemePalette.HEADER_NAVY, ThemePalette.TEXT_LIGHT, 18)
	btn_zo.pressed.connect(func(): map_view.zoom_by(0.75))
	tb.add_child(btn_zo)

	# Contenedor horizontal: mapa 3D ancho + panel lateral derecho de inspección
	var split := HBoxContainer.new()
	split.size_flags_vertical = Control.SIZE_EXPAND_FILL
	split.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	split.add_theme_constant_override("separation", 0)
	vb.add_child(split)

	var map_wrap := Control.new()
	map_wrap.size_flags_vertical = Control.SIZE_EXPAND_FILL
	map_wrap.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	split.add_child(map_wrap)

	map_view = WorldMap3DViewScript.new()
	map_view.set_anchors_preset(Control.PRESET_FULL_RECT)
	map_view.connect("state_selected", Callable(self, "_on_state_selected"))
	map_view.connect("country_tapped", Callable(self, "_on_country_tapped"))
	map_view.connect("glb_status_changed", Callable(self, "_on_glb_status"))
	map_wrap.add_child(map_view)

	info_popup = PanelContainer.new()
	info_popup.visible = false
	info_popup.custom_minimum_size = Vector2(360, 0)
	info_popup.size_flags_vertical = Control.SIZE_EXPAND_FILL
	info_popup.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.HEADER_NAVY, 0, 14))
	split.add_child(info_popup)

	var pv := VBoxContainer.new()
	pv.add_theme_constant_override("separation", 10)
	info_popup.add_child(pv)

	var p_hdr := HBoxContainer.new()
	pv.add_child(p_hdr)

	popup_title = Label.new()
	popup_title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	popup_title.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(popup_title, 21, ThemePalette.HEADER_NAVY)
	p_hdr.add_child(popup_title)

	var btn_close := Button.new()
	btn_close.text = "X"
	ThemePalette.style_button(btn_close, ThemePalette.SURFACE_ALT, ThemePalette.TEXT_PRIMARY, 15)
	btn_close.pressed.connect(func(): info_popup.visible = false)
	p_hdr.add_child(btn_close)

	var body_scroll := ScrollContainer.new()
	body_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	pv.add_child(body_scroll)

	popup_body = Label.new()
	popup_body.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	popup_body.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(popup_body, 15, ThemePalette.TEXT_MUTED)
	body_scroll.add_child(popup_body)

	var btn_camp := Button.new()
	btn_camp.text = "Mitin rápido ($180k)"
	ThemePalette.style_button(btn_camp, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 16)
	btn_camp.pressed.connect(func():
		if not selected_sid.is_empty():
			var res := GameBridge.schedule_campaign(selected_sid, "rally", 1)
			country_banner.text = "Campaña programada" if not res.begins_with("ERR:") else res.substr(4)
	)
	pv.add_child(btn_camp)

	var btn_speech := Button.new()
	btn_speech.text = "Dar discurso aquí"
	ThemePalette.style_button(btn_speech, ThemePalette.ACCENT_OCHRE, ThemePalette.TEXT_LIGHT, 16)
	btn_speech.pressed.connect(func():
		if not selected_sid.is_empty():
			var msg := GameBridge.deliver_speech("economia", "firme", selected_sid)
			country_banner.text = msg
			_update_popup_details(selected_sid)
	)
	pv.add_child(btn_speech)

func _on_state_updated(_summary: Dictionary) -> void:
	if map_view != null and is_instance_valid(map_view):
		map_view.refresh_political_overlay()
	if info_popup != null and info_popup.visible and not selected_sid.is_empty():
		_update_popup_details(selected_sid)

func _on_glb_status(message: String) -> void:
	country_banner.text = message

func _on_state_selected(state_id: String, state_name: String) -> void:
	selected_sid = state_id
	popup_title.text = state_name
	_update_popup_details(state_id)
	info_popup.visible = true

func _on_country_tapped(country_id: String, country_name: String) -> void:
	if country_id in ["MEX", "ARG", "COL"]:
		country_banner.text = "País jugable: %s (disponible en menú de inicio)" % country_name
	else:
		country_banner.text = "Mundo: %s (%s)" % [country_name, country_id]

func _update_popup_details(state_id: String) -> void:
	var full := GameBridge.cached_full_state
	var st_info := {}
	for s in full.get("states", []):
		if str(s.get("id", "")) == state_id:
			st_info = s
			break
	if st_info.is_empty():
		return
	var lines: Array[String] = []
	lines.append("Población: %d mil · Padrón: %d mil\nCurules: %d Dip. / %d Sen.\n" % [
		int(st_info.get("pop_k", 0)),
		int(st_info.get("registered_voters_k", 0)),
		int(st_info.get("lower_seats", 0)),
		int(st_info.get("upper_seats", 0)),
	])
	for p in full.get("parties", []):
		var sm: Dictionary = p.get("state_support", {})
		var pct := float(sm.get(state_id, 0.0))
		lines.append("• %s (%s): %.1f%%" % [str(p.get("name", "")), str(p.get("acronym", "")), pct])
	popup_body.text = "\n".join(lines)
