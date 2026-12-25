extends Control
## Pantalla horizontal de Gestión del Partido, Secretario General, Campañas y Discursos.
##
## Propósito y lógica:
## - Columna izquierda: ficha del partido con logotipo SVG de silueta de personas, 1 o 2
##   ideologías declaradas y tarjeta del Secretario General (nombre, edad, ocupación,
##   sueldo mensual e ideología) junto con la agenda reciente.
## - Columna derecha: programador de campañas y discursos públicos.

var logo_tex: TextureRect
var leader_tex: TextureRect
var sec_tex: TextureRect
var header_card_lbl: Label
var sec_card_lbl: Label
var state_opt: OptionButton
var kind_opt: OptionButton
var topic_opt: OptionButton
var tone_opt: OptionButton
var days_spin: SpinBox
var feedback_lbl: Label
var campaigns_list: VBoxContainer
var relations_list: VBoxContainer

func _ready() -> void:
	_build_ui()
	GameBridge.connect("state_updated", Callable(self, "_refresh"))
	_refresh(GameBridge.cached_summary)

func _exit_tree() -> void:
	if GameBridge.is_connected("state_updated", Callable(self, "_refresh")):
		GameBridge.disconnect("state_updated", Callable(self, "_refresh"))

func _build_ui() -> void:
	var m := MarginContainer.new()
	m.set_anchors_preset(Control.PRESET_FULL_RECT)
	m.add_theme_constant_override("margin_left", 16)
	m.add_theme_constant_override("margin_right", 16)
	m.add_theme_constant_override("margin_top", 12)
	m.add_theme_constant_override("margin_bottom", 12)
	add_child(m)

	var cols := HBoxContainer.new()
	cols.add_theme_constant_override("separation", 14)
	m.add_child(cols)

	# Columna izquierda: Partido + Secretario + Agenda
	var left_scroll := ScrollContainer.new()
	left_scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	left_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	cols.add_child(left_scroll)

	var lv := VBoxContainer.new()
	lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lv.add_theme_constant_override("separation", 12)
	left_scroll.add_child(lv)

	var top_card := PanelContainer.new()
	top_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 14))
	lv.add_child(top_card)

	var h := HBoxContainer.new()
	h.add_theme_constant_override("separation", 12)
	top_card.add_child(h)

	logo_tex = TextureRect.new()
	logo_tex.custom_minimum_size = Vector2(72, 72)
	logo_tex.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	logo_tex.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	h.add_child(logo_tex)

	header_card_lbl = Label.new()
	header_card_lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	header_card_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(header_card_lbl, 16, ThemePalette.TEXT_PRIMARY)
	h.add_child(header_card_lbl)

	leader_tex = TextureRect.new()
	leader_tex.custom_minimum_size = Vector2(68, 68)
	leader_tex.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	leader_tex.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	h.add_child(leader_tex)

	# Tarjeta del Secretario General (persona elegida o personalizada)
	var sec_card := PanelContainer.new()
	sec_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.ACCENT_BLUE, 12, 14))
	lv.add_child(sec_card)

	var sh := HBoxContainer.new()
	sh.add_theme_constant_override("separation", 12)
	sec_card.add_child(sh)

	sec_tex = TextureRect.new()
	sec_tex.custom_minimum_size = Vector2(74, 74)
	sec_tex.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	sec_tex.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	sh.add_child(sec_tex)

	sec_card_lbl = Label.new()
	sec_card_lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	sec_card_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(sec_card_lbl, 16, ThemePalette.TEXT_PRIMARY)
	sh.add_child(sec_card_lbl)

	var rel_card := PanelContainer.new()
	rel_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 14))
	lv.add_child(rel_card)
	relations_list = VBoxContainer.new()
	relations_list.add_theme_constant_override("separation", 6)
	rel_card.add_child(relations_list)

	var hist_card := PanelContainer.new()
	hist_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 14))
	lv.add_child(hist_card)
	campaigns_list = VBoxContainer.new()
	campaigns_list.add_theme_constant_override("separation", 5)
	hist_card.add_child(campaigns_list)

	# Columna derecha: Campañas y discursos
	var right_scroll := ScrollContainer.new()
	right_scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	right_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	cols.add_child(right_scroll)

	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 12)
	right_scroll.add_child(rv)

	var camp_card := PanelContainer.new()
	camp_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 14))
	rv.add_child(camp_card)

	var cv := VBoxContainer.new()
	cv.add_theme_constant_override("separation", 8)
	camp_card.add_child(cv)

	var c_title := Label.new()
	c_title.text = "Programar Campaña"
	ThemePalette.style_label(c_title, 20, ThemePalette.HEADER_NAVY)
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
		["door_to_door", "Puerta a puerta ($120k)"],
		["debate", "Foro / Debate público ($240k)"],
		["tour", "Gira estatal intensiva ($420k)"],
	]:
		kind_opt.add_item(item[1])
		kind_opt.set_item_metadata(kind_opt.item_count - 1, item[0])
	cv.add_child(kind_opt)

	var day_row := HBoxContainer.new()
	day_row.add_theme_constant_override("separation", 10)
	cv.add_child(day_row)
	var d_lbl := Label.new()
	d_lbl.text = "En (días):"
	ThemePalette.style_label(d_lbl, 16, ThemePalette.TEXT_MUTED)
	day_row.add_child(d_lbl)
	days_spin = SpinBox.new()
	days_spin.min_value = 1
	days_spin.max_value = 60
	days_spin.value = 3
	day_row.add_child(days_spin)

	var btn_sched := Button.new()
	btn_sched.text = "Agendar Campaña"
	btn_sched.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_sched.pressed.connect(_on_schedule_campaign)
	ThemePalette.style_button(btn_sched, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 17)
	day_row.add_child(btn_sched)

	var sp_card := PanelContainer.new()
	sp_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 14))
	rv.add_child(sp_card)

	var sv := VBoxContainer.new()
	sv.add_theme_constant_override("separation", 8)
	sp_card.add_child(sv)

	var s_title := Label.new()
	s_title.text = "Pronunciar Discurso Público"
	ThemePalette.style_label(s_title, 20, ThemePalette.HEADER_NAVY)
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
	ThemePalette.style_button(btn_speak, ThemePalette.ACCENT_OCHRE, ThemePalette.TEXT_LIGHT, 17)
	sv.add_child(btn_speak)

	feedback_lbl = Label.new()
	feedback_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(feedback_lbl, 16, ThemePalette.ACCENT_BLUE)
	rv.add_child(feedback_lbl)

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
			var col_hex := str(p.get("color_hex", "#235382"))
			var leader: Dictionary = p.get("leader", {})
			var sec_v: Variant = p.get("secretary", null)
			var sec: Dictionary = sec_v if (typeof(sec_v) == TYPE_DICTIONARY and not (sec_v as Dictionary).is_empty()) else leader

			logo_tex.texture = GameBridge.get_party_logo_texture(col_hex, 96)
			leader_tex.texture = GameBridge.get_mini_person_texture(
				int(leader.get("seed", 1)),
				str(leader.get("gender", "Masculine")),
				int(leader.get("age", 44)),
				col_hex,
				80
			)
			sec_tex.texture = GameBridge.get_portrait_texture(
				int(sec.get("seed", 1)),
				str(sec.get("gender", "Masculine")),
				int(sec.get("age", 40)),
				col_hex,
				96
			)

			var ideo_party := GameBridge.format_ideologies(
				str(p.get("primary_ideology", "centrismo")),
				p.get("secondary_ideology", null)
			)
			header_card_lbl.text = "%s (%s)\n%s\nApoyo: %.1f%% · Fondos: $%.2fM\nCurules: %d Dip. / %d Sen." % [
				str(p.get("name", "")),
				str(p.get("acronym", "")),
				ideo_party,
				float(p.get("national_support", 0.0)),
				float(p.get("funds", 0.0)) / 1000000.0,
				int(p.get("lower_seats", 0)),
				int(p.get("upper_seats", 0)),
			]

			var ideo_sec := GameBridge.format_ideologies(
				str(sec.get("ideology_primary", "centrismo")),
				sec.get("ideology_secondary", null)
			)
			sec_card_lbl.text = "Secretario General: %s (%d años)\nTrabajo: %s · Sueldo: $%.0f/mes\nIdeología: %s" % [
				str(sec.get("full_name", "")),
				int(sec.get("age", 40)),
				str(sec.get("occupation", "Político profesional")),
				float(sec.get("monthly_salary", 55000.0)),
				ideo_sec,
			]
			break

	for ch in relations_list.get_children():
		ch.queue_free()
	var rh := Label.new()
	rh.text = "Relaciones por Ideología"
	ThemePalette.style_label(rh, 19, ThemePalette.HEADER_NAVY)
	relations_list.add_child(rh)

	var rels: Array = GameBridge.get_party_relations(pid)
	if rels.is_empty():
		var re := Label.new()
		re.text = "Sin datos de relaciones."
		ThemePalette.style_label(re, 14, ThemePalette.TEXT_MUTED)
		relations_list.add_child(re)
	else:
		for r in rels:
			var r_val := float(r.get("relation", 0.0))
			var tier_txt := str(r.get("tier", GameBridge.relation_tier_label(r_val)))
			var tier_col := GameBridge.relation_tier_color(r_val)
			var row_p := HBoxContainer.new()
			row_p.add_theme_constant_override("separation", 8)
			relations_list.add_child(row_p)

			var r_logo := TextureRect.new()
			r_logo.custom_minimum_size = Vector2(36, 36)
			r_logo.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
			r_logo.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
			r_logo.texture = GameBridge.get_party_logo_texture(str(r.get("color_hex", "#596673")), 56)
			row_p.add_child(r_logo)

			var r_info := VBoxContainer.new()
			r_info.size_flags_horizontal = Control.SIZE_EXPAND_FILL
			r_info.add_theme_constant_override("separation", 1)
			row_p.add_child(r_info)

			var r_ideo := GameBridge.format_ideologies(
				str(r.get("primary_ideology", "centrismo")),
				r.get("secondary_ideology", null)
			)
			var r_lbl := Label.new()
			r_lbl.text = "%s (%s) — %s" % [str(r.get("name", "")), str(r.get("acronym", "")), r_ideo]
			r_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
			ThemePalette.style_label(r_lbl, 13, ThemePalette.TEXT_PRIMARY)
			r_info.add_child(r_lbl)

			var bar := ProgressBar.new()
			bar.min_value = -100.0
			bar.max_value = 100.0
			bar.value = r_val * 100.0
			bar.show_percentage = false
			bar.custom_minimum_size = Vector2(0, 8)
			r_info.add_child(bar)

			var r_badge := Label.new()
			var coal_mark := " ★" if bool(r.get("in_coalition", false)) else ""
			r_badge.text = "%s%s\n%+.0f%%" % [tier_txt, coal_mark, r_val * 100.0]
			r_badge.horizontal_alignment = HORIZONTAL_ALIGNMENT_RIGHT
			r_badge.custom_minimum_size = Vector2(82, 0)
			ThemePalette.style_label(r_badge, 13, tier_col)
			row_p.add_child(r_badge)

	for ch in campaigns_list.get_children():
		ch.queue_free()
	var h := Label.new()
	h.text = "Agenda de Campañas Recientes"
	ThemePalette.style_label(h, 19, ThemePalette.HEADER_NAVY)
	campaigns_list.add_child(h)

	var camps: Array = full.get("campaigns", [])
	var shown := 0
	for i in range(camps.size() - 1, -1, -1):
		var c: Dictionary = camps[i]
		if str(c.get("party_id", "")) != pid:
			continue
		var st_lbl := "Realizada" if bool(c.get("completed", false)) else "Día %d" % int(c.get("scheduled_day", 0))
		var row_lbl := Label.new()
		row_lbl.text = "• %s [%s] (+%.1f%%)" % [str(c.get("title", "")), st_lbl, float(c.get("expected_boost", 0.0))]
		row_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(row_lbl, 15, ThemePalette.TEXT_MUTED)
		campaigns_list.add_child(row_lbl)
		shown += 1
		if shown >= 8:
			break
	if shown == 0:
		var empty := Label.new()
		empty.text = "Aún no tienes campañas programadas."
		ThemePalette.style_label(empty, 15, ThemePalette.TEXT_MUTED)
		campaigns_list.add_child(empty)
