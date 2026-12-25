extends Control
## Pantalla de Gestión del Partido, Campañas y Discursos Públicos.
##
## Propósito y lógica:
## - Muestra la ficha del partido del jugador (retrato SVG del líder, fondos,
##   encuestas nacionales, escaños e ideología).
## - Permite programar campañas en cualquier estado real (mitin, TV/radio,
##   puerta a puerta, debate público o gira estatal).
## - Permite pronunciar discursos públicos configurando tema, tono y estado objetivo.

var header_card_lbl: Label
var leader_tex: TextureRect
var state_opt: OptionButton
var kind_opt: OptionButton
var topic_opt: OptionButton
var tone_opt: OptionButton
var days_spin: SpinBox
var feedback_lbl: Label
var campaigns_list: VBoxContainer

func _ready() -> void:
	_build_ui()
	GameBridge.connect("state_updated", Callable(self, "_refresh"))
	_refresh(GameBridge.cached_summary)

func _build_ui() -> void:
	var scroll := ScrollContainer.new()
	scroll.set_anchors_preset(Control.PRESET_FULL_RECT)
	add_child(scroll)

	var m := MarginContainer.new()
	m.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	m.add_theme_constant_override("margin_left", 20)
	m.add_theme_constant_override("margin_right", 20)
	m.add_theme_constant_override("margin_top", 20)
	m.add_theme_constant_override("margin_bottom", 24)
	scroll.add_child(m)

	var vb := VBoxContainer.new()
	vb.add_theme_constant_override("separation", 16)
	m.add_child(vb)

	# Tarjeta del partido y dirigente SVG
	var top_card := PanelContainer.new()
	top_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 14, 16))
	vb.add_child(top_card)

	var h := HBoxContainer.new()
	h.add_theme_constant_override("separation", 16)
	top_card.add_child(h)

	leader_tex = TextureRect.new()
	leader_tex.custom_minimum_size = Vector2(120, 120)
	leader_tex.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	h.add_child(leader_tex)

	header_card_lbl = Label.new()
	header_card_lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	header_card_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(header_card_lbl, 21, ThemePalette.TEXT_PRIMARY)
	h.add_child(header_card_lbl)

	# Programador de campañas
	var camp_card := PanelContainer.new()
	camp_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 14, 16))
	vb.add_child(camp_card)

	var cv := VBoxContainer.new()
	cv.add_theme_constant_override("separation", 10)
	camp_card.add_child(cv)

	var c_title := Label.new()
	c_title.text = "Programar Campaña en el Calendario"
	ThemePalette.style_label(c_title, 24, ThemePalette.HEADER_NAVY)
	cv.add_child(c_title)

	state_opt = OptionButton.new()
	for st in GameBridge.cached_full_state.get("states", []):
		state_opt.add_item("%s (%s)" % [str(st.get("name", "")), str(st.get("id", ""))])
		state_opt.set_item_metadata(state_opt.item_count - 1, str(st.get("id", "")))
	cv.add_child(state_opt)

	kind_opt = OptionButton.new()
	for item in [
		["rally", "Mitin ciudadano ($180k)"],
		["tv_spot", "Pauta en TV y radio ($340k)"],
		["door_to_door", "Recorrido puerta a puerta ($120k)"],
		["debate", "Foro / Debate público ($240k)"],
		["tour", "Gira estatal intensiva ($420k)"],
	]:
		kind_opt.add_item(item[1])
		kind_opt.set_item_metadata(kind_opt.item_count - 1, item[0])
	cv.add_child(kind_opt)

	var day_row := HBoxContainer.new()
	cv.add_child(day_row)
	var d_lbl := Label.new()
	d_lbl.text = "Realizar en (días): "
	ThemePalette.style_label(d_lbl, 20, ThemePalette.TEXT_MUTED)
	day_row.add_child(d_lbl)
	days_spin = SpinBox.new()
	days_spin.min_value = 1
	days_spin.max_value = 60
	days_spin.value = 3
	day_row.add_child(days_spin)

	var btn_sched := Button.new()
	btn_sched.text = "Agendar Campaña"
	btn_sched.pressed.connect(_on_schedule_campaign)
	ThemePalette.style_button(btn_sched, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 22)
	cv.add_child(btn_sched)

	# Discursos públicos
	var sp_card := PanelContainer.new()
	sp_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 14, 16))
	vb.add_child(sp_card)

	var sv := VBoxContainer.new()
	sv.add_theme_constant_override("separation", 10)
	sp_card.add_child(sv)

	var s_title := Label.new()
	s_title.text = "Pronunciar Discurso Público"
	ThemePalette.style_label(s_title, 24, ThemePalette.HEADER_NAVY)
	sv.add_child(s_title)

	topic_opt = OptionButton.new()
	for t in [
		["economia", "Economía y Empleo"],
		["social", "Salud y Bienestar Social"],
		["seguridad", "Seguridad Ciudadana"],
		["ambiente", "Transición Energética y Clima"],
		["derechos", "Derechos Civiles y Transparencia"],
		["federalismo", "Autonomía Estatal/Provincial"],
	]:
		topic_opt.add_item(t[1])
		topic_opt.set_item_metadata(topic_opt.item_count - 1, t[0])
	sv.add_child(topic_opt)

	tone_opt = OptionButton.new()
	for tn in [
		["moderado", "Tono Moderado"],
		["firme", "Tono Firme"],
		["tecnico", "Tono Técnico"],
		["emocional", "Tono Emocional"],
	]:
		tone_opt.add_item(tn[1])
		tone_opt.set_item_metadata(tone_opt.item_count - 1, tn[0])
	sv.add_child(tone_opt)

	var btn_speak := Button.new()
	btn_speak.text = "Emitir Mensaje Nacional"
	btn_speak.pressed.connect(_on_deliver_speech)
	ThemePalette.style_button(btn_speak, ThemePalette.ACCENT_OCHRE, ThemePalette.TEXT_LIGHT, 22)
	sv.add_child(btn_speak)

	feedback_lbl = Label.new()
	feedback_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(feedback_lbl, 20, ThemePalette.ACCENT_BLUE)
	vb.add_child(feedback_lbl)

	# Agenda de campañas recientes
	var hist_card := PanelContainer.new()
	hist_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 14, 16))
	vb.add_child(hist_card)
	campaigns_list = VBoxContainer.new()
	campaigns_list.add_theme_constant_override("separation", 6)
	hist_card.add_child(campaigns_list)

