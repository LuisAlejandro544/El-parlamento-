extends Control
## Pantalla horizontal de Leyes en Vigor y Editor / Reformador Legislativo (Lua 5.5.1).
##
## Propósito y lógica:
## - Columna izquierda: lista desplazable de todas las leyes vigentes del país.
## - Columna derecha: editor de reforma o nueva ley con selector de categoría, sliders
##   de cláusulas e impacto en vivo calculado por `lua_scripts/law_effects.lua`.

var laws_box: VBoxContainer
var editor_card: PanelContainer
var editor_title: LineEdit
var editor_summary: LineEdit
var editor_cat_lbl: Label
var category_opt: OptionButton
var clauses_box: VBoxContainer
var impact_lbl: Label
var feedback_lbl: Label
var supermaj_check: CheckBox

var editing_base_law_id: String = ""
var editing_category: String = "economia"
var editing_clauses: Array = []

const NEW_BILL_TEMPLATES := {
	"impuestos": [
		{"key": "corp_tax", "label": "Impuesto Corporativo", "value": 28.0, "min_value": 15.0, "max_value": 42.0, "step": 1.0, "unit": "%"},
		{"key": "vat_rate", "label": "IVA General", "value": 16.0, "min_value": 8.0, "max_value": 25.0, "step": 0.5, "unit": "%"},
		{"key": "wealth_tax", "label": "Grandes Patrimonios", "value": 0.5, "min_value": 0.0, "max_value": 3.0, "step": 0.25, "unit": "%"},
	],
	"economia": [
		{"key": "public_investment", "label": "Inversión en Infraestructura", "value": 5.0, "min_value": 1.0, "max_value": 9.0, "step": 0.25, "unit": "% PIB"},
		{"key": "energy_subsidy", "label": "Subsidio Energético", "value": 1.5, "min_value": 0.0, "max_value": 5.0, "step": 0.25, "unit": "% PIB"},
	],
	"salud": [
		{"key": "health_budget", "label": "Presupuesto de Salud", "value": 5.0, "min_value": 2.0, "max_value": 9.0, "step": 0.25, "unit": "% PIB"},
		{"key": "private_participation", "label": "Participación Privada", "value": 30.0, "min_value": 0.0, "max_value": 80.0, "step": 5.0, "unit": "%"},
	],
	"educacion": [
		{"key": "edu_budget", "label": "Presupuesto Educativo", "value": 5.2, "min_value": 2.5, "max_value": 9.0, "step": 0.25, "unit": "% PIB"},
		{"key": "merit_bonus", "label": "Bono por Evaluación", "value": 15.0, "min_value": 0.0, "max_value": 40.0, "step": 5.0, "unit": "%"},
	],
	"trabajo": [
		{"key": "min_wage_delta", "label": "Ajuste Salario Mínimo", "value": 6.0, "min_value": -5.0, "max_value": 20.0, "step": 1.0, "unit": "%"},
		{"key": "weekly_hours", "label": "Jornada Semanal", "value": 44.0, "min_value": 35.0, "max_value": 48.0, "step": 1.0, "unit": "hrs"},
	],
	"ambiente": [
		{"key": "carbon_tax", "label": "Impuesto al Carbono", "value": 18.0, "min_value": 0.0, "max_value": 60.0, "step": 2.0, "unit": "USD/t"},
		{"key": "renewable_target", "label": "Meta Renovable 2035", "value": 40.0, "min_value": 10.0, "max_value": 90.0, "step": 5.0, "unit": "%"},
	],
	"seguridad": [
		{"key": "police_budget", "label": "Presupuesto Policial", "value": 2.4, "min_value": 1.0, "max_value": 5.0, "step": 0.2, "unit": "% PIB"},
		{"key": "penalty_level", "label": "Rigor Penal", "value": 5.0, "min_value": 1.0, "max_value": 10.0, "step": 1.0, "unit": "niv"},
	],
}

func _ready() -> void:
	_build_ui()
	GameBridge.connect("state_updated", Callable(self, "_refresh_list"))
	_refresh_list(GameBridge.cached_summary)
	_open_new_bill()

