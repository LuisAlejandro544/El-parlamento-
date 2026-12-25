extends Node
## Puente GDScript <-> Rust GDExtension (`PoliticalEngine` + Lua 5.5.1).
##
## Propósito y lógica:
## - Instancia exclusivamente la clase nativa `PoliticalEngine` registrada por
##   `pulso_civico.gdextension` (sin fallbacks falsos de GDScript).
## - Administra caché LRU de retratos SVG generados por Rust (`Image.load_svg_from_string`).
## - Carga los mapas JSON simplificados generados con Python (`res://data/map/`).
## - Gestiona guardado/carga de partidas en `user://saves/`.

signal state_updated(summary: Dictionary)
signal country_started(country_id: String)
signal native_error(message: String)

const SAVE_DIR := "user://saves/"
const MAX_PORTRAIT_CACHE := 96

var engine: Node = null
var native_available: bool = false
var cached_summary: Dictionary = {}
var cached_full_state: Dictionary = {}
var selected_country_id: String = "MEX"
var selected_state_id: String = ""

var _portrait_cache: Dictionary = {}
var _portrait_order: Array[String] = []

func _ready() -> void:
	DirAccess.make_dir_recursive_absolute(SAVE_DIR)
	if ClassDB.class_exists("PoliticalEngine"):
		engine = ClassDB.instantiate("PoliticalEngine")
		if engine != null:
			add_child(engine)
			if engine.has_signal("day_advanced"):
				engine.connect("day_advanced", Callable(self, "_on_engine_day_advanced"))
			native_available = true
	else:
		var msg := "La biblioteca nativa Rust (PoliticalEngine) no está cargada. Compila el proyecto con GitHub Actions."
		push_error(msg)
		emit_signal("native_error", msg)

func _on_engine_day_advanced() -> void:
	refresh_caches()
	emit_signal("state_updated", cached_summary)

func is_ready() -> bool:
	return native_available and engine != null

func get_engine_info() -> String:
	if not is_ready():
		return "Núcleo nativo Rust no cargado (requiere compilación .so)"
	return str(engine.call("get_engine_info"))

func load_text_file(res_path: String) -> String:
	var f := FileAccess.open(res_path, FileAccess.READ)
	if f == null:
		return ""
	var content := f.get_as_text()
	f.close()
	return content

func load_json_dict(res_path: String) -> Dictionary:
	var text := load_text_file(res_path)
	if text.is_empty():
		return {}
	var parsed: Variant = JSON.parse_string(text)
	return parsed if typeof(parsed) == TYPE_DICTIONARY else {}

func start_country(country_id: String, seed_val: int = 0) -> bool:
	if not is_ready():
		emit_signal("native_error", "No se encontró el núcleo Rust compilado.")
		return false
	selected_country_id = country_id
	var path := "res://data/map/playable/%s.json" % country_id
	var raw_json := load_text_file(path)
	if raw_json.is_empty():
		emit_signal("native_error", "Falta archivo de mapa: %s" % path)
		return false
	var use_seed := seed_val if seed_val > 0 else int(Time.get_unix_time_from_system())
	var ok := bool(engine.call("start_country", country_id, raw_json, use_seed))
	if ok:
		_portrait_cache.clear()
		_portrait_order.clear()
		refresh_caches()
		emit_signal("country_started", country_id)
		emit_signal("state_updated", cached_summary)
	return ok

func refresh_caches() -> void:
	if not is_ready():
		return
	var sum_str := str(engine.call("get_summary_json"))
	var full_str := str(engine.call("get_full_state_json"))
	var parsed_sum: Variant = JSON.parse_string(sum_str)
	var parsed_full: Variant = JSON.parse_string(full_str)
	if typeof(parsed_sum) == TYPE_DICTIONARY:
		cached_summary = parsed_sum
	if typeof(parsed_full) == TYPE_DICTIONARY:
		cached_full_state = parsed_full

func select_party(party_id: String) -> bool:
	if not is_ready():
		return false
	var ok := bool(engine.call("select_party", party_id))
	if ok:
		refresh_caches()
		emit_signal("state_updated", cached_summary)
	return ok

func found_custom_party(
	party_name: String,
	acronym: String,
	color_hex: String,
	ideo: Dictionary,
	leader_seed: int,
	leader_name: String
) -> String:
	if not is_ready():
		return "ERR:Núcleo nativo no disponible"
	var res := str(engine.call(
		"found_custom_party",
		party_name,
		acronym,
		color_hex,
		float(ideo.get("economic", 0.0)),
		float(ideo.get("social", 0.0)),
		float(ideo.get("institutional", 0.0)),
		float(ideo.get("environmental", 0.0)),
		float(ideo.get("trade", 0.0)),
		leader_seed,
		leader_name
	))
	if not res.begins_with("ERR:"):
		refresh_caches()
		emit_signal("state_updated", cached_summary)
	return res

