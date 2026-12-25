extends Control
## Pantalla horizontal del Parlamento: resoluciones con logotipos de siluetas de personas,
## hemiciclo y negociación de coaliciones.
##
## Propósito y lógica:
## - Columna izquierda: proyectos en trámite con bloques visuales A favor / Abstención / En contra
##   acompañados por los logotipos SVG de cada partido (silueta de grupo de personas coloreada),
##   inspirados en la referencia enviada por el usuario.
## - Columna derecha: gráfico de hemiciclo y lista de bancadas con logo + busto del líder.

const HemicycleScript := preload("res://scripts/components/hemicycle_chart.gd")

var hemicycle: Control
var seat_summary_lbl: Label
var bills_box: VBoxContainer
var coalition_box: VBoxContainer
var status_lbl: Label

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

	# Columna izquierda: Proyectos de ley y votación con siluetas de partidos
	var left_scroll := ScrollContainer.new()
	left_scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	left_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	cols.add_child(left_scroll)

	var lv := VBoxContainer.new()
	lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lv.add_theme_constant_override("separation", 10)
	left_scroll.add_child(lv)

	var b_card := PanelContainer.new()
	b_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 14))
	lv.add_child(b_card)
	bills_box = VBoxContainer.new()
	bills_box.add_theme_constant_override("separation", 10)
	b_card.add_child(bills_box)

	status_lbl = Label.new()
	status_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(status_lbl, 16, ThemePalette.ACCENT_BLUE)
	lv.add_child(status_lbl)

	# Columna derecha: Hemiciclo + Coaliciones
	var right_scroll := ScrollContainer.new()
	right_scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	right_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	cols.add_child(right_scroll)

	var rv := VBoxContainer.new()
	rv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	rv.add_theme_constant_override("separation", 10)
	right_scroll.add_child(rv)

	var hemi_card := PanelContainer.new()
	hemi_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 12))
	rv.add_child(hemi_card)

	var hv := VBoxContainer.new()
	hv.add_theme_constant_override("separation", 6)
	hemi_card.add_child(hv)

	var h_title := Label.new()
	h_title.text = "Composición Parlamentaria"
	ThemePalette.style_label(h_title, 20, ThemePalette.HEADER_NAVY)
	hv.add_child(h_title)

	hemicycle = HemicycleScript.new()
	hemicycle.custom_minimum_size = Vector2(0, 175)
	hv.add_child(hemicycle)

	seat_summary_lbl = Label.new()
	seat_summary_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(seat_summary_lbl, 14, ThemePalette.TEXT_MUTED)
	hv.add_child(seat_summary_lbl)

	var c_card := PanelContainer.new()
	c_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 12))
	rv.add_child(c_card)
	coalition_box = VBoxContainer.new()
	coalition_box.add_theme_constant_override("separation", 8)
	c_card.add_child(coalition_box)

