-- Módulo Lua 5.5.1: Eventos políticos y coyunturas en tiempo real.
--
-- Propósito y lógica:
-- - Provee un catálogo realista de noticias y crisis económicas, sociales, ambientales
--   e institucionales que ocurren mientras avanza el calendario del país.
-- - Cada evento afecta indicadores macroeconómicos y la aprobación del oficialismo.

local M = {}

M.pool = {
    {
        category = "Economía",
        headline = "Presión inflacionaria en alimentos básicos",
        impact_summary = "Inflación +0.4%, aprobación presidencial -2.1%.",
        inflation = 0.4,
        gdp_growth = -0.1,
        approval = -2.1,
        equality = -0.4,
        environment = 0.0,
    },
    {
        category = "Economía",
        headline = "Récord de inversión industrial y exportaciones manufactureras",
        impact_summary = "Crecimiento PIB +0.3%, aprobación oficialista +1.5%.",
        inflation = -0.1,
        gdp_growth = 0.3,
        approval = 1.5,
        equality = 0.2,
        environment = -0.2,
    },
    {
        category = "Social",
        headline = "Movilización ciudadana por mejoras en hospitales públicos",
        impact_summary = "Exige reforma de salud; aprobación presidencial -1.8%.",
        inflation = 0.0,
        gdp_growth = 0.0,
        approval = -1.8,
        equality = -0.2,
        environment = 0.0,
    },
    {
        category = "Ambiente",
        headline = "Sequía prolongada afecta cuencas agrícolas y embalses",
        impact_summary = "Ambiente -1.2 pts, inflación +0.2%.",
        inflation = 0.2,
        gdp_growth = -0.2,
        approval = -1.0,
        equality = -0.2,
        environment = -1.2,
    },
    {
        category = "Institucional",
        headline = "Informe de contraloría detecta sobreprecios en contratos",
        impact_summary = "Confianza institucional -2.0 pts, aprobación oficialista -2.6%.",
        inflation = 0.0,
        gdp_growth = 0.0,
        approval = -2.6,
        equality = 0.0,
        environment = 0.0,
    },
    {
        category = "Comercio",
        headline = "Cumbre regional impulsa acuerdo logístico y aduanero",
        impact_summary = "Crecimiento PIB +0.2%, confianza institucional +0.8 pts.",
        inflation = -0.05,
        gdp_growth = 0.2,
        approval = 1.1,
        equality = 0.1,
        environment = 0.0,
    },
    {
        category = "Educación",
        headline = "Resultados de evaluación educativa abren debate nacional",
        impact_summary = "Presión por reforma educativa; debate abierto en comisiones.",
        inflation = 0.0,
        gdp_growth = 0.0,
        approval = -0.6,
        equality = -0.1,
        environment = 0.0,
    },
    {
        category = "Seguridad",
        headline = "Operativo conjunto reduce robos en corredores metropolitanos",
        impact_summary = "Aprobación oficialista +1.6%, confianza institucional +1.0 pt.",
        inflation = 0.0,
        gdp_growth = 0.05,
        approval = 1.6,
        equality = 0.0,
        environment = 0.0,
    },
}

function M.pick_event(index_1based)
    local count = #M.pool
    local idx = ((index_1based - 1) % count) + 1
    return M.pool[idx]
end

return M
