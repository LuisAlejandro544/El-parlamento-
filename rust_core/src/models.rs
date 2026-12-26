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

/// Definición preestablecida de una ideología seleccionable (1 o 2 por partido/persona).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct IdeologyPreset {
    pub id: String,
    pub label: String,
    pub short_desc: String,
    pub vector: IdeologyVector,
}

/// Catálogo oficial de ideologías disponibles para partidos y políticos.
pub fn ideology_catalog() -> Vec<IdeologyPreset> {
    vec![
        IdeologyPreset {
            id: "socialdemocracia".into(),
            label: "Socialdemocracia".into(),
            short_desc: "Estado de bienestar y mercado regulado".into(),
            vector: IdeologyVector { economic: -0.45, social: 0.45, institutional: 0.05, environmental: 0.35, trade: 0.10 },
        },
        IdeologyPreset {
            id: "liberalismo".into(),
            label: "Liberalismo".into(),
            short_desc: "Libre mercado, comercio abierto y libertades".into(),
            vector: IdeologyVector { economic: 0.70, social: 0.45, institutional: -0.25, environmental: 0.05, trade: 0.75 },
        },
        IdeologyPreset {
            id: "conservadurismo".into(),
            label: "Conservadurismo".into(),
            short_desc: "Orden institucional, tradición y disciplina fiscal".into(),
            vector: IdeologyVector { economic: 0.45, social: -0.65, institutional: 0.15, environmental: -0.20, trade: 0.30 },
        },
        IdeologyPreset {
            id: "progresismo".into(),
            label: "Progresismo".into(),
            short_desc: "Derechos civiles, equidad y reformas sociales".into(),
            vector: IdeologyVector { economic: -0.40, social: 0.78, institutional: -0.10, environmental: 0.55, trade: 0.05 },
        },
        IdeologyPreset {
            id: "populismo".into(),
            label: "Populismo Social".into(),
            short_desc: "Gasto social fuerte y soberanía económica".into(),
            vector: IdeologyVector { economic: -0.62, social: 0.15, institutional: 0.45, environmental: 0.05, trade: -0.35 },
        },
        IdeologyPreset {
            id: "nacionalismo".into(),
            label: "Nacionalismo".into(),
            short_desc: "Industria nacional, proteccionismo y unidad".into(),
            vector: IdeologyVector { economic: -0.25, social: -0.25, institutional: 0.50, environmental: -0.15, trade: -0.75 },
        },
        IdeologyPreset {
            id: "ecologismo".into(),
            label: "Ecologismo".into(),
            short_desc: "Transición energética y protección ambiental".into(),
            vector: IdeologyVector { economic: -0.20, social: 0.50, institutional: -0.20, environmental: 0.90, trade: 0.15 },
        },
        IdeologyPreset {
            id: "libertarismo".into(),
            label: "Libertarismo".into(),
            short_desc: "Mínimo Estado, baja tributación y desregulación".into(),
            vector: IdeologyVector { economic: 0.92, social: 0.25, institutional: -0.55, environmental: -0.35, trade: 0.85 },
        },
        IdeologyPreset {
            id: "socialismo".into(),
            label: "Socialismo".into(),
            short_desc: "Control público estratégico y alta redistribución".into(),
            vector: IdeologyVector { economic: -0.90, social: 0.55, institutional: 0.35, environmental: 0.35, trade: -0.65 },
        },
        IdeologyPreset {
            id: "federalismo".into(),
            label: "Federalismo".into(),
            short_desc: "Autonomía fuerte para estados y provincias".into(),
            vector: IdeologyVector { economic: 0.05, social: 0.05, institutional: -0.82, environmental: 0.10, trade: 0.20 },
        },
        IdeologyPreset {
            id: "centrismo".into(),
            label: "Centro Pragmático".into(),
            short_desc: "Acuerdos moderados y estabilidad económica".into(),
            vector: IdeologyVector { economic: 0.05, social: 0.05, institutional: 0.0, environmental: 0.15, trade: 0.25 },
        },
        IdeologyPreset {
            id: "democracia_cristiana".into(),
            label: "Humanismo Cívico".into(),
            short_desc: "Solidaridad comunitaria y valores familiares".into(),
            vector: IdeologyVector { economic: -0.05, social: -0.35, institutional: -0.25, environmental: 0.20, trade: 0.15 },
        },
    ]
}

