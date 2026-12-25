extends Control
## Pantalla horizontal del Poder Ejecutivo, Presidencia y Elecciones.
##
## Propósito y lógica:
## - Columna izquierda: ficha presidencial, indicadores macroeconómicos y despacho de firma/veto.
## - Columna derecha: boletín de noticias políticas en tiempo real.

var pres_tex: TextureRect
var pres_info_lbl: Label
var desk_box: VBoxContainer
var macro_lbl: Label
var news_box: VBoxContainer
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

	var left_scroll := ScrollContainer.new()
	left_scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	left_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	cols.add_child(left_scroll)

	var lv := VBoxContainer.new()
	lv.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	lv.add_theme_constant_override("separation", 10)
	left_scroll.add_child(lv)

	var p_card := PanelContainer.new()
	p_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 14))
	lv.add_child(p_card)

	var ph := HBoxContainer.new()
	ph.add_theme_constant_override("separation", 14)
	p_card.add_child(ph)

	pres_tex = TextureRect.new()
	pres_tex.custom_minimum_size = Vector2(92, 92)
	pres_tex.expand_mode = TextureRect.EXPAND_IGNORE_SIZE
	pres_tex.stretch_mode = TextureRect.STRETCH_KEEP_ASPECT_CENTERED
	ph.add_child(pres_tex)

	pres_info_lbl = Label.new()
	pres_info_lbl.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	pres_info_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(pres_info_lbl, 16, ThemePalette.TEXT_PRIMARY)
	ph.add_child(pres_info_lbl)

	status_lbl = Label.new()
	status_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(status_lbl, 16, ThemePalette.ACCENT_BLUE)
	lv.add_child(status_lbl)

	var d_card := PanelContainer.new()
	d_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 14))
	lv.add_child(d_card)
	desk_box = VBoxContainer.new()
	desk_box.add_theme_constant_override("separation", 8)
	d_card.add_child(desk_box)

	var ind_card := PanelContainer.new()
	ind_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 14))
	lv.add_child(ind_card)
	var iv := VBoxContainer.new()
	iv.add_theme_constant_override("separation", 6)
	ind_card.add_child(iv)
	var it := Label.new()
	it.text = "Indicadores del País"
	ThemePalette.style_label(it, 19, ThemePalette.HEADER_NAVY)
	iv.add_child(it)
	macro_lbl = Label.new()
	macro_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(macro_lbl, 15, ThemePalette.TEXT_MUTED)
	iv.add_child(macro_lbl)

	# Derecha: boletín de noticias
	var right_scroll := ScrollContainer.new()
	right_scroll.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	right_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	cols.add_child(right_scroll)

	var n_card := PanelContainer.new()
	n_card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	n_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 14))
	right_scroll.add_child(n_card)
	news_box = VBoxContainer.new()
	news_box.add_theme_constant_override("separation", 8)
	n_card.add_child(news_box)

func _refresh(_summary: Dictionary) -> void:
	var full := GameBridge.cached_full_state
	var pres: Dictionary = full.get("president", {})
	var leader: Dictionary = pres.get("leader", {})
	var color_hex := str(leader.get("svg_color", "#235382"))
	pres_tex.texture = GameBridge.get_portrait_texture(
		int(leader.get("seed", 1)),
		str(leader.get("gender", "Masculine")),
		int(leader.get("age", 52)),
		color_hex,
		120
	)
	var days_left := int(pres.get("next_election_day", 365)) - int(full.get("day", 0))
	pres_info_lbl.text = "Presidencia de la República\n%s\nAprobación: %.1f%% · Elección en %d días\nPromulgadas: %d · Vetos: %d" % [
		str(leader.get("full_name", "")),
		float(pres.get("approval_rating", 50.0)),
		max(days_left, 0),
		int(pres.get("laws_signed", 0)),
		int(pres.get("vetoes_issued", 0)),
	]

	var ind: Dictionary = full.get("indicators", {})
	macro_lbl.text = "PIB: %.2f%% · Inflación: %.2f%% · Desempleo: %.1f%%\nFiscal: %+.2f%% PIB · Igualdad: %.1f · Ambiente: %.1f\nConfianza: %.1f · Seguridad: %.1f" % [
		float(ind.get("gdp_growth", 0.0)),
		float(ind.get("inflation", 0.0)),
		float(ind.get("unemployment", 0.0)),
		float(ind.get("fiscal_balance_pct", 0.0)),
		float(ind.get("equality_index", 0.0)),
		float(ind.get("environment_index", 0.0)),
		float(ind.get("institutional_trust", 0.0)),
		float(ind.get("security_index", 0.0)),
	]

	for ch in desk_box.get_children():
		ch.queue_free()
	var dt := Label.new()
	dt.text = "Despacho Presidencial (Firma o Veto)"
	ThemePalette.style_label(dt, 19, ThemePalette.HEADER_NAVY)
	desk_box.add_child(dt)

	var waiting := 0
	for b in full.get("active_bills", []):
		if str(b.get("stage", "")) != "PresidentialDesk":
			continue
		waiting += 1
		var bid := str(b.get("id", ""))
		var lbl := Label.new()
		lbl.text = "• %s (aprobada en pleno)" % str(b.get("title", ""))
		lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(lbl, 15, ThemePalette.TEXT_PRIMARY)
		desk_box.add_child(lbl)

		var row := HBoxContainer.new()
		row.add_theme_constant_override("separation", 8)
		desk_box.add_child(row)

		var b_sign := Button.new()
		b_sign.text = "Promulgar"
		b_sign.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		b_sign.pressed.connect(func(): status_lbl.text = GameBridge.presidential_decision(bid, true))
		ThemePalette.style_button(b_sign, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 16)
		row.add_child(b_sign)

		var b_veto := Button.new()
		b_veto.text = "Vetar"
		b_veto.size_flags_horizontal = Control.SIZE_EXPAND_FILL
		b_veto.pressed.connect(func(): status_lbl.text = GameBridge.presidential_decision(bid, false))
		ThemePalette.style_button(b_veto, ThemePalette.ACCENT_RED, ThemePalette.TEXT_LIGHT, 16)
		row.add_child(b_veto)

	if waiting == 0:
		var none := Label.new()
		none.text = "No hay leyes esperando sanción presidencial."
		ThemePalette.style_label(none, 15, ThemePalette.TEXT_MUTED)
		desk_box.add_child(none)

	for ch in news_box.get_children():
		ch.queue_free()
	var nt := Label.new()
	nt.text = "Últimas Noticias Políticas"
	ThemePalette.style_label(nt, 19, ThemePalette.HEADER_NAVY)
	news_box.add_child(nt)

	var news_arr: Array = full.get("news", [])
	for i in range(min(news_arr.size(), 12)):
		var item: Dictionary = news_arr[i]
		var nl := Label.new()
		nl.text = "[%s · %s] %s\n%s" % [
			str(item.get("date_label", "")),
			str(item.get("category", "")),
			str(item.get("headline", "")),
			str(item.get("impact_summary", "")),
		]
		nl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(nl, 14, ThemePalette.TEXT_MUTED)
		news_box.add_child(nl)
