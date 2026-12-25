extends Node
## Enrutador modular de pantallas de Pulso Cívico.
##
## Propósito y lógica:
## - Separa claramente las 8 pantallas del juego (Inicio, Elegir/Fundar Partido,
##   Mapa Político Mundial, Gestión de Partido y Campañas, Parlamento, Editor de Leyes,
##   Presidencia/Elecciones y Configuración Gráfica).
## - Notifica al shell principal (`main_shell.gd`) para montar únicamente la pantalla
##   activa y mantener bajo consumo de memoria en teléfonos Android.

signal screen_changed(screen_id: String)

const SCREEN_TITLE := "title"
const SCREEN_NEW_GAME := "new_game"
const SCREEN_PARTY_SETUP := "party_setup"
const SCREEN_WORLD_MAP := "world_map"
const SCREEN_PARTY := "party"
const SCREEN_PARLIAMENT := "parliament"
const SCREEN_LAWS := "laws"
const SCREEN_PRESIDENCY := "presidency"
const SCREEN_SETTINGS := "settings"

const SCENE_PATHS := {
	SCREEN_TITLE: "res://scenes/screens/title_screen.tscn",
	SCREEN_NEW_GAME: "res://scenes/screens/new_game_screen.tscn",
	SCREEN_PARTY_SETUP: "res://scenes/screens/party_setup_screen.tscn",
	SCREEN_WORLD_MAP: "res://scenes/screens/world_map_screen.tscn",
	SCREEN_PARTY: "res://scenes/screens/party_screen.tscn",
	SCREEN_PARLIAMENT: "res://scenes/screens/parliament_screen.tscn",
	SCREEN_LAWS: "res://scenes/screens/laws_screen.tscn",
	SCREEN_PRESIDENCY: "res://scenes/screens/presidency_screen.tscn",
	SCREEN_SETTINGS: "res://scenes/screens/settings_screen.tscn",
}

var current_screen: String = SCREEN_TITLE
var _history: Array[String] = []

func go_to(screen_id: String) -> void:
	if not SCENE_PATHS.has(screen_id):
		return
	if current_screen != screen_id:
		_history.append(current_screen)
		if _history.size() > 16:
			_history.pop_front()
	current_screen = screen_id
	emit_signal("screen_changed", screen_id)

func go_back() -> void:
	if _history.size() > 0:
		current_screen = _history.pop_back()
		emit_signal("screen_changed", current_screen)
	else:
		current_screen = SCREEN_TITLE
		emit_signal("screen_changed", current_screen)

func is_in_game_screen(screen_id: String) -> bool:
	return screen_id in [SCREEN_WORLD_MAP, SCREEN_PARTY, SCREEN_PARLIAMENT, SCREEN_LAWS, SCREEN_PRESIDENCY]