/// Busca el vector base de una ideología por su identificador; si no existe devuelve Centro.
pub fn find_ideology_preset(id: &str) -> IdeologyPreset {
    let clean = id.trim().to_lowercase();
    ideology_catalog()
        .into_iter()
        .find(|p| p.id == clean || p.label.to_lowercase() == clean)
        .unwrap_or_else(|| IdeologyPreset {
            id: "centrismo".into(),
            label: "Centro Pragmático".into(),
            short_desc: "Acuerdos moderados y estabilidad económica".into(),
            vector: IdeologyVector { economic: 0.05, social: 0.05, institutional: 0.0, environmental: 0.15, trade: 0.25 },
        })
}

/// Combina 1 o 2 ideologías seleccionadas en un vector ideológico de 5 ejes.
/// Cuando hay 2 ideologías, la principal aporta 62% y la secundaria 38%.
pub fn combine_ideologies(primary_id: &str, secondary_id: Option<&str>) -> IdeologyVector {
    let p = find_ideology_preset(primary_id).vector;
    let mut out = match secondary_id.map(str::trim).filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("none") && !s.eq_ignore_ascii_case("ninguna") && !s.eq_ignore_ascii_case(primary_id)) {
        Some(sec) => {
            let s = find_ideology_preset(sec).vector;
            IdeologyVector {
                economic: p.economic * 0.62 + s.economic * 0.38,
                social: p.social * 0.62 + s.social * 0.38,
                institutional: p.institutional * 0.62 + s.institutional * 0.38,
                environmental: p.environmental * 0.62 + s.environmental * 0.38,
                trade: p.trade * 0.62 + s.trade * 0.38,
            }
        }
        None => p,
    };
    out.clamp_all();
    out
}

/// Devuelve el nombre legible de una ideología por id.
pub fn ideology_label(id: &str) -> String {
    find_ideology_preset(id).label
}

/// Género gramatical para concordancia de nombres aleatorios y estilo de retrato SVG.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
pub enum GenderPresentation {
    Feminine,
    Masculine,
    Neutral,
}

fn default_occupation() -> String {
    "Político profesional".to_string()
}

fn default_salary() -> f64 {
    55_000.0
}

fn default_ideology_tag() -> String {
    "centrismo".to_string()
}

/// Ficha de un político, líder de partido, secretario, presidente o legislador.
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
    #[serde(default = "default_occupation")]
    pub occupation: String,
    #[serde(default = "default_salary")]
    pub monthly_salary: f64,
    #[serde(default = "default_ideology_tag")]
    pub ideology_primary: String,
    #[serde(default)]
    pub ideology_secondary: Option<String>,
    pub ideology: IdeologyVector,
    pub loyalty: f32,
    pub charisma: f32,
    pub svg_color: String,
}

/// Partido político (existente o fundado por el jugador) con 1 o 2 ideologías.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PoliticalParty {
    pub id: String,
    pub name: String,
    pub acronym: String,
    pub color_hex: String,
    #[serde(default = "default_ideology_tag")]
    pub primary_ideology: String,
    #[serde(default)]
    pub secondary_ideology: Option<String>,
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
    /// Secretario General asignado (persona elegida del partido o creada por el jugador).
    #[serde(default)]
    pub secretary: Option<Politician>,
    /// Apoyo porcentual [0.0..100.0] indexado por state_id.
    pub state_support: HashMap<String, f32>,
    /// Historial reciente de encuestas nacionales para gráficas.
    pub support_history: Vec<f32>,
    /// Relación diplomática/parlamentaria con el partido jugador [-1.0..1.0].
    pub relation_with_player: f32,
    /// Mapa de relaciones [-1.0..1.0] con cada otro partido (por party_id).
    #[serde(default)]
    pub relations: HashMap<String, f32>,
    /// Indica si forma parte de la coalición oficialista o pacto legislativo.
    pub in_coalition: bool,
}

/// Clasificación legible de la relación diplomática entre dos partidos.
pub fn relation_tier(value: f32) -> &'static str {
    if value >= 0.55 {
        "Aliado"
    } else if value >= 0.20 {
        "Amistoso"
    } else if value > -0.20 {
        "Neutral"
    } else if value > -0.55 {
        "Tenso"
    } else {
        "Rival"
    }
}

