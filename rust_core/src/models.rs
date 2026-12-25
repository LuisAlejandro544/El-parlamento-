//! Modelos de datos del motor político en tiempo real.
//!
//! Propósito y lógica:
//! - Define las entidades principales del simulador: países jugables, estados/provincias,
//!   partidos políticos, ejes ideológicos, leyes en vigor, proyectos de reforma, votaciones
//!   nominales del parlamento, campañas, discursos, presidencia y retratos procedurales.
//! - Todas las estructuras implementan Serialize/Deserialize para comunicarse con Godot
//!   mediante JSON compacto y persistir partidas en disco (`user://saves/`).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

/// Vector ideológico de 5 ejes normalizados entre -1.0 y +1.0.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct IdeologyVector {
    /// -1.0 = intervención estatal / bienestar amplio, +1.0 = libre mercado / baja regulación.
    pub economic: f32,
    /// -1.0 = conservador / tradicional, +1.0 = progresista / liberal en libertades civiles.
    pub social: f32,
    /// -1.0 = descentralización / federalismo fuerte, +1.0 = centralización estatal.
    pub institutional: f32,
    /// -1.0 = prioridad extractiva/productiva, +1.0 = prioridad ambiental/transición verde.
    pub environmental: f32,
    /// -1.0 = proteccionismo / soberanía interna, +1.0 = apertura comercial / globalismo.
    pub trade: f32,
}

impl IdeologyVector {
    pub fn clamp_all(&mut self) {
        self.economic = self.economic.clamp(-1.0, 1.0);
        self.social = self.social.clamp(-1.0, 1.0);
        self.institutional = self.institutional.clamp(-1.0, 1.0);
        self.environmental = self.environmental.clamp(-1.0, 1.0);
        self.trade = self.trade.clamp(-1.0, 1.0);
    }

    /// Calcula distancia euclidiana normalizada [0.0..1.0] entre dos ideologías.
    pub fn distance(&self, other: &IdeologyVector) -> f32 {
        let de = self.economic - other.economic;
        let ds = self.social - other.social;
        let di = self.institutional - other.institutional;
        let dv = self.environmental - other.environmental;
        let dt = self.trade - other.trade;
        let max_dist = (5.0_f32 * 4.0_f32).sqrt();
        ((de * de + ds * ds + di * di + dv * dv + dt * dt).sqrt() / max_dist).clamp(0.0, 1.0)
    }

    /// Devuelve una etiqueta legible en español según la combinación de ejes principales.
    pub fn label(&self) -> &'static str {
        if self.economic <= -0.45 && self.social >= 0.25 {
            "Progresismo Social"
        } else if self.economic <= -0.40 && self.social <= -0.15 {
            "Estatismo Tradicional"
        } else if self.economic >= 0.45 && self.social >= 0.20 {
            "Liberalismo de Mercado"
        } else if self.economic >= 0.40 && self.social <= -0.25 {
            "Conservadurismo Fiscal"
        } else if self.environmental >= 0.55 {
            "Ecologismo Reformista"
        } else if self.economic.abs() < 0.25 && self.social.abs() < 0.25 {
            "Centro Pragmático"
        } else if self.economic < 0.0 {
            "Centroizquierda"
        } else {
            "Centroderecha"
        }
    }
}

/// Género gramatical para concordancia de nombres aleatorios y estilo de retrato SVG.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum GenderPresentation {
    Feminine,
    Masculine,
    Neutral,
}

/// Ficha de un político, líder de partido, presidente o legislador.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Politician {
    pub id: u64,
    pub seed: u64,
    pub full_name: String,
    pub gender: GenderPresentation,
    pub age: u8,
    pub party_id: String,
    pub state_id: String,
    pub role: String,
    pub chamber: String,
    pub ideology: IdeologyVector,
    pub loyalty: f32,
    pub charisma: f32,
    pub svg_color: String,
}

/// Partido político (existente o fundado por el jugador).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoliticalParty {
    pub id: String,
    pub name: String,
    pub acronym: String,
    pub color_hex: String,
    pub ideology: IdeologyVector,
    pub is_player: bool,
    pub is_custom: bool,
    pub funds: f64,
    pub monthly_income: f64,
    pub momentum: f32,
    pub national_support: f32,
    pub lower_seats: u32,
    pub upper_seats: u32,
    pub leader: Politician,
    /// Apoyo porcentual [0.0..100.0] indexado por state_id.
    pub state_support: HashMap<String, f32>,
    /// Historial reciente de encuestas nacionales para gráficas.
    pub support_history: Vec<f32>,
    /// Relación diplomática/parlamentaria con el partido jugador [-1.0..1.0].
    pub relation_with_player: f32,
    /// Indica si forma parte de la coalición oficialista o pacto legislativo.
    pub in_coalition: bool,
}

/// Estado, provincia o departamento de uno de los 3 países jugables.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct StateRegion {
    pub id: String,
    pub name: String,
    pub pop_k: u32,
    pub registered_voters_k: u32,
    pub lower_seats: u32,
    pub upper_seats: u32,
    pub econ_bias: f32,
    pub social_bias: f32,
    pub urbanization: f32,
    pub turnout_rate: f32,
    pub leading_party_id: String,
    pub campaign_fatigue: f32,
    pub center_lon: f32,
    pub center_lat: f32,
}

/// Cláusula editable dentro de una ley o proyecto de ley.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LawClause {
    pub key: String,
    pub label: String,
    /// Valor numérico configurable por el jugador (por ejemplo, tasa %, edad, presupuesto).
    pub value: f32,
    pub min_value: f32,
    pub max_value: f32,
    pub step: f32,
    pub unit: String,
}