func set_time_control(paused: bool, speed: float) -> void:
	if not is_ready():
		return
	engine.call("set_time_control", paused, speed)
	refresh_caches()
	emit_signal("state_updated", cached_summary)

func schedule_campaign(state_id: String, kind: String, days_ahead: int) -> String:
	if not is_ready():
		return "ERR:Núcleo nativo no disponible"
	var res := str(engine.call("schedule_campaign", state_id, kind, days_ahead))
	refresh_caches()
	emit_signal("state_updated", cached_summary)
	return res

func deliver_speech(topic: String, tone: String, state_id: String = "") -> String:
	if not is_ready():
		return "ERR:Núcleo nativo no disponible"
	var res := str(engine.call("deliver_speech", topic, tone, state_id))
	refresh_caches()
	emit_signal("state_updated", cached_summary)
	return res

func negotiate_coalition(target_party_id: String) -> String:
	if not is_ready():
		return "ERR:Núcleo nativo no disponible"
	var res := str(engine.call("negotiate_coalition", target_party_id))
	refresh_caches()
	emit_signal("state_updated", cached_summary)
	return res

func preview_law(category: String, clauses: Array) -> Dictionary:
	if not is_ready():
		return {}
	var res := str(engine.call("preview_law_json", category, JSON.stringify(clauses)))
	var parsed: Variant = JSON.parse_string(res)
	return parsed if typeof(parsed) == TYPE_DICTIONARY else {}

func submit_bill(base_law_id: String, title: String, category: String, summary: String, clauses: Array, supermajority: bool) -> String:
	if not is_ready():
		return "ERR:Núcleo nativo no disponible"
	var res := str(engine.call("submit_bill", base_law_id, title, category, summary, JSON.stringify(clauses), supermajority))
	refresh_caches()
	emit_signal("state_updated", cached_summary)
	return res

func force_advance_bill(bill_id: String) -> String:
	if not is_ready():
		return "ERR:Núcleo nativo no disponible"
	var res := str(engine.call("force_advance_bill", bill_id))
	refresh_caches()
	emit_signal("state_updated", cached_summary)
	return res

func presidential_decision(bill_id: String, sign: bool) -> String:
	if not is_ready():
		return "ERR:Núcleo nativo no disponible"
	var res := str(engine.call("presidential_decision", bill_id, sign))
	refresh_caches()
	emit_signal("state_updated", cached_summary)
	return res

func get_random_name(seed_val: int, country_id: String) -> Dictionary:
	if not is_ready():
		return {"name": "Ciudadano", "gender": "Masculine"}
	var raw := str(engine.call("generate_random_name", seed_val, country_id))
	var parts := raw.split("|")
	return {
		"name": parts[0] if parts.size() > 0 else "Ciudadano",
		"gender": parts[1] if parts.size() > 1 else "Masculine",
	}

func get_ideology_catalog() -> Array:
	if not is_ready():
		return []
	var raw := str(engine.call("get_ideology_catalog_json"))
	var parsed: Variant = JSON.parse_string(raw)
	return parsed if typeof(parsed) == TYPE_ARRAY else []

func format_ideologies(primary_id: String, secondary_val: Variant = null) -> String:
	var catalog := get_ideology_catalog()
	var labels := {}
	for item in catalog:
		labels[str(item.get("id", ""))] = str(item.get("label", ""))
	var p_lbl := str(labels.get(primary_id, primary_id.capitalize()))
	var sec := "" if secondary_val == null else str(secondary_val).strip_edges()
	if not sec.is_empty() and sec != "none" and sec != "ninguna" and sec != primary_id:
		var s_lbl := str(labels.get(sec, sec.capitalize()))
		return "%s · %s" % [p_lbl, s_lbl]
	return p_lbl

func get_party_members(party_id: String) -> Array:
	if not is_ready():
		return []
	var raw := str(engine.call("get_party_members_json", party_id))
	var parsed: Variant = JSON.parse_string(raw)
	return parsed if typeof(parsed) == TYPE_ARRAY else []

func get_party_relations(party_id: String) -> Array:
	if not is_ready():
		return []
	var raw := str(engine.call("get_party_relations_json", party_id))
	var parsed: Variant = JSON.parse_string(raw)
	return parsed if typeof(parsed) == TYPE_ARRAY else []

func relation_tier_label(val: float) -> String:
	if val >= 0.55:
		return "Aliado"
	elif val >= 0.20:
		return "Amistoso"
	elif val > -0.20:
		return "Neutral"
	elif val > -0.55:
		return "Tenso"
	else:
		return "Rival"