func _on_schedule_campaign() -> void:
	if state_opt.item_count == 0:
		return
	var sid := str(state_opt.get_item_metadata(state_opt.selected))
	var kind := str(kind_opt.get_item_metadata(kind_opt.selected))
	var res := GameBridge.schedule_campaign(sid, kind, int(days_spin.value))
	feedback_lbl.text = "Campaña agendada correctamente." if not res.begins_with("ERR:") else res.substr(4)

func _on_deliver_speech() -> void:
	var topic := str(topic_opt.get_item_metadata(topic_opt.selected))
	var tone := str(tone_opt.get_item_metadata(tone_opt.selected))
	var res := GameBridge.deliver_speech(topic, tone, "")
	feedback_lbl.text = res

func _refresh(_summary: Dictionary) -> void:
	var full := GameBridge.cached_full_state
	var pid := str(full.get("player_party_id", ""))
	for p in full.get("parties", []):
		if str(p.get("id", "")) == pid:
			var leader: Dictionary = p.get("leader", {})
			leader_tex.texture = GameBridge.get_portrait_texture(
				int(leader.get("seed", 1)),
				str(leader.get("gender", "Masculine")),
				int(leader.get("age", 44)),
				str(p.get("color_hex", "#235382")),
				140
			)
			header_card_lbl.text = "%s (%s)\nDirigente: %s\nApoyo Nacional: %.1f%%\nFondos: $%.2fM · Ingreso mensual: $%.0fk\nCurules: %d Dip. / %d Sen." % [
				str(p.get("name", "")),
				str(p.get("acronym", "")),
				str(leader.get("full_name", "")),
				float(p.get("national_support", 0.0)),
				float(p.get("funds", 0.0)) / 1000000.0,
				float(p.get("monthly_income", 0.0)) / 1000.0,
				int(p.get("lower_seats", 0)),
				int(p.get("upper_seats", 0)),
			]
			break

	for ch in campaigns_list.get_children():
		ch.queue_free()
	var h := Label.new()
	h.text = "Agenda de Campañas Recientes"
	ThemePalette.style_label(h, 22, ThemePalette.HEADER_NAVY)
	campaigns_list.add_child(h)

	var camps: Array = full.get("campaigns", [])
	var shown := 0
	for i in range(camps.size() - 1, -1, -1):
		var c: Dictionary = camps[i]
		if str(c.get("party_id", "")) != pid:
			continue
		var st_lbl := "Realizada" if bool(c.get("completed", false)) else "Día %d" % int(c.get("scheduled_day", 0))
		var row_lbl := Label.new()
		row_lbl.text = "• %s [%s] (+%.1f%% est.)" % [str(c.get("title", "")), st_lbl, float(c.get("expected_boost", 0.0))]
		row_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(row_lbl, 19, ThemePalette.TEXT_MUTED)
		campaigns_list.add_child(row_lbl)
		shown += 1
		if shown >= 8:
			break
	if shown == 0:
		var empty := Label.new()
		empty.text = "Aún no tienes campañas programadas."
		ThemePalette.style_label(empty, 19, ThemePalette.TEXT_MUTED)
		campaigns_list.add_child(empty)
