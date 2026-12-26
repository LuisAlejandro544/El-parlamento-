extends SubViewportContainer
## Visor 3D interactivo del mapa político mundial cargado desde `world_political_map.glb`.
##
## Propósito y lógica:
## - Carga preferentemente la escena ya importada y optimizada por Godot (`ResourceLoader.load`)
##   para evitar duplicar el archivo `.glb` crudo en memoria en Android (32 y 64 bits).
##   Solo usa `GLTFDocument.append_from_buffer()` como respaldo si no existe recurso importado.
## - Difiere la instanciación 2 frames para permitir que la transición de pantalla termine
##   limpiamente antes de subir mallas al driver Vulkan 1.1 / OpenGL ES 3.0.
## - Elimina por completo `create_trimesh_collision()` y cuerpos `StaticBody3D`: detecta clics
##   y toques exactos usando intersección matemática con el plano horizontal (`Plane`) más
##   `Geometry2D.is_point_in_polygon()` contra los polígonos ya cargados de los JSONs.

signal state_selected(state_id: String, state_name: String)
signal country_tapped(country_id: String, country_name: String)
signal glb_status_changed(message: String)

const GLB_PATH := "res://data/map/world_political_map.glb"
const MAP_SCALE := 0.50
const PICK_PLANE_Y := 0.45

var viewport: SubViewport
var world_root: Node3D
var camera: Camera3D
var map_root: Node3D = null

var playable_country_id: String = "MEX"
var overlay_mode: String = "leading_party"
var tilt_3d: bool = false
var preview_mode: bool = false
var preview_highlight_country: String = ""

var target_pos: Vector3 = Vector3(-51.0, 0.0, -11.6)
var cam_distance: float = 28.0
var selected_state_id: String = ""

var _dragging: bool = false
var _drag_moved: bool = false
var _last_mouse: Vector2 = Vector2.ZERO
var _load_delay_frames: int = 2
var _load_started: bool = false

var _state_meshes: Dictionary = {}      # state_id -> MeshInstance3D
var _country_meshes: Dictionary = {}    # country_id -> MeshInstance3D
var _state_names: Dictionary = {}       # state_id -> String
var _country_names: Dictionary = {}     # country_id -> String
var _state_materials: Dictionary = {}   # state_id -> StandardMaterial3D
var _base_state_y: Dictionary = {}      # state_id -> float

# Datos vectoriales ligeros para detección de toque exacta sin física 3D pesada.
var _state_pick_data: Array[Dictionary] = []    # { id, name, bbox: Rect2, rings: Array[PackedVector2Array] }
var _country_pick_data: Array[Dictionary] = []  # { id, name, bbox: Rect2, rings: Array[PackedVector2Array] }

func _ready() -> void:
	stretch = true
	mouse_filter = Control.MOUSE_FILTER_STOP
	_build_3d_scene()
	_load_lookup_and_pick_data()
	if preview_mode:
		focus_americas()
	else:
		focus_active_country()
	set_process(true)
	emit_signal("glb_status_changed", "Cargando mapa 3D...")

func _process(_delta: float) -> void:
	if _load_started:
		set_process(false)
		return
	if _load_delay_frames > 0:
		_load_delay_frames -= 1
		return
	_load_started = true
	set_process(false)
	_load_glb_map()

func _build_3d_scene() -> void:
	viewport = SubViewport.new()
	viewport.handle_input_locally = false
	viewport.own_world_3d = true
	viewport.render_target_update_mode = SubViewport.UPDATE_WHEN_VISIBLE
	viewport.msaa_3d = Viewport.MSAA_DISABLED
	viewport.physics_object_picking = false
	add_child(viewport)

	world_root = Node3D.new()
	viewport.add_child(world_root)

	# Entorno e iluminación suave compatible con OpenGL ES 3.0 y Vulkan 1.1
	var env := Environment.new()
	env.background_mode = Environment.BG_COLOR
	env.background_color = Color("#B7CBD9")
	env.ambient_light_source = Environment.AMBIENT_SOURCE_COLOR
	env.ambient_light_color = Color("#F5F4F0")
	env.ambient_light_energy = 0.72
	var w_env := WorldEnvironment.new()
	w_env.environment = env
	world_root.add_child(w_env)

	var sun := DirectionalLight3D.new()
	sun.rotation_degrees = Vector3(-58.0, -32.0, 0.0)
	sun.light_color = Color("#FFFBF2")
	sun.light_energy = 0.95
	sun.shadow_enabled = false
	world_root.add_child(sun)

	camera = Camera3D.new()
	camera.near = 0.5
	camera.far = 500.0
	camera.fov = 42.0
	world_root.add_child(camera)
	_update_camera_transform()