func _exit_tree() -> void:
	if GameBridge.is_connected("state_updated", Callable(self, "_refresh_list")):
		GameBridge.disconnect("state_updated", Callable(self, "_refresh_list"))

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

	# Izquierda: lista de leyes vigentes
	var left_vb := VBoxContainer.new()
	left_vb.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	left_vb.size_flags_vertical = Control.SIZE_EXPAND_FILL
	left_vb.add_theme_constant_override("separation", 8)
	cols.add_child(left_vb)

	var header_row := HBoxContainer.new()
	left_vb.add_child(header_row)
	var title := Label.new()
	title.text = "Leyes Vigentes"
	title.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ThemePalette.style_label(title, 22, ThemePalette.HEADER_NAVY)
	header_row.add_child(title)

	var btn_new := Button.new()
	btn_new.text = "+ Nueva Ley"
	btn_new.pressed.connect(_open_new_bill)
	ThemePalette.style_button(btn_new, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 16)
	header_row.add_child(btn_new)

	var list_scroll := ScrollContainer.new()
	list_scroll.size_flags_vertical = Control.SIZE_EXPAND_FILL
	left_vb.add_child(list_scroll)

	laws_box = VBoxContainer.new()
	laws_box.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	laws_box.add_theme_constant_override("separation", 8)
	list_scroll.add_child(laws_box)

	# Derecha: editor legislativo
	editor_card = PanelContainer.new()
	editor_card.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	editor_card.size_flags_vertical = Control.SIZE_EXPAND_FILL
	editor_card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.ACCENT_BLUE, 12, 14))
	cols.add_child(editor_card)

	var ed_scroll := ScrollContainer.new()
	editor_card.add_child(ed_scroll)

	var ev := VBoxContainer.new()
	ev.size_flags_horizontal = Control.SIZE_EXPAND_FILL
	ev.add_theme_constant_override("separation", 8)
	ed_scroll.add_child(ev)

	editor_cat_lbl = Label.new()
	ThemePalette.style_label(editor_cat_lbl, 17, ThemePalette.ACCENT_BLUE)
	ev.add_child(editor_cat_lbl)

	category_opt = OptionButton.new()
	for cat_key in ["economia", "impuestos", "salud", "educacion", "trabajo", "ambiente", "seguridad"]:
		category_opt.add_item(cat_key.capitalize())
		category_opt.set_item_metadata(category_opt.item_count - 1, cat_key)
	category_opt.item_selected.connect(func(idx: int):
		if editing_base_law_id.is_empty():
			editing_category = str(category_opt.get_item_metadata(idx))
			editor_cat_lbl.text = "Nuevo proyecto · Categoría: %s" % editing_category.capitalize()
			editing_clauses = []
			for c in NEW_BILL_TEMPLATES.get(editing_category, []):
				editing_clauses.append(c.duplicate(true))
			_rebuild_clause_controls()
	)
	ev.add_child(category_opt)

	editor_title = LineEdit.new()
	editor_title.placeholder_text = "Título del proyecto o reforma"
	ev.add_child(editor_title)

	editor_summary = LineEdit.new()
	editor_summary.placeholder_text = "Exposición de motivos breve"
	ev.add_child(editor_summary)

	clauses_box = VBoxContainer.new()
	clauses_box.add_theme_constant_override("separation", 6)
	ev.add_child(clauses_box)

	supermaj_check = CheckBox.new()
	supermaj_check.text = "Requiere mayoría calificada (2/3)"
	ev.add_child(supermaj_check)

	impact_lbl = Label.new()
	impact_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(impact_lbl, 15, ThemePalette.TEXT_PRIMARY)
	ev.add_child(impact_lbl)

	var btn_submit := Button.new()
	btn_submit.text = "Enviar al Parlamento"
	btn_submit.custom_minimum_size = Vector2(0, 44)
	btn_submit.pressed.connect(_on_submit_bill)
	ThemePalette.style_button(btn_submit, ThemePalette.ACCENT_GREEN, ThemePalette.TEXT_LIGHT, 18)
	ev.add_child(btn_submit)

	feedback_lbl = Label.new()
	feedback_lbl.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
	ThemePalette.style_label(feedback_lbl, 15, ThemePalette.ACCENT_BLUE)
	ev.add_child(feedback_lbl)