func relation_tier_color(val: float) -> Color:
	if val >= 0.55:
		return ThemePalette.ACCENT_GREEN
	elif val >= 0.20:
		return Color("#3B7A8C")
	elif val > -0.20:
		return ThemePalette.TEXT_MUTED
	elif val > -0.55:
		return ThemePalette.ACCENT_OCHRE
	else:
		return ThemePalette.ACCENT_RED

func select_party_with_member(payload: Dictionary) -> String:
	if not is_ready():
		return "ERR:Núcleo nativo no disponible"
	var res := str(engine.call("select_party_with_member_json", JSON.stringify(payload)))
	if not res.begins_with("ERR:"):
		refresh_caches()
		emit_signal("state_updated", cached_summary)
	return res

func found_custom_party_v2(payload: Dictionary) -> String:
	if not is_ready():
		return "ERR:Núcleo nativo no disponible"
	var res := str(engine.call("found_custom_party_json", JSON.stringify(payload)))
	if not res.begins_with("ERR:"):
		refresh_caches()
		emit_signal("state_updated", cached_summary)
	return res

func _cache_svg_texture(key: String, svg_xml: String) -> ImageTexture:
	if _portrait_cache.has(key):
		return _portrait_cache[key]
	if svg_xml.is_empty():
		return null
	var img := Image.new()
	var err := img.load_svg_from_string(svg_xml, 1.0)
	if err != OK:
		return null
	var tex := ImageTexture.create_from_image(img)
	_portrait_cache[key] = tex
	_portrait_order.append(key)
	if _portrait_order.size() > MAX_PORTRAIT_CACHE:
		var oldest: String = str(_portrait_order.pop_front())
		_portrait_cache.erase(oldest)
	return tex

## Construye y cachea el logotipo SVG de partido (silueta de grupo de personas).
func get_party_logo_texture(color_hex: String, px_size: int = 72) -> ImageTexture:
	var key := "logo_%s_%d" % [color_hex, px_size]
	if _portrait_cache.has(key):
		return _portrait_cache[key]
	if not is_ready():
		return null
	var svg_xml := str(engine.call("generate_party_logo_svg", color_hex, px_size))
	return _cache_svg_texture(key, svg_xml)

## Construye y cachea un icono SVG plano de busto de persona para listas y votaciones.
func get_mini_person_texture(seed_val: int, gender_key: String, age: int, accent_hex: String, px_size: int = 64) -> ImageTexture:
	var key := "mini_%d_%s_%d_%s_%d" % [seed_val, gender_key, age, accent_hex, px_size]
	if _portrait_cache.has(key):
		return _portrait_cache[key]
	if not is_ready():
		return null
	var svg_xml := str(engine.call("generate_mini_person_svg", seed_val, gender_key, age, accent_hex, px_size))
	return _cache_svg_texture(key, svg_xml)

## Construye y cachea un retrato SVG procedural como `ImageTexture` listo para TextureRect.
func get_portrait_texture(seed_val: int, gender_key: String, age: int, accent_hex: String, px_size: int = 128) -> ImageTexture:
	var key := "%d_%s_%d_%s_%d" % [seed_val, gender_key, age, accent_hex, px_size]
	if _portrait_cache.has(key):
		return _portrait_cache[key]
	if not is_ready():
		return null
	var svg_xml := str(engine.call("generate_portrait_svg", seed_val, gender_key, age, accent_hex, px_size))
	return _cache_svg_texture(key, svg_xml)

func save_game(slot_name: String = "autosave") -> bool:
	if not is_ready():
		return false
	var raw := str(engine.call("get_full_state_json"))
	if raw.is_empty() or raw == "{}":
		return false
	var f := FileAccess.open(SAVE_DIR + slot_name + ".json", FileAccess.WRITE)
	if f == null:
		return false
	f.store_string(raw)
	f.close()
	return true

func load_game(slot_name: String = "autosave") -> bool:
	if not is_ready():
		return false
	var path := SAVE_DIR + slot_name + ".json"
	if not FileAccess.file_exists(path):
		return false
	var raw := load_text_file(path)
	if raw.is_empty():
		return false
	var ok := bool(engine.call("load_state_json", raw))
	if ok:
		_portrait_cache.clear()
		_portrait_order.clear()
		refresh_caches()
		selected_country_id = str(cached_summary.get("country_id", "MEX"))
		emit_signal("state_updated", cached_summary)
	return ok

func reload_lua_mods() -> int:
	if not is_ready():
		return 0
	var user_lua := OS.get_user_data_dir() + "/lua_scripts"
	return int(engine.call("reload_lua_scripts", user_lua))
