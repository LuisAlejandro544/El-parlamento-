extends Control
## Pantalla de Leyes en Vigor y Editor / Reformador Legislativo (evaluado en Lua 5.5.1).
##
## Propósito y lógica:
## - Lista todas las leyes vigentes del país por área (impuestos, salud, educación,
##   trabajo, ambiente, seguridad, comercio, derechos, economía e institucional).
## - Permite abrir cualquier ley para editar/reformar sus cláusulas mediante sliders
##   o redactar un proyecto de ley nuevo.
## - Calcula en vivo el impacto fiscal, de crecimiento, igualdad, medio ambiente y
##   aprobación ejecutando `lua_scripts/law_effects.lua` desde Rust.

var laws_box: VBoxContainer
var editor_card: PanelContainer
var editor_title: LineEdit
var editor_summary: LineEdit
var editor_cat_lbl: Label
var clauses_box: VBoxContainer
var impact_lbl: Label
var feedback_lbl: Label
var supermaj_check: CheckBox

var editing_base_law_id: String = ""
var editing_category: String = "impuestos"
var editing_clauses: Array = []

func _ready() -> void:
	_build_ui()
	GameBridge.connect("state_updated", Callable(self, "_refresh_list"))
	_refresh_list(GameBridge.cached_summary)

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

	var header_row := HBoxContainer.new()
	vb.add_child(header_row)
	var title := Label.new()
	title.text = "Leyes y Reformas"
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ThemePalette.style_label(title, 28, ThemePalette.HEADER_NAVY)
	header_row.add_child(title)

	var btn_new := Button.new()
	btn_new.text = "+ Nueva Ley"
	btn_new.pressed.connect(_open_new_bill)
	ThemePalette.style_button(btn_new, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 20)
	header_row.add_child(btn_new)

	# Panel editor / reformador de ley
	editor_card = PanelContainer.new()
	editor_card.visible = false
	editor_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.ACCENT_BLUE, 14, 16))
	vb.add_child(editor_card)

	var ev := VBoxContainer.new()
	ev.add_theme_constant_override("separation", 10)
	editor_card.add_child(ev)

	editor_cat_lbl = Label.new()
	ThemePalette.style_label(editor_cat_lbl, 20, ThemePalette.ACCENT_BLUE)
	ev.add_child(editor_cat_lbl)

	editor_title = LineEdit.new()
	editor_title.placeholder_text = "Título del proyecto o reforma"
	ev.add_child(editor_title)

	editor_summary = LineEdit.new()
	editor_summary.placeholder_text = "Exposición de motivos breve"
	ev.add_child(editor_summary)

	clauses_box = VBoxContainer.new()
	clauses_box.add_theme_constant_override("separation", 8)
	ev.add_child(clauses_box)

	supermaj_check = CheckBox.new()
	supermaj_check.text = "Requiere mayoría calificada (2/3)"
	ev.add_child(supermaj_check)

	impact_lbl = Label.new()
	impact_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(impact_lbl, 19, ThemePalette.TEXT_PRIMARY)
	ev.add_child(impact_lbl)

	var act_row := HBoxContainer.new()
	act_row.add_theme_constant_override("separation", 10)
	ev.add_child(act_row)

	var btn_submit := Button.new()
	btn_submit.text = "Enviar al Parlamento"
	btn_submit.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	btn_submit.pressed.connect(_on_submit_bill)
	ThemePalette.style_button(btn_submit, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 22)
	act_row.add_child(btn_submit)

	var btn_cancel := Button.new()
	btn_cancel.text = "Cancelar"
	btn_cancel.pressed.connect(func(): editor_card.visible = false)
	ThemePalette.style_button(btn_cancel, ThemePalette.SURFACE_ALT, ThemePalette.TEXT_PRIMARY, 20)
	act_row.add_child(btn_cancel)

	feedback_lbl = Label.new()
	feedback_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(feedback_lbl, 20, ThemePalette.ACCENT_BLUE)
	vb.add_child(feedback_lbl)

	# Lista de leyes en vigor
	laws_box = VBoxContainer.new()
	laws_box.add_theme_constant_override("separation", 12)
	vb.add_child(laws_box)

