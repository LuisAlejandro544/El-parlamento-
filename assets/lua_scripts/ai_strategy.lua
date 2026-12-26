-- Módulo Lua 5.5.1: Inteligencia artificial de los partidos controlados por la CPU.
--
-- Propósito y lógica:
-- - Decide la estrategia de voto de cada legislador en el parlamento según:
--   1) Afinidad ideológica con el proyecto de ley.
--   2) Disciplina y lealtad hacia su partido.
--   3) Relación política entre su partido y el partido proponente.
--   4) Impacto de aprobación pública (los políticos temen perder votos cerca de elecciones).
-- - También puntúa estados prioritarios para que los partidos CPU organicen campañas.

local M = {}

-- Devuelve "yes", "no" o "abstain" más una razón breve en español.
function M.decide_vote(affinity, loyalty, party_relation, is_same_party, is_coalition, bill_approval, days_to_election, noise)
    if is_same_party then
        if loyalty >= 0.35 or (bill_approval or 0) > -2.0 then
            return "yes", "Disciplina de bancada del proponente"
        else
            return "abstain", "Disidencia interna por impacto electoral"
        end
    end

    local election_pressure = 0.0
    if (days_to_election or 365) < 180 then
        election_pressure = (bill_approval or 0.0) * 0.055
    else
        election_pressure = (bill_approval or 0.0) * 0.025
    end

    local coalition_bonus = is_coalition and 0.18 or 0.0
    local rel = party_relation or 0.0
    local hostility_penalty = (rel <= -0.45) and -0.14 or 0.0
    local score = (affinity or 0.5) * 0.62
        + (rel * 0.30)
        + coalition_bonus
        + hostility_penalty
        + election_pressure
        + (noise or 0.0)

    if score >= 0.56 then
        return "yes", "Coincidencia programática y buena relación entre partidos"
    elseif score <= 0.44 then
        return "no", (rel <= -0.30) and "Rivalidad ideológica y mala relación política" or "Choque ideológico o desacuerdo político"
    else
        return "abstain", "Posición dividida entre bancadas"
    end
end

-- Calcula prioridad de campaña para un partido CPU en un estado específico.
function M.campaign_state_score(my_support, leader_support, voters_k, fatigue)
    local gap = math.abs((leader_support or 30.0) - (my_support or 20.0))
    local competitive_bonus = 1.0 - math.min(gap / 28.0, 1.0)
    local voter_weight = math.min((voters_k or 500) / 6000.0, 1.6)
    local fatigue_penalty = 1.0 - math.min((fatigue or 0.0) * 0.65, 0.7)
    return (0.45 + competitive_bonus * 0.95) * (0.55 + voter_weight) * fatigue_penalty
end

return M
