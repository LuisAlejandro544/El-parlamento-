-- Módulo Lua 5.5.1: Sistema de ideologías y afinidad política.
--
-- Propósito y lógica:
-- - Define los 5 ejes ideológicos del simulador y las etiquetas de corrientes políticas.
-- - Calcula la distancia y afinidad (0.0 a 1.0) entre un partido, un estado o una ley.
-- - Al ejecutarse desde Rust mediante mlua 0.12 (Lua 5.5 vendored), el usuario o
--   creador de mods puede ajustar fórmulas de polarización sin recompilar el APK.

local M = {}

M.version = "5.5.1"

M.axes = {
    { key = "economic",      label = "Economía",      low = "Estado de Bienestar", high = "Libre Mercado" },
    { key = "social",        label = "Social",        low = "Tradicional",         high = "Progresista" },
    { key = "institutional", label = "Institucional", low = "Federalista",         high = "Centralista" },
    { key = "environmental", label = "Ambiente",      low = "Productivismo",       high = "Transición Verde" },
    { key = "trade",         label = "Comercio",      low = "Soberanía Interna",   high = "Apertura Global" },
}

-- Calcula afinidad ideológica normalizada entre dos tablas con los 5 ejes.
function M.affinity(a, b)
    local de = (a.economic or 0) - (b.economic or 0)
    local ds = (a.social or 0) - (b.social or 0)
    local di = (a.institutional or 0) - (b.institutional or 0)
    local dv = (a.environmental or 0) - (b.environmental or 0)
    local dt = (a.trade or 0) - (b.trade or 0)
    local dist = math.sqrt(de * de + ds * ds + di * di + dv * dv + dt * dt)
    local max_dist = math.sqrt(20.0)
    local score = 1.0 - (dist / max_dist)
    if score < 0.0 then return 0.0 end
    if score > 1.0 then return 1.0 end
    return score
end

-- Calcula el multiplicador de apoyo electoral que recibe un partido en un estado
-- según el encaje entre su ideología y el sesgo socioeconómico regional.
function M.state_resonance(party_ideo, state_econ_bias, state_social_bias, urbanization)
    local de = (party_ideo.economic or 0) - (state_econ_bias or 0)
    local ds = (party_ideo.social or 0) - (state_social_bias or 0)
    local urban_bonus = 0.0
    if (urbanization or 0.5) > 0.78 and (party_ideo.social or 0) > 0.2 then
        urban_bonus = 0.08
    elseif (urbanization or 0.5) < 0.58 and (party_ideo.institutional or 0) < 0.0 then
        urban_bonus = 0.07
    end
    local raw = 1.0 - 0.34 * math.sqrt(de * de + ds * ds) + urban_bonus
    return math.max(0.42, math.min(1.38, raw))
end

return M