/// Ley vigente en el ordenamiento jurídico del país.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Law {
    pub id: String,
    pub title: String,
    pub category: String,
    pub summary: String,
    pub version: u32,
    pub enacted_year: u32,
    pub author_party_id: String,
    pub ideology: IdeologyVector,
    pub fiscal_impact_gdp_pct: f32,
    pub approval_impact: f32,
    pub growth_impact: f32,
    pub equality_impact: f32,
    pub env_impact: f32,
    pub clauses: Vec<LawClause>,
}

/// Etapa del proceso legislativo realista.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum BillStage {
    Committee,
    FloorDebate,
    RollCallVote,
    PresidentialDesk,
    Enacted,
    Rejected,
    Vetoed,
}

/// Voto emitido por un legislador individual en el pase de lista.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LegislatorVote {
    pub politician_id: u64,
    pub politician_name: String,
    pub party_id: String,
    pub state_id: String,
    /// "yes", "no", "abstain"
    pub choice: String,
    pub reason: String,
}

/// Proyecto de ley o reforma en trámite parlamentario.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActiveBill {
    pub id: String,
    pub base_law_id: Option<String>,
    pub title: String,
    pub category: String,
    pub summary: String,
    pub proposer_party_id: String,
    pub stage: BillStage,
    pub days_in_stage: u32,
    pub supermajority_required: bool,
    pub ideology: IdeologyVector,
    pub clauses: Vec<LawClause>,
    pub fiscal_impact_gdp_pct: f32,
    pub approval_impact: f32,
    pub growth_impact: f32,
    pub equality_impact: f32,
    pub env_impact: f32,
    pub projected_yes_pct: f32,
    pub votes_yes: u32,
    pub votes_no: u32,
    pub votes_abstain: u32,
    pub chamber_target: String,
    pub legislator_votes: Vec<LegislatorVote>,
    pub last_resolution_note: String,
}

/// Tipo de campaña organizable por el jugador o la IA.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum CampaignKind {
    Rally,
    TvSpot,
    DoorToDoor,
    PublicDebate,
    StateTour,
}

/// Campaña programada en el calendario en tiempo real.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CampaignEvent {
    pub id: u64,
    pub party_id: String,
    pub state_id: String,
    pub state_name: String,
    pub kind: CampaignKind,
    pub title: String,
    pub scheduled_day: u64,
    pub cost: f64,
    pub expected_boost: f32,
    pub completed: bool,
}

/// Entrada del registro de noticias / sucesos políticos en tiempo real.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct NewsItem {
    pub id: u64,
    pub day: u64,
    pub date_label: String,
    pub category: String,
    pub headline: String,
    pub impact_summary: String,
}

/// Estado del poder ejecutivo (Presidencia).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresidentState {
    pub leader: Politician,
    pub approval_rating: f32,
    pub term_start_day: u64,
    pub term_end_day: u64,
    pub next_election_day: u64,
    pub vetoes_issued: u32,
    pub laws_signed: u32,
    pub last_election_results: HashMap<String, f32>,
    pub runoff_pending: bool,
    pub runoff_candidates: Vec<String>,
}

/// Indicadores macroeconómicos y sociales del país.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CountryIndicators {
    pub gdp_growth: f32,
    pub inflation: f32,
    pub unemployment: f32,
    pub fiscal_balance_pct: f32,
    pub equality_index: f32,
    pub environment_index: f32,
    pub institutional_trust: f32,
    pub security_index: f32,
}

/// Configuración del país jugable y sus reglas electorales.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CountryMeta {
    pub id: String,
    pub name: String,
    pub official_name: String,
    pub capital: String,
    pub currency: String,
    pub lower_house_name: String,
    pub lower_house_seats: u32,
    pub upper_house_name: String,
    pub upper_house_seats: u32,
    pub presidential_term_years: u32,
    pub electoral_system: String,
    pub runoff_required: bool,
    pub supermajority_ratio: f32,
}

/// Estado completo de la simulación (serializable para guardar/cargar partida).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GameState {
    pub seed: u64,
    pub country: CountryMeta,
    pub day: u64,
    pub hour: f32,
    pub start_year: u32,
    pub paused: bool,
    pub speed_multiplier: f32,
    pub player_party_id: String,
    pub indicators: CountryIndicators,
    pub president: PresidentState,
    pub states: Vec<StateRegion>,
    pub parties: Vec<PoliticalParty>,
    pub legislators: Vec<Politician>,
    pub laws: Vec<Law>,
    pub active_bills: Vec<ActiveBill>,
    pub past_bills: Vec<ActiveBill>,
    pub campaigns: Vec<CampaignEvent>,
    pub news: Vec<NewsItem>,
    pub next_id: u64,
    pub lua_version: String,
    pub engine_version: String,
}

/// Resumen liviano enviado en cada frame/tick a la interfaz GDScript.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SimulationSummary {
    pub country_id: String,
    pub country_name: String,
    pub date_label: String,
    pub day: u64,
    pub paused: bool,
    pub speed_multiplier: f32,
    pub player_party_id: String,
    pub player_party_name: String,
    pub player_party_color: String,
    pub player_support: f32,
    pub player_lower_seats: u32,
    pub player_upper_seats: u32,
    pub player_funds: f64,
    pub president_name: String,
    pub president_party_id: String,
    pub president_approval: f32,
    pub days_to_election: i64,
    pub active_bills_count: usize,
    pub indicators: CountryIndicators,
    pub latest_news: Option<NewsItem>,
}