func _build_pick_entry(id_val: String, name_val: String, raw_bbox: Variant, raw_rings: Variant) -> Dictionary:
	var rings_out: Array[PackedVector2Array] = []
	if typeof(raw_rings) == TYPE_ARRAY:
		for r in raw_rings:
			if typeof(r) != TYPE_ARRAY:
				continue
			var arr: Array = r
			var n := arr.size() / 2
			if n < 3:
				continue
			var poly := PackedVector2Array()
			poly.resize(n)
			for i in range(n):
				poly[i] = Vector2(float(arr[i * 2]), float(arr[i * 2 + 1]))
			rings_out.append(poly)
	var rect := Rect2(-180.0, -90.0, 360.0, 180.0)
	if typeof(raw_bbox) == TYPE_ARRAY and (raw_bbox as Array).size() >= 4:
		var b: Array = raw_bbox
		var min_x := float(b[0])
		var min_y := float(b[1])
		var max_x := float(b[2])
		var max_y := float(b[3])
		rect = Rect2(min_x, min_y, maxf(max_x - min_x, 0.01), maxf(max_y - min_y, 0.01))
	return {
		"id": id_val,
		"name": name_val,
		"bbox": rect,
		"rings": rings_out,
	}

func _load_lookup_and_pick_data() -> void:
	_country_names.clear()
	_state_names.clear()
	_country_pick_data.clear()
	_state_pick_data.clear()

	var wc := GameBridge.load_json_dict("res://data/map/world_countries.json")
	for c in wc.get("countries", []):
		var cid := str(c.get("id", ""))
		var cname := str(c.get("name", cid))
		_country_names[cid] = cname
		if not cid.is_empty():
			_country_pick_data.append(_build_pick_entry(cid, cname, c.get("bbox", []), c.get("rings", [])))

	for code in ["MEX", "ARG", "COL"]:
		var p := GameBridge.load_json_dict("res://data/map/playable/%s.json" % code)
		for s in p.get("states", []):
			var sid := str(s.get("id", ""))
			var sname := str(s.get("name", sid))
			_state_names[sid] = sname
			if not sid.is_empty():
				_state_pick_data.append(_build_pick_entry(sid, sname, s.get("bbox", []), s.get("rings", [])))

func _load_glb_map() -> void:
	if not is_inside_tree() or world_root == null:
		return
	playable_country_id = GameBridge.selected_country_id

	# 1. Ruta óptima y ligera: escena ya importada por Godot (sin duplicar .glb en RAM/APK).
	if ResourceLoader.exists(GLB_PATH):
		var res := ResourceLoader.load(GLB_PATH, "PackedScene")
		if res is PackedScene:
			map_root = (res as PackedScene).instantiate() as Node3D

	# 2. Respaldo solo si el .glb aún no fue importado (por ejemplo, pruebas sin --import).
	if map_root == null and FileAccess.file_exists(GLB_PATH):
		var bytes := FileAccess.get_file_as_bytes(GLB_PATH)
		if not bytes.is_empty():
			var doc := GLTFDocument.new()
			var state := GLTFState.new()
			var err := doc.append_from_buffer(bytes, "", state)
			if err == OK:
				map_root = doc.generate_scene(state) as Node3D

	if map_root == null:
		emit_signal(
			"glb_status_changed",
			"No se encontró el mapa 3D importado. Usa el acceso rápido o compila con GitHub Actions."
		)
		return

	world_root.add_child(map_root)
	_index_meshes(map_root)
	refresh_political_overlay()
	emit_signal("glb_status_changed", "Mapa 3D listo (%d países · %d estados jugables)." % [
		_country_meshes.size(),
		_state_meshes.size(),
	])

