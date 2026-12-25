-- Módulo Lua 5.5.1: Evaluación de impacto económico, fiscal y social de leyes.
--
-- Propósito y lógica:
-- - Cuando el jugador edita cláusulas de una ley existente o redacta una ley nueva,
--   Rust envía la categoría y los valores numéricos de cada cláusula a esta función Lua.
-- - Devuelve impacto fiscal (% del PIB), crecimiento, igualdad, medio ambiente,
--   aprobación ciudadana y desplazamiento ideológico resultante.

local M = {}

local function clamp(v, lo, hi)
    if v < lo then return lo end
    if v > hi then return hi end
    return v
end

-- Evalúa el impacto integral de un proyecto o reforma de ley.
-- `category`: "impuestos", "economia", "educacion", "salud", "seguridad",
--             "trabajo", "ambiente", "institucional", "derechos", "comercio".
-- `clauses`: tabla { clave = valor_numerico, ... }
function M.evaluate_law(category, clauses)
    local fiscal = 0.0
    local growth = 0.0
    local equality = 0.0
    local env = 0.0
    local approval = 0.0
    local econ_axis = 0.0
    local soc_axis = 0.0
    local inst_axis = 0.0
    local env_axis = 0.0
    local trade_axis = 0.0

    if category == "impuestos" then
        local corp = clauses.corp_tax or 28.0
        local vat = clauses.vat_rate or 16.0
        local wealth = clauses.wealth_tax or 0.5
        fiscal = (corp - 28.0) * 0.14 + (vat - 16.0) * 0.22 + (wealth - 0.5) * 0.45
        growth = -(corp - 28.0) * 0.09 - (vat - 16.0) * 0.04 - (wealth - 0.5) * 0.08
        equality = (corp - 28.0) * 0.06 + (wealth - 0.5) * 0.35 - (vat - 16.0) * 0.12
        approval = -(vat - 16.0) * 0.65 - (corp - 28.0) * 0.06 + (wealth - 0.5) * 0.22
        econ_axis = clamp(-(corp - 28.0) * 0.04 - (wealth - 0.5) * 0.22, -1.0, 1.0)
    elseif category == "economia" then
        local spend = clauses.public_investment or 4.0
        local subsidy = clauses.energy_subsidy or 1.5
        fiscal = -(spend - 4.0) * 0.45 - (subsidy - 1.5) * 0.35
        growth = (spend - 4.0) * 0.28 + (subsidy - 1.5) * 0.08
        equality = (subsidy - 1.5) * 0.18 + (spend - 4.0) * 0.10
        approval = (subsidy - 1.5) * 0.90 + (spend - 4.0) * 0.42
        econ_axis = clamp(-(spend - 4.0) * 0.14 - (subsidy - 1.5) * 0.18, -1.0, 1.0)
    elseif category == "salud" then
        local budget = clauses.health_budget or 4.5
        local private_role = clauses.private_participation or 30.0
        fiscal = -(budget - 4.5) * 0.55 + (private_role - 30.0) * 0.02
        equality = (budget - 4.5) * 0.42 - (private_role - 30.0) * 0.015
        approval = (budget - 4.5) * 1.15 - (private_role - 30.0) * 0.04
        growth = (budget - 4.5) * 0.08 + (private_role - 30.0) * 0.01
        econ_axis = clamp((private_role - 30.0) * 0.018 - (budget - 4.5) * 0.12, -1.0, 1.0)
    elseif category == "educacion" then
        local budget = clauses.edu_budget or 4.8
        local teacher_eval = clauses.merit_bonus or 15.0
        fiscal = -(budget - 4.8) * 0.50
        growth = (budget - 4.8) * 0.24 + (teacher_eval - 15.0) * 0.015
        equality = (budget - 4.8) * 0.38
        approval = (budget - 4.8) * 1.05 + (teacher_eval - 15.0) * 0.03
        econ_axis = clamp(-(budget - 4.8) * 0.10, -1.0, 1.0)
        soc_axis = clamp((budget - 4.8) * 0.08, -1.0, 1.0)
    elseif category == "trabajo" then
        local min_wage_boost = clauses.min_wage_delta or 6.0
        local work_hours = clauses.weekly_hours or 44.0
        growth = -(min_wage_boost - 6.0) * 0.04 + (work_hours - 44.0) * 0.05
        equality = (min_wage_boost - 6.0) * 0.09 + (44.0 - work_hours) * 0.14
        approval = (min_wage_boost - 6.0) * 0.22 + (44.0 - work_hours) * 0.45
        fiscal = -(min_wage_boost - 6.0) * 0.03
        econ_axis = clamp(-(min_wage_boost - 6.0) * 0.04 + (work_hours - 44.0) * 0.06, -1.0, 1.0)
    elseif category == "ambiente" then
        local carbon_tax = clauses.carbon_tax or 18.0
        local green_pct = clauses.renewable_target or 35.0
        fiscal = (carbon_tax - 18.0) * 0.04 - (green_pct - 35.0) * 0.03
        growth = -(carbon_tax - 18.0) * 0.015 + (green_pct - 35.0) * 0.008
        env = (carbon_tax - 18.0) * 0.16 + (green_pct - 35.0) * 0.24
        approval = (green_pct - 35.0) * 0.09 - (carbon_tax - 18.0) * 0.05
        env_axis = clamp((carbon_tax - 18.0) * 0.025 + (green_pct - 35.0) * 0.02, -1.0, 1.0)
    elseif category == "seguridad" then
        local patrol = clauses.police_budget or 2.2
        local penalty = clauses.penalty_level or 5.0
        fiscal = -(patrol - 2.2) * 0.45
        approval = (patrol - 2.2) * 0.90 + (penalty - 5.0) * 0.28
        soc_axis = clamp(-(penalty - 5.0) * 0.12, -1.0, 1.0)
        inst_axis = clamp((patrol - 2.2) * 0.14, -1.0, 1.0)
    elseif category == "comercio" then
        local tariff = clauses.avg_tariff or 8.0
        local fta = clauses.trade_openness or 50.0
        fiscal = (tariff - 8.0) * 0.16
        growth = -(tariff - 8.0) * 0.08 + (fta - 50.0) * 0.018
        approval = -(tariff - 8.0) * 0.12 + (fta - 50.0) * 0.03
        trade_axis = clamp((fta - 50.0) * 0.02 - (tariff - 8.0) * 0.07, -1.0, 1.0)
    elseif category == "derechos" then
        local civic_scope = clauses.civil_liberties or 60.0
        local transparency = clauses.transparency_req or 55.0
        equality = (civic_scope - 60.0) * 0.02 + (transparency - 55.0) * 0.018
        approval = (transparency - 55.0) * 0.08 + (civic_scope - 60.0) * 0.025
        soc_axis = clamp((civic_scope - 60.0) * 0.025, -1.0, 1.0)
        inst_axis = clamp(-(transparency - 55.0) * 0.01, -1.0, 1.0)
    else
        -- Institucional / Reforma política
        local decentral = clauses.state_autonomy or 50.0
        local audit = clauses.oversight_strength or 60.0
        fiscal = -(decentral - 50.0) * 0.008
        approval = (audit - 60.0) * 0.08
        inst_axis = clamp(-(decentral - 50.0) * 0.025, -1.0, 1.0)
    end

    return {
        fiscal_impact_gdp_pct = clamp(fiscal, -3.5, 3.5),
        growth_impact = clamp(growth, -2.5, 2.5),
        equality_impact = clamp(equality, -10.0, 10.0),
        env_impact = clamp(env, -12.0, 12.0),
        approval_impact = clamp(approval, -12.0, 12.0),
        ideology_economic = econ_axis,
        ideology_social = soc_axis,
        ideology_institutional = inst_axis,
        ideology_environmental = env_axis,
        ideology_trade = trade_axis,
    }
end

return M
