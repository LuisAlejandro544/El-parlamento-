extends Control
## Pantalla del Parlamento: hemiciclo, votaciones nominales y coaliciones.
##
## Propósito y lógica:
## - Muestra el gráfico de hemiciclo (`hemicycle_chart.gd`) con los escaños
##   reales calculados por D'Hondt desde el porcentaje de apoyo estatal.
## - Lista los proyectos en trámite (Comisión -> Debate -> Votación Nominal ->
##   Despacho Presidencial) permitiendo adelantar sesión extraordinaria.
## - Permite negociar coaliciones y acuerdos con otros partidos (controlados por
##   IA Lua 5.5.1) y visualizar legisladores generados con retrato SVG.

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

	var hemi_card := PanelContainer.new()
	hemi_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 14, 16))
	vb.add_child(hemi_card)

	var hv := VBoxContainer.new()
	hv.add_theme_constant_override("separation", 8)
	hemi_card.add_child(hv)

	var h_title := Label.new()
	h_title.text = "Composición Parlamentaria"
	ThemePalette.style_label(h_title, 26, ThemePalette.HEADER_NAVY)
	hv.add_child(h_title)

	hemicycle = HemicycleScript.new()
	hemicycle.custom_minimum_size = Vector2(0, 240)
	hv.add_child(hemicycle)

	seat_summary_lbl = Label.new()
	seat_summary_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(seat_summary_lbl, 19, ThemePalette.TEXT_MUTED)
	hv.add_child(seat_summary_lbl)

	status_lbl = Label.new()
	status_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(status_lbl, 20, ThemePalette.ACCENT_BLUE)
	vb.add_child(status_lbl)

	# Proyectos en trámite
	var b_card := PanelContainer.new()
	b_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 14, 16))
	vb.add_child(b_card)
	bills_box = VBoxContainer.new()
	bills_box.add_theme_constant_override("separation", 10)
	b_card.add_child(bills_box)

	# Bancadas y negociación de coaliciones
	var c_card := PanelContainer.new()
	c_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 14, 16))
	vb.add_child(c_card)
	coalition_box = VBoxContainer.new()
	coalition_box.add_theme_constant_override("separation", 10)
	c_card.add_child(coalition_box)

func _refresh(_summary: Dictionary) -> void:
	var full := GameBridge.cached_full_state
	var country: Dictionary = full.get("country", {})
	var parties: Array = full.get("parties", [])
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
	bt.text = "Proyectos de Ley en Trámite"
	ThemePalette.style_label(bt, 24, ThemePalette.HEADER_NAVY)
	bills_box.add_child(bt)

	var active_bills: Array = full.get("active_bills", [])
	if active_bills.is_empty():
		var empty := Label.new()
		empty.text = "No hay proyectos activos. Redacta o reforma una ley en la pestaña Leyes."
		empty.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(empty, 19, ThemePalette.TEXT_MUTED)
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
			ThemePalette.style_label(l1, 21, ThemePalette.TEXT_PRIMARY)
			bv.add_child(l1)

			var l2 := Label.new()
			l2.text = "Proyección Sí: %.0f%% · Fiscal: %+.2f%% PIB · %s" % [
				float(b.get("projected_yes_pct", 0.0)),
				float(b.get("fiscal_impact_gdp_pct", 0.0)),
				str(b.get("last_resolution_note", "")),
			]
			l2.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
			ThemePalette.style_label(l2, 18, ThemePalette.TEXT_MUTED)
			bv.add_child(l2)

			var btn_adv := Button.new()
			btn_adv.text = "Adelantar etapa parlamentaria"
			btn_adv.pressed.connect(func():
				var res := GameBridge.force_advance_bill(bid)
				status_lbl.text = "Etapa actualizada." if not res.begins_with("ERR:") else res.substr(4)
			)
			ThemePalette.style_button(btn_adv, ThemePalette.ACCENT_BLUE, ThemePalette.TEXT_LIGHT, 20)
			bv.add_child(btn_adv)

	# Lista de bancadas para coaliciones con retrato SVG de sus líderes
	for ch in coalition_box.get_children():
		ch.queue_free()
	var ct := Label.new()
	ct.text = "Negociación de Alianzas y Bancadas"
	ThemePalette.style_label(ct, 24, ThemePalette.HEADER_NAVY)
	coalition_box.add_child(ct)

	for p in parties:
		if bool(p.get("is_player", false)):
			continue
		var pid := str(p.get("id", ""))
		var col_hex := str(p.get("color_hex", "#596673"))
		var leader: Dictionary = p.get("leader", {})
		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 12)
		coalition_box.add_child(row)

		var tex := TextureRect.new()
		tex.custom_minimum_size = Vector2(72, 72)
		tex.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
		tex.texture = GameBridge.get_portrait_texture(
			int(leader.get("seed", 1)),
			str(leader.get("gender", "Masculine")),
			int(leader.get("age", 48)),
			col_hex,
			96
		)
		row.add_child(tex)

		var info := Label.new()
		info.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		var rel := float(p.get("relation_with_player", 0.0)) * 100.0
		var coal_txt := " (Aliado)" if bool(p.get("in_coalition", false)) else ""
		info.text = "%s%s\n%s · Relación: %.0f%%" % [str(p.get("name", "")), coal_txt, str(leader.get("full_name", "")), rel]
		info.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(info, 19, ThemePalette.TEXT_PRIMARY)
		row.add_child(info)

		var btn_neg := Button.new()
		btn_neg.text = "Negociar"
		btn_neg.pressed.connect(func():
			status_lbl.text = GameBridge.negotiate_coalition(pid)
		)
		ThemePalette.style_button(btn_neg, Color(col_hex), ThemePalette.TEXT_LIGHT, 19)
		row.add_child(btn_neg)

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