func _index_meshes(node: Node) -> void:
	if node is MeshInstance3D:
		var mi := node as MeshInstance3D
		var n := mi.name
		if n.begins_with("STATE_"):
			var sid := n.substr(6)
			_state_meshes[sid] = mi
			_base_state_y[sid] = mi.position.y
			var mat := StandardMaterial3D.new()
			mat.roughness = 0.78
			mat.metallic = 0.0
			mat.albedo_color = Color("#C8D4CC")
			mi.material_override = mat
			_state_materials[sid] = mat
		elif n.begins_with("COUNTRY_"):
			var cid := n.substr(8)
			_country_meshes[cid] = mi
		elif n.begins_with("WORLDSTATE_"):
			# Si un .glb antiguo trae miles de mallas secundarias, ocúltalas para proteger FPS y GPU móvil.
			mi.visible = false
	for child in node.get_children():
		_index_meshes(child)

func reload_active_country() -> void:
	playable_country_id = GameBridge.selected_country_id
	refresh_political_overlay()
	focus_active_country()

func refresh_political_overlay() -> void:
	var full := GameBridge.cached_full_state
	var party_colors: Dictionary = {}
	var state_leaders: Dictionary = {}
	var player_support: Dictionary = {}

	if not full.is_empty():
		var player_id := str(full.get("player_party_id", ""))
		for p in full.get("parties", []):
			var pid := str(p.get("id", ""))
			party_colors[pid] = ThemePalette.safe_color(str(p.get("color_hex", "#64748B")))
			if pid == player_id:
				var sm: Dictionary = p.get("state_support", {})
				for k in sm.keys():
					player_support[str(k)] = float(sm[k])
		for st in full.get("states", []):
			state_leaders[str(st.get("id", ""))] = str(st.get("leading_party_id", ""))

	for sid in _state_meshes.keys():
		var mi: MeshInstance3D = _state_meshes[sid]
		var mat: StandardMaterial3D = _state_materials.get(sid, null)
		if mat == null:
			continue
		var col := Color("#D1CEC4")
		var sid_str := str(sid)
		if preview_mode:
			var c_id := _country_from_state_id(sid_str)
			match c_id:
				"MEX": col = Color("#2E6F4E")
				"ARG": col = Color("#2D6A9F")
				"COL": col = Color("#B76E22")
				_: col = Color("#C8D0D6")
			var is_hl := (not preview_highlight_country.is_empty() and c_id == preview_highlight_country)
			mat.albedo_color = col.lightened(0.22) if is_hl else col
			mi.position.y = float(_base_state_y.get(sid, 0.0)) + (0.65 if is_hl else 0.12)
			continue

		var is_active_country := sid_str.begins_with(_country_prefix(playable_country_id))
		if is_active_country:
			if overlay_mode == "political":
				col = Color("#C2D3C8")
			elif overlay_mode == "player_heatmap":
				var pct := float(player_support.get(sid, 0.0))
				col = Color("#EAE6DC").lerp(Color("#235382"), clampf(pct / 50.0, 0.0, 1.0))
			else:
				var lid := str(state_leaders.get(sid, ""))
				col = (party_colors.get(lid, Color("#7A8692")) as Color).lightened(0.14)
		elif sid_str.begins_with("MX-"):
			col = Color("#C7D4CC")
		elif sid_str.begins_with("AR-"):
			col = Color("#C7D2DE")
		elif sid_str.begins_with("CO-"):
			col = Color("#DDD3BF")

		var is_sel := sid == selected_state_id
		mat.albedo_color = col.lightened(0.16) if is_sel else col
		mi.position.y = float(_base_state_y.get(sid, 0.0)) + (0.48 if is_sel else 0.0)

func _country_from_state_id(sid: String) -> String:
	if sid.begins_with("MX-"):
		return "MEX"
	elif sid.begins_with("AR-"):
		return "ARG"
	elif sid.begins_with("CO-"):
		return "COL"
	return ""

func _country_prefix(cid: String) -> String:
	match cid:
		"MEX": return "MX-"
		"ARG": return "AR-"
		"COL": return "CO-"
		_: return ""

func set_preview_highlight(country_id: String) -> void:
	preview_highlight_country = country_id
	refresh_political_overlay()

func toggle_tilt() -> bool:
	tilt_3d = not tilt_3d
	_update_camera_transform()
	return tilt_3d

func focus_active_country() -> void:
	focus_country_by_id(playable_country_id)

func focus_country_by_id(country_id: String) -> void:
	match country_id:
		"MEX":
			target_pos = Vector3(-102.0 * MAP_SCALE, 0.0, -23.2 * MAP_SCALE)
			cam_distance = 27.0
		"ARG":
			target_pos = Vector3(-64.5 * MAP_SCALE, 0.0, 38.0 * MAP_SCALE)
			cam_distance = 31.0
		"COL":
			target_pos = Vector3(-73.8 * MAP_SCALE, 0.0, -4.2 * MAP_SCALE)
			cam_distance = 19.0
		_:
			focus_world()
			return
	_update_camera_transform()