func _refresh_list(_summary: Dictionary) -> void:
	for ch in laws_box.get_children():
		ch.queue_free()
	var laws: Array = GameBridge.cached_full_state.get("laws", [])
	for law in laws:
		var card := PanelContainer.new()
		card.add_theme_stylebox_override("panel", ThemePalette.make_card_style(ThemePalette.SURFACE_CARD, ThemePalette.BORDER_CRISP, 10, 10))
		laws_box.add_child(card)

		var lv := VBoxContainer.new()
		lv.add_theme_constant_override("separation", 4)
		card.add_child(lv)

		var t := Label.new()
		t.text = "%s (v%d)" % [str(law.get("title", "")), int(law.get("version", 1))]
		t.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(t, 17, ThemePalette.HEADER_NAVY)
		lv.add_child(t)

		var d := Label.new()
		d.text = "[%s] Fiscal %+.2f%% · Crec %+.2f%% · Aprob %+.1f%%" % [
			str(law.get("category", "")).capitalize(),
			float(law.get("fiscal_impact_gdp_pct", 0.0)),
			float(law.get("growth_impact", 0.0)),
			float(law.get("approval_impact", 0.0)),
		]
		d.autowrap_mode = TextServer.AUTOWRAP_WORD_SMART
		ThemePalette.style_label(d, 14, ThemePalette.TEXT_MUTED)
		lv.add_child(d)

		var btn_edit := Button.new()
		btn_edit.text = "Reformar"
		btn_edit.pressed.connect(func(): _open_reform_editor(law))
		ThemePalette.style_button(btn_edit, ThemePalette.ACCENT_BLUE, ThemePalette.TEXT_LIGHT, 15)
		lv.add_child(btn_edit)

func _open_reform_editor(law: Dictionary) -> void:
	editing_base_law_id = str(law.get("id", ""))
	editing_category = str(law.get("category", "impuestos"))
	category_opt.visible = false
	editor_cat_lbl.text = "Reforma a ley vigente · Categoría: %s" % editing_category.capitalize()
	editor_title.text = "Reforma: %s" % str(law.get("title", ""))
	editor_summary.text = str(law.get("summary", ""))
	editing_clauses = []
	for c in law.get("clauses", []):
		editing_clauses.append(c.duplicate(true))
	supermaj_check.button_pressed = false
	_rebuild_clause_controls()

func _open_new_bill() -> void:
	editing_base_law_id = ""
	editing_category = "economia"
	category_opt.visible = true
	category_opt.select(0)
	editor_cat_lbl.text = "Nuevo proyecto de ley · Categoría: Economía"
	editor_title.text = "Ley de Fomento Productivo Regional"
	editor_summary.text = "Impulsa inversión estratégica e incentivos para estados con menor crecimiento."
	editing_clauses = []
	for c in NEW_BILL_TEMPLATES["economia"]:
		editing_clauses.append(c.duplicate(true))
	supermaj_check.button_pressed = false
	_rebuild_clause_controls()

func _rebuild_clause_controls() -> void:
	for ch in clauses_box.get_children():
		ch.queue_free()
	for i in range(editing_clauses.size()):
		var c: Dictionary = editing_clauses[i]
		var lbl := Label.new()
		lbl.text = "%s: %.2f %s" % [str(c.get("label", "")), float(c.get("value", 0.0)), str(c.get("unit", ""))]
		ThemePalette.style_label(lbl, 15, ThemePalette.TEXT_PRIMARY)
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
		impact_lbl.text = "Vista previa Lua 5.5.1 no disponible."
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
		feedback_lbl.text = "Proyecto enviado al Parlamento. Revísalo en Congreso."