func _refresh(_summary: Dictionary) -> void:
	var full := GameBridge.cached_full_state
	var country: Dictionary = full.get("country", {})
	var parties: Array = full.get("parties", [])
	var party_colors := {}
	for p in parties:
		party_colors[str(p.get("id", ""))] = str(p.get("color_hex", "#596673"))

	var lower_total := int(country.get("lower_house_seats", 100))
	hemicycle.set_data(parties, lower_total)

	var lines: Array[String] = []
	for p in parties:
		lines.append("%s (%s): %d Dip. | %d Sen. | %.1f%%" % [
			str(p.get("name", "")),
			str(p.get("acronym", "")),
			int(p.get("lower_seats", 0)),
			int(p.get("upper_seats", 0)),
			float(p.get("national_support", 0.0)),
		])
	seat_summary_lbl.text = "\n".join(lines)

	for ch in bills_box.get_children():
		ch.queue_free()
	var bt := Label.new()
	bt.text = "Resoluciones y Proyectos en Trámite"
	ThemePalette.style_label(bt, 20, ThemePalette.HEADER_NAVY)
	bills_box.add_child(bt)

	var active_bills: Array = full.get("active_bills", [])
	if active_bills.is_empty():
		var empty := Label.new()
		empty.text = "No hay proyectos activos. Redacta o reforma una ley en la pestaña Leyes."
		empty.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(empty, 16, ThemePalette.TEXT_MUTED)
		bills_box.add_child(empty)
	else:
		for b in active_bills:
			var bid := str(b.get("id", ""))
			var stage := str(b.get("stage", "Committee"))
			var panel := PanelContainer.new()
			panel.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.BG_PAPER, ThemePalette.BORDER_CRISP, 10, 12))
			bills_box.add_child(panel)

			var bv := VBoxContainer.new()
			bv.add_theme_constant_override("separation", 6)
			panel.add_child(bv)

			var l1 := Label.new()
			l1.text = "%s [%s]" % [str(b.get("title", "")), _stage_es(stage)]
			l1.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
			ThemePalette.style_label(l1, 18, ThemePalette.TEXT_PRIMARY)
			bv.add_child(l1)

			var l2 := Label.new()
			l2.text = "Proyección Sí: %.0f%% · Fiscal: %+.2f%% PIB · %s" % [
				float(b.get("projected_yes_pct", 0.0)),
				float(b.get("fiscal_impact_gdp_pct", 0.0)),
				str(b.get("last_resolution_note", "")),
			]
			l2.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
			ThemePalette.style_label(l2, 14, ThemePalette.TEXT_MUTED)
			bv.add_child(l2)

			# Barras visuales A favor / Abstención / En contra con logotipos de siluetas de personas
			var vote_groups := {"yes": [], "abstain": [], "no": []}
			var leg_votes: Array = b.get("legislator_votes", [])
			for v in leg_votes:
				var ch_v := str(v.get("choice", "abstain"))
				var vpid := str(v.get("party_id", ""))
				if vote_groups.has(ch_v) and not (vote_groups[ch_v] as Array).has(vpid):
					(vote_groups[ch_v] as Array).append(vpid)

			if not leg_votes.is_empty():
				bv.add_child(_build_vote_row("A favor", int(b.get("votes_yes", 0)), vote_groups["yes"], party_colors, ThemePalette.ACCENT_GREEN))
				bv.add_child(_build_vote_row("Abstención", int(b.get("votes_abstain", 0)), vote_groups["abstain"], party_colors, ThemePalette.TEXT_MUTED))
				bv.add_child(_build_vote_row("En contra", int(b.get("votes_no", 0)), vote_groups["no"], party_colors, ThemePalette.ACCENT_RED))

			var btn_adv := Button.new()
			btn_adv.text = "Adelantar etapa parlamentaria"
			btn_adv.pressed.connect(func():
				var res := GameBridge.force_advance_bill(bid)
				status_lbl.text = "Etapa actualizada." if not res.begins_with("ERR:") else res.substr(4)
			)
			ThemePalette.style_button(btn_adv, ThemePalette.ACCENT_BLUE, ThemePalette.TEXT_LIGHT, 16)
			bv.add_child(btn_adv)

	# Lista de bancadas con logo de silueta de personas + busto compacto del líder
	for ch in coalition_box.get_children():
		ch.queue_free()
	var ct := Label.new()
	ct.text = "Alianzas y Bancadas"
	ThemePalette.style_label(ct, 19, ThemePalette.HEADER_NAVY)
	coalition_box.add_child(ct)

	for p in parties:
		if bool(p.get("is_player", false)):
			continue
		var pid := str(p.get("id", ""))
		var col_hex := str(p.get("color_hex", "#596673"))
		var pcol := ThemePalette.safe_color(col_hex)
		var leader: Dictionary = p.get("leader", {})
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 8)
		coalition_box.add_child(row)

		var logo := TextureRect.new()
		logo.custom_minimum_size = Vector2(44, 44)
		logo.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		logo.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
		logo.texture = GameBridge.get_party_logo_texture(col_hex, 64)
		row.add_child(logo)

		var mini_p := TextureRect.new()
		mini_p.custom_minimum_size = Vector2(40, 40)
		mini_p.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		mini_p.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
		mini_p.texture = GameBridge.get_mini_person_texture(
			int(leader.get("seed", 1)),
			str(leader.get("gender", "Masculine")),
			int(leader.get("age", 48)),
			col_hex,
			56
		)
		row.add_child(mini_p)

		var info_vb := VBoxContainer.new()
		info_vb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		info_vb.add_theme_constant_override("separation", 2)
		row.add_child(info_vb)

		var info := Label.new()
		var rel_raw := float(p.get("relation_with_player", 0.0))
		var rel := rel_raw * 100.0
		var tier_txt := GameBridge.relation_tier_label(rel_raw)
		var tier_col := GameBridge.relation_tier_color(rel_raw)
		var coal_txt := " ★ Coalición" if bool(p.get("in_coalition", false)) else ""
		var ideo_txt := GameBridge.format_ideologies(
			str(p.get("primary_ideology", "centrismo")),
			p.get("secondary_ideology", null)
		)
		info.text = "%s%s\n%s" % [str(p.get("name", "")), coal_txt, ideo_txt]
		info.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(info, 13, ThemePalette.TEXT_PRIMARY)
		info_vb.add_child(info)

		var rel_row := HBoxContainer.new()
		rel_row.add_theme_constant_override("separation", 6)
		info_vb.add_child(rel_row)

		var rel_lbl := Label.new()
		rel_lbl.text = "%s (%+.0f%%)" % [tier_txt, rel]
		ThemePalette.style_label(rel_lbl, 12, tier_col)
		rel_row.add_child(rel_lbl)

		var rel_bar := ProgressBar.new()
		rel_bar.min_value = -100.0
		rel_bar.max_value = 100.0
		rel_bar.value = rel
		rel_bar.show_percentage = false
		rel_bar.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		rel_bar.custom_minimum_size = Vector2(0, 8)
		rel_row.add_child(rel_bar)

		var btn_neg := Button.new()
		btn_neg.text = "Reforzar" if bool(p.get("in_coalition", false)) else "Negociar"
		btn_neg.pressed.connect(func():
			status_lbl.text = GameBridge.negotiate_coalition(pid)
		)
		ThemePalette.style_button(btn_neg, pcol, ThemePalette.TEXT_LIGHT, 14)
		row.add_child(btn_neg)

