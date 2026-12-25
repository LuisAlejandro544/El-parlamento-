extends Control
## Gráfico vectorial de hemiciclo parlamentario.
##
## Propósito y lógica:
## - Dibuja los escaños reales de la Cámara Baja agrupados por partido político
##   sobre arcos concéntricos institucionales, marcando claramente la línea de
##   mayoría absoluta (50%+1).
## - Compatible con OpenGL ES 3.0 y Vulkan 1.1 sin shaders complejos.

var parties: Array = []
var total_seats: int = 100

func set_data(p_list: Array, seats_total: int) -> void:
	parties = p_list
	total_seats = max(seats_total, 1)
	queue_redraw()

func _draw() -> void:
	if size.x < 40 or size.y < 40:
		return
	var cx := size.x * 0.5
	var cy := size.y - 26.0
	var max_r := minf(size.x * 0.45, size.y * 0.82)
	var min_r := max_r * 0.42
	var rows := 6

	# Construye lista ordenada de colores por escaño
	var seat_colors: Array[Color] = []
	for p in parties:
		var col := Color(str(p.get("color_hex", "#596673")))
		var cnt := int(p.get("lower_seats", 0))
		for _i in range(cnt):
			seat_colors.append(col)
	if seat_colors.is_empty():
		return

	var placed := 0
	var seat_limit: int = mini(seat_colors.size(), total_seats)
	var radius_sum := 0.0
	for r_idx in range(rows):
		radius_sum += lerpf(min_r, max_r, float(r_idx) / float(rows - 1))

	for r_idx in range(rows):
		if placed >= seat_limit:
			break
		var r := lerpf(min_r, max_r, float(r_idx) / float(rows - 1))
		var row_count := int(round(float(seat_limit) * (r / radius_sum)))
		if r_idx == rows - 1:
			row_count = seat_limit - placed
		row_count = clampi(row_count, 1, seat_limit - placed)
		var dot_r := clampf((max_r - min_r) / float(rows * 2.4), 3.0, 9.0)
		for i in range(row_count):
			var t := 0.5 if row_count == 1 else float(i) / float(row_count - 1)
			var angle := lerpf(PI * 0.96, PI * 0.04, t)
			var pos := Vector2(cx + cos(angle) * r, cy - sin(angle) * r)
			draw_circle(pos, dot_r, seat_colors[placed])
			placed += 1

	# Etiqueta central de quórum y mayoría absoluta
	var majority := int(floor(float(total_seats) * 0.5)) + 1
	var txt := "%d escaños · Mayoría: %d" % [total_seats, majority]
	draw_string(ThemeDB.fallback_font, Vector2(cx - 120, cy + 4), txt, HORIZONTAL_ALIGNMENT_CENTER, 240, 18, ThemePalette.TEXT_PRIMARY)
