extends Node
## Administrador de paleta de colores y estilos UI normales/institucionales.
##
## Propósito y lógica:
## - Centraliza colores serios (azul pizarra, papel cálido, bordes neutros y acentos
##   de partido sin tonos neón) para garantizar coherencia en las 8 pantallas del juego.
## - Provee helpers para crear `StyleBoxFlat` reutilizables con buen contraste móvil.

const BG_PAPER: Color = Color("#F4F2EC")
const SURFACE_CARD: Color = Color("#FFFFFF")
const SURFACE_ALT: Color = Color("#EBE7DE")
const HEADER_NAVY: Color = Color("#1F3448")
const HEADER_NAVY_ALT: Color = Color("#2C4660")
const BORDER_CRISP: Color = Color("#CFC9BC")
const TEXT_PRIMARY: Color = Color("#1E2730")
const TEXT_MUTED: Color = Color("#596673")
const TEXT_LIGHT: Color = Color("#F7F5F0")

const ACCENT_BLUE: Color = Color("#235382")
const ACCENT_GREEN: Color = Color("#2E6F4E")
const ACCENT_RED: Color = Color("#9B2C2C")
const ACCENT_OCHRE: Color = Color("#B76E22")
const ACCENT_PLUM: Color = Color("#633B6B")

func make_card_style(bg: Color = SURFACE_CARD, border: Color = BORDER_CRISP, radius: int = 12, pad: int = 16) -> StyleBoxFlat:
	var s := StyleBoxFlat.new()
	s.bg_color = bg
	s.border_color = border
	s.set_border_width_all(1)
	s.set_corner_radius_all(radius)
	s.set_content_margin_all(pad)
	return s

func safe_color(hex: String, fallback: Color = ACCENT_BLUE) -> Color:
	var trimmed := hex.strip_edges()
	if trimmed.is_empty():
		return fallback
	if not trimmed.begins_with("#"):
		trimmed = "#" + trimmed
	if Color.html_is_valid(trimmed):
		return Color(trimmed)
	return fallback

func make_button_style(bg: Color, border: Color = Color(0, 0, 0, 0.12), radius: int = 8) -> StyleBoxFlat:
	var s := StyleBoxFlat.new()
	s.bg_color = bg
	s.border_color = border
	s.set_border_width_all(1)
	s.set_corner_radius_all(radius)
	s.content_margin_left = 14
	s.content_margin_right = 14
	s.content_margin_top = 8
	s.content_margin_bottom = 8
	return s

func style_button(btn: Button, bg: Color, fg: Color = TEXT_LIGHT, font_size: int = 18) -> void:
	btn.add_theme_stylebox_override("normal", make_button_style(bg))
	btn.add_theme_stylebox_override("hover", make_button_style(bg.lightened(0.08)))
	btn.add_theme_stylebox_override("pressed", make_button_style(bg.darkened(0.10)))
	btn.add_theme_stylebox_override("disabled", make_button_style(SURFACE_ALT, BORDER_CRISP))
	btn.add_theme_color_override("font_color", fg)
	btn.add_theme_color_override("font_hover_color", fg)
	btn.add_theme_color_override("font_pressed_color", fg)
	btn.add_theme_color_override("font_disabled_color", TEXT_MUTED)
	btn.add_theme_font_size_override("font_size", font_size)

func style_label(lbl: Label, size: int = 18, color: Color = TEXT_PRIMARY) -> void:
	lbl.add_theme_font_size_override("font_size", size)
	lbl.add_theme_color_override("font_color", color)