/// Calcula la afinidad/relación inicial [-0.95..0.90] entre dos partidos según sus ideologías.
pub fn compute_ideological_relation(a: &PoliticalParty, b: &PoliticalParty) -> f32 {
    if a.id == b.id {
        return 1.0;
    }
    let dist = a.ideology.distance(&b.ideology);
    let mut rel = 0.72 - dist * 1.65;

    // Bonus cuando comparten una o ambas etiquetas ideológicas declaradas.
    let a_sec = a.secondary_ideology.as_deref().unwrap_or("");
    let b_sec = b.secondary_ideology.as_deref().unwrap_or("");
    if a.primary_ideology == b.primary_ideology {
        rel += 0.22;
    }
    if (!a_sec.is_empty() && a_sec == b_sec)
        || (!a_sec.is_empty() && a_sec == b.primary_ideology)
        || (!b_sec.is_empty() && b_sec == a.primary_ideology)
    {
        rel += 0.14;
    }

    // Penalización adicional cuando hay choque frontal en economía y valores sociales.
    if a.ideology.economic * b.ideology.economic < -0.22 {
        rel -= 0.12;
    }
    if a.ideology.social * b.ideology.social < -0.25 {
        rel -= 0.10;
    }
    rel.clamp(-0.95, 0.90)
}

/// Vista serializable de la relación de un partido con otro para mostrar en la UI.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartyRelationInfo {
    pub party_id: String,
    pub name: String,
    pub acronym: String,
    pub color_hex: String,
    pub primary_ideology: String,
    pub secondary_ideology: Option<String>,
    pub relation: f32,
    pub affinity: f32,
    pub tier: String,
    pub in_coalition: bool,
}

/// Datos enviados al crear un secretario o persona personalizada.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomPersonSpec {
    pub full_name: String,
    pub age: u8,
    pub gender: String,
    pub occupation: String,
    pub monthly_salary: f64,
    pub ideology_primary: String,
    #[serde(default)]
    pub ideology_secondary: Option<String>,
    pub seed: u64,
}

/// Datos enviados al fundar un partido nuevo con 1 o 2 ideologías y secretario.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomPartySpec {
    pub name: String,
    pub acronym: String,
    pub color_hex: String,
    pub primary_ideology: String,
    #[serde(default)]
    pub secondary_ideology: Option<String>,
    pub ideology_override: Option<IdeologyVector>,
    pub leader: CustomPersonSpec,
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

fn default_government_type() -> String {
    "presidential_republic".to_string()
}

/// Determina la arquitectura 3D de la cámara según el tipo de gobierno del país.
pub fn default_chamber_layout(gov_type: &str) -> &'static str {
    match gov_type.trim().to_lowercase().as_str() {
        "parliamentary" | "parliamentary_republic" | "constitutional_monarchy" | "westminster" => {
            "benches"
        }
        "assembly" | "peoples_republic" | "unicameral_large" | "convention" => "tiered_rows",
        "executive_council" | "autocracy" | "junta" | "monarchy" | "council" => "council",
        _ => "semicircle",
    }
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
    #[serde(default = "default_government_type")]
    pub government_type: String,
    #[serde(default)]
    pub chamber_layout: String,
}

fn default_slate_mode() -> String {
    "auto".to_string()
}

/// Candidato a diputado/a para las elecciones parlamentarias (elección manual o automática).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeputyCandidate {
    pub id: u64,
    pub seed: u64,
    pub full_name: String,
    pub gender: GenderPresentation,
    pub age: u8,
    pub occupation: String,
    pub state_id: String,
    pub state_name: String,
    pub party_id: String,
    pub ideology_primary: String,
    #[serde(default)]
    pub ideology_secondary: Option<String>,
    pub ideology: IdeologyVector,
    pub charisma: f32,
    pub loyalty: f32,
    pub list_order: u32,
    pub selected: bool,
}

/// Lista de candidatos parlamentarios del partido jugador para la próxima elección.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DeputyElectionSlate {
    #[serde(default)]
    pub election_active: bool,
    #[serde(default = "default_slate_mode")]
    pub mode: String, // "auto" | "manual"
    #[serde(default)]
    pub max_candidates: u32,
    #[serde(default)]
    pub party_id: String,
    #[serde(default)]
    pub last_cycle_day: u64,
    #[serde(default)]
    pub pool: Vec<DeputyCandidate>,
}

impl Default for DeputyElectionSlate {
    fn default() -> Self {
        Self {
            election_active: false,
            mode: default_slate_mode(),
            max_candidates: 0,
            party_id: String::new(),
            last_cycle_day: 0,
            pool: Vec::new(),
        }
    }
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
    #[serde(default)]
    pub deputy_slate: DeputyElectionSlate,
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
    #[serde(default)]
    pub player_primary_ideology: String,
    #[serde(default)]
    pub player_secondary_ideology: Option<String>,
    #[serde(default)]
    pub player_secretary_name: String,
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
