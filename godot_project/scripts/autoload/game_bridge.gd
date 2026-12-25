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

## Construye y cachea un retrato SVG procedural como `ImageTexture` listo para TextureRect.
func get_portrait_texture(seed_val: int, gender_key: String, age: int, accent_hex: String, px_size: int = 128) -> ImageTexture:
	var key := "%d_%s_%d_%s_%d" % [seed_val, gender_key, age, accent_hex, px_size]
	if _portrait_cache.has(key):
		return _portrait_cache[key]

	if not is_ready():
		return null

	var svg_xml := str(engine.call("generate_portrait_svg", seed_val, gender_key, age, accent_hex, px_size))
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