func _refresh_list(_summary: Dictionary) -> void:
	for ch in laws_box.get_children():
		ch.queue_free()
	var laws: Array = GameBridge.cached_full_state.get("laws", [])
	for law in laws:
		var card := PanelContainer.new()
		card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 12, 14))
		laws_box.add_child(card)

		var lv := VBoxContainer.new()
		lv.add_theme_constant_override("separation", 6)
		card.add_child(lv)

		var t := Label.new()
		t.text = "%s (v%d)" % [str(law.get("title", "")), int(law.get("version", 1))]
		t.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(t, 22, ThemePalette.HEADER_NAVY)
		lv.add_child(t)

		var d := Label.new()
		d.text = "[%s] %s\nFiscal: %+.2f%% PIB · Crec: %+.2f%% · Aprob: %+.1f%%" % [
			str(law.get("category", "")).capitalize(),
			str(law.get("summary", "")),
			float(law.get("fiscal_impact_gdp_pct", 0.0)),
			float(law.get("growth_impact", 0.0)),
			float(law.get("approval_impact", 0.0)),
		]
		d.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(d, 18, ThemePalette.TEXT_MUTED)
		lv.add_child(d)

		var btn_edit := Button.new()
		btn_edit.text = "Editar y Proponer Reforma"
		btn_edit.pressed.connect(func(): _open_reform_editor(law))
		ThemePalette.style_button(btn_edit, ThemePalette.ACCENT_BLUE, ThemePalette.TEXT_LIGHT, 20)
		lv.add_child(btn_edit)

func _open_reform_editor(law: Dictionary) -> void:
	editing_base_law_id = str(law.get("id", ""))
	editing_category = str(law.get("category", "impuestos"))
	editor_cat_lbl.text = "Reforma a ley vigente · Categoría: %s" % editing_category.capitalize()
	editor_title.text = "Reforma: %s" % str(law.get("title", ""))
	editor_summary.text = str(law.get("summary", ""))
	editing_clauses = []
	for c in law.get("clauses", []):
		editing_clauses.append(c.duplicate(true))
	supermaj_check.button_pressed = false
	_rebuild_clause_controls()
	editor_card.visible = true

func _open_new_bill() -> void:
	editing_base_law_id = ""
	editing_category = "economia"
	editor_cat_lbl.text = "Nuevo proyecto de ley · Categoría: Economía"
	editor_title.text = "Ley de Fomento Productivo Regional"
	editor_summary.text = "Impulsa inversión estratégica e incentivos para estados con menor crecimiento."
	editing_clauses = [
		{"key": "public_investment", "label": "Inversión en Infraestructura", "value": 5.0, "min_value": 1.0, "max_value": 9.0, "step": 0.25, "unit": "% PIB"},
		{"key": "energy_subsidy", "label": "Subsidio Energético", "value": 1.5, "min_value": 0.0, "max_value": 5.0, "step": 0.25, "unit": "% PIB"},
	]
	supermaj_check.button_pressed = false
	_rebuild_clause_controls()
	editor_card.visible = true

func _rebuild_clause_controls() -> void:
	for ch in clauses_box.get_children():
		ch.queue_free()
	for i in range(editing_clauses.size()):
		var c: Dictionary = editing_clauses[i]
		var lbl := Label.new()
		lbl.text = "%s: %.2f %s" % [str(c.get("label", "")), float(c.get("value", 0.0)), str(c.get("unit", ""))]
		ThemePalette.style_label(lbl, 19, ThemePalette.TEXT_PRIMARY)
		clauses_box.add_child(lbl)

		var sl := HSlider.new()
		sl.min_value = float(c.get("min_value", 0.0))
		sl.max_value = float(c.get("max_value", 100.0))
		sl.step = float(c.get("step", 1.0))
		sl.value = float(c.get("value", 0.0))
		sl.value_changed.connect(func(new_val: float):
			editing_clauses[i]["value"] = new_val
			lbl.text = "%s: %.2f %s" % [str(editing_clauses[i].get("label", "")), new_val, str(editing_clauses[i].get("unit", ""))]
			_update_lua_preview()
		)
		clauses_box.add_child(sl)
	_update_lua_preview()

func _update_lua_preview() -> void:
	var ev := GameBridge.preview_law(editing_category, editing_clauses)
	if ev.is_empty():
		impact_lbl.text = "Vista previa de impacto calculada por Lua 5.5.1 no disponible."
		return
	impact_lbl.text = "Impacto proyectado (Lua 5.5.1):\nFiscal: %+.2f%% PIB · Crecimiento: %+.2f%% · Igualdad: %+.1f · Ambiente: %+.1f · Aprobación: %+.1f%%" % [
		float(ev.get("fiscal_impact_gdp_pct", 0.0)),
		float(ev.get("growth_impact", 0.0)),
		float(ev.get("equality_impact", 0.0)),
		float(ev.get("env_impact", 0.0)),
		float(ev.get("approval_impact", 0.0)),
	]

func _on_submit_bill() -> void:
	var res := GameBridge.submit_bill(
		editing_base_law_id,
		editor_title.text,
		editing_category,
		editor_summary.text,
		editing_clauses,
		supermaj_check.button_pressed
	)
	if res.begins_with("ERR:"):
		feedback_lbl.text = res.substr(4)
	else:
		feedback_lbl.text = "Proyecto enviado al Parlamento. Revísalo en la pestaña Congreso."
		editor_card.visible = false