func focus_americas() -> void:
	target_pos = Vector3(-40.5, 0.0, 2.0)
	cam_distance = 76.0
	_update_camera_transform()

func focus_world() -> void:
	target_pos = Vector3(-10.0, 0.0, -4.0)
	cam_distance = 148.0
	_update_camera_transform()

func zoom_by(factor: float) -> void:
	cam_distance = clampf(cam_distance / factor, 9.0, 195.0)
	_update_camera_transform()

func _update_camera_transform() -> void:
	if camera == null:
		return
	var pitch_deg := -52.0 if tilt_3d else -86.0
	var rad := deg_to_rad(-pitch_deg)
	var offset := Vector3(0.0, sin(rad) * cam_distance, cos(rad) * cam_distance)
	var pos := target_pos + offset
	if pos.distance_squared_to(target_pos) > 0.01:
		camera.look_at_from_position(pos, target_pos, Vector3.UP)

func _gui_input(event: InputEvent) -> void:
	if event is InputEventMouseButton:
		var mb := event as InputEventMouseButton
		if mb.button_index == MOUSE_BUTTON_WHEEL_UP and mb.pressed:
			zoom_by(1.18)
		elif mb.button_index == MOUSE_BUTTON_WHEEL_DOWN and mb.pressed:
			zoom_by(0.84)
		elif mb.button_index == MOUSE_BUTTON_LEFT:
			if mb.pressed:
				_dragging = true
				_drag_moved = false
				_last_mouse = mb.position
			else:
				if _dragging and not _drag_moved:
					_pick_3d(mb.position)
				_dragging = false
	elif event is InputEventMagnifyGesture:
		var mg := event as InputEventMagnifyGesture
		if mg.factor > 0.01:
			zoom_by(mg.factor)
	elif event is InputEventMouseMotion and _dragging:
		var mm := event as InputEventMouseMotion
		var delta := mm.position - _last_mouse
		if delta.length() > 3.0:
			_drag_moved = true
		_last_mouse = mm.position
		var pan_scale := cam_distance * 0.0014
		target_pos.x = clampf(target_pos.x - delta.x * pan_scale, -92.0, 92.0)
		target_pos.z = clampf(target_pos.z - delta.y * pan_scale, -48.0, 44.0)
		_update_camera_transform()

func _pick_entry(pt: Vector2, entries: Array[Dictionary]) -> Dictionary:
	for entry in entries:
		var bbox: Rect2 = entry["bbox"]
		if not bbox.has_point(pt):
			continue
		var rings: Array = entry["rings"]
		for poly in rings:
			if Geometry2D.is_point_in_polygon(pt, poly):
				return entry
	return {}

func _pick_3d(screen_pos: Vector2) -> void:
	if camera == null or not is_inside_tree():
		return
	var from := camera.project_ray_origin(screen_pos)
	var dir := camera.project_ray_normal(screen_pos)
	var plane := Plane(Vector3.UP, PICK_PLANE_Y)
	var hit_variant: Variant = plane.intersects_ray(from, dir)
	if hit_variant == null:
		return
	var hit: Vector3 = hit_variant
	var lon_lat := Vector2(hit.x / MAP_SCALE, -hit.z / MAP_SCALE)

	# 1. Prioridad a estados/provincias jugables (MEX, ARG, COL).
	var st_hit := _pick_entry(lon_lat, _state_pick_data)
	if not st_hit.is_empty():
		var sid := str(st_hit["id"])
		var sname := str(st_hit["name"])
		if preview_mode:
			var cid := _country_from_state_id(sid)
			if not cid.is_empty():
				emit_signal("country_tapped", cid, str(_country_names.get(cid, cid)))
			return
		selected_state_id = sid
		GameBridge.selected_state_id = sid
		refresh_political_overlay()
		emit_signal("state_selected", sid, sname)
		return

	# 2. Resto de países del mundo.
	var c_hit := _pick_entry(lon_lat, _country_pick_data)
	if not c_hit.is_empty():
		emit_signal("country_tapped", str(c_hit["id"]), str(c_hit["name"]))
