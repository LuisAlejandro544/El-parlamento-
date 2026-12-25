extends SubViewportContainer
## Visor 3D interactivo del mapa político mundial cargado desde `world_political_map.glb`.
##
## Propósito y lógica:
## - Carga en tiempo de ejecución `res://data/map/world_political_map.glb` mediante
##   `GLTFDocument` + `GLTFState` (una malla `MeshInstance3D` independiente por país
##   `COUNTRY_*`, división mundial `WORLDSTATE_*` y estado jugable `STATE_*`).
## - Crea colisión trimesh ligera para detectar toques/clics exactos sobre cada país
##   o estado mediante raycasting 3D (`intersect_ray`).
## - Colorea dinámicamente las mallas de estados usando `StandardMaterial3D` (compatible
##   por igual con **Vulkan 1.1** y **OpenGL ES 3.0**) según la capa elegida:
##   "leading_party", "player_heatmap" o "political".
## - Permite arrastrar para mover la cámara, zoom con rueda o botones y alternar entre
##   vista aérea ortogonal-suave y vista en relieve inclinado 3D.

signal state_selected(state_id: String, state_name: String)
signal country_tapped(country_id: String, country_name: String)
signal glb_status_changed(message: String)

const GLB_PATH := "res://data/map/world_political_map.glb"
const MAP_SCALE := 0.50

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

var _state_meshes: Dictionary = {}      # state_id -> MeshInstance3D
var _country_meshes: Dictionary = {}    # country_id -> MeshInstance3D
var _state_names: Dictionary = {}       # state_id -> String
var _country_names: Dictionary = {}     # country_id -> String
var _state_materials: Dictionary = {}   # state_id -> StandardMaterial3D
var _base_state_y: Dictionary = {}      # state_id -> float

func _ready() -> void:
	stretch = true
	mouse_filter = Control.MOUSE_FILTER_STOP
	_build_3d_scene()
	_load_lookup_names()
	call_deferred("_load_glb_map")
	if preview_mode:
		focus_americas()
	else:
		focus_active_country()

func _build_3d_scene() -> void:
	viewport = SubViewport.new()
	viewport.handle_input_locally = false
	viewport.own_world_3d = true
	viewport.render_target_update_mode = SubViewport.UPDATE_WHEN_VISIBLE
	viewport.msaa_3d = Viewport.MSAA_DISABLED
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

func _load_lookup_names() -> void:
	var wc := GameBridge.load_json_dict("res://data/map/world_countries.json")
	for c in wc.get("countries", []):
		_country_names[str(c.get("id", ""))] = str(c.get("name", ""))
	for code in ["MEX", "ARG", "COL"]:
		var p := GameBridge.load_json_dict("res://data/map/playable/%s.json" % code)
		for s in p.get("states", []):
			_state_names[str(s.get("id", ""))] = str(s.get("name", ""))

func _load_glb_map() -> void:
	if not is_inside_tree() or world_root == null:
		return
	playable_country_id = GameBridge.selected_country_id
	if not FileAccess.file_exists(GLB_PATH):
		emit_signal(
			"glb_status_changed",
			"Falta world_political_map.glb. GitHub Actions lo genera automáticamente al compilar."
		)
		return

	# Usa siempre un GLTFState nuevo desde buffer: seguro tanto en escritorio como en APK Android.
	var bytes := FileAccess.get_file_as_bytes(GLB_PATH)
	if bytes.is_empty():
		emit_signal("glb_status_changed", "No se pudo leer world_political_map.glb.")
		return

	var doc := GLTFDocument.new()
	var state := GLTFState.new()
	var err := doc.append_from_buffer(bytes, "", state)
	if err != OK:
		emit_signal("glb_status_changed", "No se pudo abrir world_political_map.glb (código %d)." % err)
		return

	map_root = doc.generate_scene(state) as Node3D
	if map_root == null:
		emit_signal("glb_status_changed", "El archivo .glb no produjo una escena 3D válida.")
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
			if mi.mesh != null and mi.mesh.get_surface_count() > 0:
				mi.create_trimesh_collision()
				_tag_collider(mi, "STATE", sid)
		elif n.begins_with("COUNTRY_"):
			var cid := n.substr(8)
			_country_meshes[cid] = mi
			# Evita generar 174+ trimesh pesados en móviles de gama baja/32 bits; usa caja AABB ligera.
			if mi.mesh != null and mi.mesh.get_surface_count() > 0:
				_attach_light_box_collider(mi, "COUNTRY", cid)
	for child in node.get_children():
		_index_meshes(child)

func _attach_light_box_collider(mi: MeshInstance3D, kind: String, id_val: String) -> void:
	var aabb := mi.mesh.get_aabb()
	if aabb.size.length_squared() < 0.0001:
		return
	var body := StaticBody3D.new()
	body.set_meta("map_kind", kind)
	body.set_meta("map_id", id_val)
	var col := CollisionShape3D.new()
	var box := BoxShape3D.new()
	box.size = Vector3(maxf(aabb.size.x, 0.2), maxf(aabb.size.y, 0.2), maxf(aabb.size.z, 0.2))
	col.shape = box
	col.position = aabb.position + aabb.size * 0.5
	body.add_child(col)
	mi.add_child(body)

func _tag_collider(mi: MeshInstance3D, kind: String, id_val: String) -> void:
	for ch in mi.get_children():
		if ch is StaticBody3D:
			ch.set_meta("map_kind", kind)
			ch.set_meta("map_id", id_val)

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
			party_colors[pid] = Color(str(p.get("color_hex", "#64748B")))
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
	# factor > 1 acerca la cámara (reduce distancia)
	cam_distance = clampf(cam_distance / factor, 9.0, 195.0)
	_update_camera_transform()

func _update_camera_transform() -> void:
	if camera == null:
		return
	var pitch_deg := -52.0 if tilt_3d else -86.0
	var rad := deg_to_rad(-pitch_deg)
	var offset := Vector3(0.0, sin(rad) * cam_distance, cos(rad) * cam_distance)
	camera.position = target_pos + offset
	camera.look_at(target_pos, Vector3.UP)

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

func _pick_3d(screen_pos: Vector2) -> void:
	if camera == null or world_root == null or not is_inside_tree():
		return
	var w3d := world_root.get_world_3d()
	if w3d == null:
		return
	var space := w3d.direct_space_state
	if space == null:
		return
	var from := camera.project_ray_origin(screen_pos)
	var dir := camera.project_ray_normal(screen_pos)
	var query := PhysicsRayQueryParameters3D.create(from, from + dir * 450.0)
	var hit := space.intersect_ray(query)
	if hit.is_empty():
		return
	var collider: Object = hit.get("collider", null)
	if collider == null or not collider.has_meta("map_kind"):
		return
	var kind := str(collider.get_meta("map_kind"))
	var id_val := str(collider.get_meta("map_id"))
	if kind == "STATE":
		if preview_mode:
			var cid := _country_from_state_id(id_val)
			if not cid.is_empty():
				var cname := str(_country_names.get(cid, cid))
				emit_signal("country_tapped", cid, cname)
			return
		selected_state_id = id_val
		GameBridge.selected_state_id = id_val
		refresh_political_overlay()
		var sname := str(_state_names.get(id_val, id_val))
		emit_signal("state_selected", id_val, sname)
	elif kind == "COUNTRY":
		var cname := str(_country_names.get(id_val, id_val))
		emit_signal("country_tapped", id_val, cname)