func _build_vote_row(label_txt: String, count_val: int, pids: Array, party_colors: Dictionary, bar_color: Color) -> PanelContainer:
	var pc := PanelContainer.new()
	pc.add_theme_stylebox_override("panel", ThemePalette.make_card_style(bar_color.lightened(0.18), bar_color, 8, 6))
	var row := HBoxContainer.new()
	row.add_theme_constant_override("separation", 4)
	pc.add_child(row)

	for pid in pids:
		var ic := TextureRect.new()
		ic.custom_minimum_size = Vector2(28, 28)
		ic.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		ic.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
		ic.texture = GameBridge.get_party_logo_texture(str(party_colors.get(str(pid), "#596673")), 48)
		row.add_child(ic)

	var l := Label.new()
	l.text = label_txt
	l.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	l.horizontal_alignment = HORIZONTAL_ALIGNMENT_CENTER
	ThemePalette.style_label(l, 15, ThemePalette.TEXT_LIGHT)
	row.add_child(l)

	var cnt := Label.new()
	cnt.text = str(count_val) if count_val > 0 else "-"
	ThemePalette.style_label(cnt, 16, ThemePalette.TEXT_LIGHT)
	row.add_child(cnt)
	return pc

func _stage_es(stage: String) -> String:
	match stage:
		"Committee": return "Comisión"
		"FloorDebate": return "Debate en pleno"
		"RollCallVote": return "Votación nominal"
		"PresidentialDesk": return "Despacho presidencial"
		"Enacted": return "Promulgada"
		"Rejected": return "Rechazada"
		"Vetoed": return "Vetada"
		_: return stage
