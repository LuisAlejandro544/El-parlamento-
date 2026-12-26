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
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Default)]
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

/// Tipo jurídico de una ley o proyecto legislativo.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum LawType {
    #[default]
    Normal,
    Constitutional,
}

impl LawType {
    pub fn as_key(self) -> &'static str {
        match self {
            LawType::Normal => "normal",
            LawType::Constitutional => "constitutional",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            LawType::Normal => "Ley normal",
            LawType::Constitutional => "Ley constitucional",
        }
    }

    pub fn from_key(raw: &str) -> Self {
        match raw.trim().to_lowercase().as_str() {
            "constitutional" | "constitucional" | "reforma_constitucional" => {
                LawType::Constitutional
            }
            _ => LawType::Normal,
        }
    }
}

/// Modalidad de votación / umbral de aprobación reusable entre distintos países.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Default)]
#[serde(rename_all = "snake_case")]
pub enum VotingThreshold {
    /// Más votos a favor que en contra entre los presentes (`sí > no`).
    SimpleMajority,
    /// `50% + 1` sobre el total de escaños de la cámara.
    #[default]
    AbsoluteMajority,
    /// Tres quintas partes (`3/5`, 60%) del total de escaños.
    ThreeFifths,
    /// Dos terceras partes (`2/3`, 66.7%) del total de escaños.
    TwoThirds,
    /// Supermayoría definida por `CountryMeta.supermajority_ratio`.
    Supermajority,
    /// Unanimidad de los votos válidos (sin votos en contra).
    Unanimity,
    /// Pluralidad / mayoría relativa.
    Plurality,
}

impl VotingThreshold {
    pub fn as_key(self) -> &'static str {
        match self {
            VotingThreshold::SimpleMajority => "simple_majority",
            VotingThreshold::AbsoluteMajority => "absolute_majority",
            VotingThreshold::ThreeFifths => "three_fifths",
            VotingThreshold::TwoThirds => "two_thirds",
            VotingThreshold::Supermajority => "supermajority",
            VotingThreshold::Unanimity => "unanimity",
            VotingThreshold::Plurality => "plurality",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            VotingThreshold::SimpleMajority => "Mayoría simple (sí > no)",
            VotingThreshold::AbsoluteMajority => "Mayoría absoluta (50% + 1)",
            VotingThreshold::ThreeFifths => "Mayoría calificada (3/5)",
            VotingThreshold::TwoThirds => "Mayoría calificada (2/3)",
            VotingThreshold::Supermajority => "Supermayoría del país",
            VotingThreshold::Unanimity => "Unanimidad",
            VotingThreshold::Plurality => "Pluralidad (relativa)",
        }
    }

    pub fn from_key(raw: &str) -> Self {
        match raw.trim().to_lowercase().as_str() {
            "simple_majority" | "simple" => VotingThreshold::SimpleMajority,
            "absolute_majority" | "absoluta" | "50_plus_1" | "half_plus_one" => {
                VotingThreshold::AbsoluteMajority
            }
            "three_fifths" | "3_5" | "tres_quintos" => VotingThreshold::ThreeFifths,
            "two_thirds" | "2_3" | "dos_tercios" => VotingThreshold::TwoThirds,
            "supermajority" | "supermayoria" => VotingThreshold::Supermajority,
            "unanimity" | "unanimidad" => VotingThreshold::Unanimity,
            "plurality" | "pluralidad" | "relativa" => VotingThreshold::Plurality,
            _ => VotingThreshold::AbsoluteMajority,
        }
    }

    pub fn is_qualified(self) -> bool {
        matches!(
            self,
            VotingThreshold::ThreeFifths
                | VotingThreshold::TwoThirds
                | VotingThreshold::Supermajority
                | VotingThreshold::Unanimity
        )
    }

    /// Calcula el número entero de votos requeridos según el tamaño de la cámara y votos válidos.
    pub fn required_votes(
        self,
        total_seats: u32,
        valid_votes: u32,
        country_supermajority_ratio: f32,
    ) -> u32 {
        let total = total_seats.max(1);
        let valid = valid_votes.max(1);
        match self {
            VotingThreshold::SimpleMajority | VotingThreshold::Plurality => (valid / 2) + 1,
            VotingThreshold::AbsoluteMajority => (total / 2) + 1,
            VotingThreshold::ThreeFifths => ((total as f64 * 0.60).ceil() as u32).max(1),
            VotingThreshold::TwoThirds => ((total as f64 * (2.0 / 3.0)).ceil() as u32).max(1),
            VotingThreshold::Supermajority => {
                let ratio = (country_supermajority_ratio as f64).clamp(0.50, 1.0);
                ((total as f64 * ratio).ceil() as u32).max(1)
            }
            VotingThreshold::Unanimity => valid,
        }
    }

    /// Evalúa si el conteo `(yes, no)` aprueba una votación bajo esta regla.
    pub fn is_approved(
        self,
        yes: u32,
        no: u32,
        total_seats: u32,
        country_supermajority_ratio: f32,
    ) -> bool {
        let valid = yes.saturating_add(no);
        if valid == 0 {
            return false;
        }
        match self {
            VotingThreshold::SimpleMajority | VotingThreshold::Plurality => yes > no,
            VotingThreshold::Unanimity => no == 0 && yes > 0,
            VotingThreshold::AbsoluteMajority
            | VotingThreshold::ThreeFifths
            | VotingThreshold::TwoThirds
            | VotingThreshold::Supermajority => {
                let base_seats = total_seats.max(valid);
                yes >= self.required_votes(base_seats, valid, country_supermajority_ratio)
            }
        }
    }
}

/// Entrada descriptiva de un umbral de votación para exponerlo por FFI a la interfaz.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VotingThresholdInfo {
    pub id: String,
    pub label: String,
    pub description: String,
    pub qualified: bool,
}

/// Catálogo completo de formas de votación soportadas por el motor (incluidas las reservadas para otros países).
pub fn voting_threshold_catalog() -> Vec<VotingThresholdInfo> {
    vec![
        VotingThresholdInfo {
            id: VotingThreshold::AbsoluteMajority.as_key().into(),
            label: VotingThreshold::AbsoluteMajority.label().into(),
            description: "Requiere más de la mitad del total de escaños (50% + 1).".into(),
            qualified: false,
        },
        VotingThresholdInfo {
            id: VotingThreshold::SimpleMajority.as_key().into(),
            label: VotingThreshold::SimpleMajority.label().into(),
            description: "Aprobación si los votos a favor superan a los votos en contra presentes.".into(),
            qualified: false,
        },
        VotingThresholdInfo {
            id: VotingThreshold::ThreeFifths.as_key().into(),
            label: VotingThreshold::ThreeFifths.label().into(),
            description: "Requiere al menos 60% del total de curules.".into(),
            qualified: true,
        },
        VotingThresholdInfo {
            id: VotingThreshold::TwoThirds.as_key().into(),
            label: VotingThreshold::TwoThirds.label().into(),
            description: "Estándar para reformas constitucionales: 2/3 del total.".into(),
            qualified: true,
        },
        VotingThresholdInfo {
            id: VotingThreshold::Supermajority.as_key().into(),
            label: VotingThreshold::Supermajority.label().into(),
            description: "Usa la proporción de supermayoría configurada en el país.".into(),
            qualified: true,
        },
        VotingThresholdInfo {
            id: VotingThreshold::Unanimity.as_key().into(),
            label: VotingThreshold::Unanimity.label().into(),
            description: "Exige consenso absoluto sin votos en contra.".into(),
            qualified: true,
        },
        VotingThresholdInfo {
            id: VotingThreshold::Plurality.as_key().into(),
            label: VotingThreshold::Plurality.label().into(),
            description: "Gana la opción con mayor número relativo de votos.".into(),
            qualified: false,
        },
    ]
}

/// Ley vigente en el ordenamiento jurídico del país.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Law {
    pub id: String,
    pub title: String,
    pub category: String,
    #[serde(default)]
    pub law_type: LawType,
    #[serde(default)]
    pub voting_threshold: VotingThreshold,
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
    #[serde(default)]
    pub law_type: LawType,
    #[serde(default)]
    pub voting_threshold: VotingThreshold,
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

/// Fuente de comunicación disponible para dar discursos programados en el calendario.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaOutlet {
    pub id: String,
    pub name: String,
    /// "radio" | "tv" | "social"
    pub channel: String,
    pub channel_label: String,
    /// "izquierda" | "centro" | "derecha"
    pub audience_leaning: String,
    pub leaning_label: String,
    /// -1.0 izquierda .. 0.0 centro .. +1.0 derecha
    pub leaning_value: f32,
    /// Multiplicador de alcance/impacto mediático.
    pub reach: f32,
    pub cost: f64,
}

/// Catálogo de medios (radio, TV y redes sociales) con audiencia derecha, centro o izquierda.
pub fn media_outlets_catalog() -> Vec<MediaOutlet> {
    vec![
        MediaOutlet {
            id: "radio_izq".into(),
            name: "Radio Popular AM".into(),
            channel: "radio".into(),
            channel_label: "Radio".into(),
            audience_leaning: "izquierda".into(),
            leaning_label: "Izquierda".into(),
            leaning_value: -0.65,
            reach: 0.90,
            cost: 35_000.0,
        },
        MediaOutlet {
            id: "radio_cen".into(),
            name: "Radio Horizonte FM".into(),
            channel: "radio".into(),
            channel_label: "Radio".into(),
            audience_leaning: "centro".into(),
            leaning_label: "Centro".into(),
            leaning_value: 0.0,
            reach: 0.95,
            cost: 40_000.0,
        },
        MediaOutlet {
            id: "radio_der".into(),
            name: "Radio Nacional 98.5".into(),
            channel: "radio".into(),
            channel_label: "Radio".into(),
            audience_leaning: "derecha".into(),
            leaning_label: "Derecha".into(),
            leaning_value: 0.65,
            reach: 0.92,
            cost: 45_000.0,
        },
        MediaOutlet {
            id: "tv_izq".into(),
            name: "TV Ciudad Pública".into(),
            channel: "tv".into(),
            channel_label: "TV".into(),
            audience_leaning: "izquierda".into(),
            leaning_label: "Izquierda".into(),
            leaning_value: -0.65,
            reach: 1.35,
            cost: 95_000.0,
        },
        MediaOutlet {
            id: "tv_cen".into(),
            name: "Televisión Abierta 4".into(),
            channel: "tv".into(),
            channel_label: "TV".into(),
            audience_leaning: "centro".into(),
            leaning_label: "Centro".into(),
            leaning_value: 0.0,
            reach: 1.50,
            cost: 120_000.0,
        },
        MediaOutlet {
            id: "tv_der".into(),
            name: "Canal 7 Noticiero".into(),
            channel: "tv".into(),
            channel_label: "TV".into(),
            audience_leaning: "derecha".into(),
            leaning_label: "Derecha".into(),
            leaning_value: 0.65,
            reach: 1.40,
            cost: 110_000.0,
        },
        MediaOutlet {
            id: "social_izq".into(),
            name: "Tendencia Joven".into(),
            channel: "social".into(),
            channel_label: "Redes".into(),
            audience_leaning: "izquierda".into(),
            leaning_label: "Izquierda".into(),
            leaning_value: -0.65,
            reach: 1.15,
            cost: 50_000.0,
        },
        MediaOutlet {
            id: "social_cen".into(),
            name: "Foro Viral".into(),
            channel: "social".into(),
            channel_label: "Redes".into(),
            audience_leaning: "centro".into(),
            leaning_label: "Centro".into(),
            leaning_value: 0.0,
            reach: 1.22,
            cost: 60_000.0,
        },
        MediaOutlet {
            id: "social_der".into(),
            name: "Red Pulso Digital".into(),
            channel: "social".into(),
            channel_label: "Redes".into(),
            audience_leaning: "derecha".into(),
            leaning_label: "Derecha".into(),
            leaning_value: 0.65,
            reach: 1.18,
            cost: 55_000.0,
        },
    ]
}

/// Discurso programado en el calendario para emitirse en un medio de comunicación.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ScheduledSpeech {
    pub id: u64,
    pub party_id: String,
    pub scheduled_day: u64,
    pub outlet_id: String,
    pub outlet_name: String,
    pub channel: String,
    pub audience_leaning: String,
    /// "praise_party" | "attack_party" | "praise_ideology" | "attack_ideology" | "encourage_vote"
    pub action_kind: String,
    pub target_id: String,
    pub target_label: String,
    pub tone: String,
    pub cost: f64,
    pub completed: bool,
    #[serde(default)]
    pub result_summary: String,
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

/// Estado del poder ejecutivo (Presidencia y Vicepresidencia).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresidentState {
    pub leader: Politician,
    #[serde(default)]
    pub vice_president: Option<Politician>,
    pub approval_rating: f32,
    pub term_start_day: u64,
    pub term_end_day: u64,
    /// Día de votación de la elección parlamentaria.
    pub next_election_day: u64,
    /// Día en el que inicia el proceso electoral parlamentario y se disuelve el Parlamento.
    #[serde(default)]
    pub parliament_election_start_day: u64,
    /// Día de votación de la elección presidencial (y vicepresidencial).
    #[serde(default)]
    pub presidential_election_day: u64,
    pub vetoes_issued: u32,
    pub laws_signed: u32,
    pub last_election_results: HashMap<String, f32>,
    pub runoff_pending: bool,
    pub runoff_candidates: Vec<String>,
}

fn default_gdp_b() -> f64 { 620.0 }
fn default_pop_m() -> f64 { 52.0 }
fn default_gdp_pc() -> f64 { 11_923.0 }
fn default_rev_b() -> f64 { 145.0 }
fn default_exp_b() -> f64 { 160.0 }
fn default_budget_b() -> f64 { 38.0 }
fn default_theft_rate() -> f32 { 640.0 }
fn default_murder_rate() -> f32 { 18.0 }
fn default_immigration_k() -> f32 { 35.0 }
fn default_democracy_idx() -> f32 { 62.0 }
fn default_happiness_idx() -> f32 { 55.0 }

/// Indicadores macroeconómicos, fiscales y sociales del país.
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
    /// PIB total en miles de millones de USD.
    #[serde(default = "default_gdp_b")]
    pub gdp_billion_usd: f64,
    /// Población total en millones de habitantes.
    #[serde(default = "default_pop_m")]
    pub population_millions: f64,
    /// PIB per cápita anual en USD (`gdp_billion_usd * 1000 / population_millions`).
    #[serde(default = "default_gdp_pc")]
    pub gdp_per_capita_usd: f64,
    /// Ingresos fiscales anuales de la nación en miles de millones USD.
    #[serde(default = "default_rev_b")]
    pub annual_revenue_b: f64,
    /// Gasto público anual en miles de millones USD.
    #[serde(default = "default_exp_b")]
    pub annual_expense_b: f64,
    /// Presupuesto nacional disponible (caja/reserva fiscal) en miles de millones USD.
    #[serde(default = "default_budget_b")]
    pub national_budget_b: f64,
    /// Tasa de robos por cada 100,000 habitantes (menor es mejor).
    #[serde(default = "default_theft_rate")]
    pub theft_rate: f32,
    /// Tasa de homicidios por cada 100,000 habitantes (menor es mejor).
    #[serde(default = "default_murder_rate")]
    pub murder_rate: f32,
    /// Saldo migratorio neto anual en miles de personas.
    #[serde(default = "default_immigration_k")]
    pub immigration_net_k: f32,
    /// Índice de representación democrática (0..100).
    #[serde(default = "default_democracy_idx")]
    pub democracy_index: f32,
    /// Índice de felicidad ciudadana (0..100). Indicador informativo (sin efecto en mecánicas por ahora).
    #[serde(default = "default_happiness_idx")]
    pub happiness_index: f32,
}

impl CountryIndicators {
    /// Recalcula `gdp_per_capita_usd` y `fiscal_balance_pct` tras modificar PIB, ingresos o gasto.
    pub fn recompute_derived(&mut self) {
        let pop = self.population_millions.max(0.5);
        self.gdp_billion_usd = self.gdp_billion_usd.clamp(10.0, 40_000.0);
        self.gdp_per_capita_usd = ((self.gdp_billion_usd * 1000.0) / pop).round();
        self.annual_revenue_b = self.annual_revenue_b.clamp(1.0, 15_000.0);
        self.annual_expense_b = self.annual_expense_b.clamp(1.0, 15_000.0);
        self.national_budget_b = self.national_budget_b.clamp(0.0, 10_000.0);
        let balance_b = self.annual_revenue_b - self.annual_expense_b;
        self.fiscal_balance_pct = ((balance_b / self.gdp_billion_usd) * 100.0) as f32;
        self.theft_rate = self.theft_rate.clamp(20.0, 2_500.0);
        self.murder_rate = self.murder_rate.clamp(0.5, 120.0);
        self.immigration_net_k = self.immigration_net_k.clamp(-800.0, 1_500.0);
        self.democracy_index = self.democracy_index.clamp(10.0, 98.0);
        self.happiness_index = self.happiness_index.clamp(5.0, 98.0);
        self.inflation = self.inflation.clamp(0.1, 120.0);
        self.unemployment = self.unemployment.clamp(1.0, 45.0);
        self.security_index = (100.0 - (self.theft_rate * 0.032 + self.murder_rate * 1.15)).clamp(8.0, 96.0);
    }
}

/// Información de una de las 7 categorías reales de leyes con su clave de icono SVG.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LawCategoryInfo {
    pub id: String,
    pub label: String,
    pub icon_uri: String,
    pub committee_role: String,
}

/// Catálogo oficial de las 10 categorías legislativas con sus iconos vectoriales `svg://cat/...`.
pub fn law_category_catalog() -> Vec<LawCategoryInfo> {
    vec![
        LawCategoryInfo { id: "robo".into(), label: "Robo".into(), icon_uri: "svg://cat/robo/48".into(), committee_role: "seguridad".into() },
        LawCategoryInfo { id: "asesinato".into(), label: "Asesinato".into(), icon_uri: "svg://cat/asesinato/48".into(), committee_role: "justicia".into() },
        LawCategoryInfo { id: "pib".into(), label: "PIB".into(), icon_uri: "svg://cat/pib/48".into(), committee_role: "economia".into() },
        LawCategoryInfo { id: "inmigracion".into(), label: "Inmigración".into(), icon_uri: "svg://cat/inmigracion/48".into(), committee_role: "interior".into() },
        LawCategoryInfo { id: "representacion".into(), label: "Representación democrática".into(), icon_uri: "svg://cat/representacion/48".into(), committee_role: "asuntos_constitucionales".into() },
        LawCategoryInfo { id: "inflacion".into(), label: "Inflación".into(), icon_uri: "svg://cat/inflacion/48".into(), committee_role: "finanzas".into() },
        LawCategoryInfo { id: "impuestos".into(), label: "Impuestos".into(), icon_uri: "svg://cat/impuestos/48".into(), committee_role: "finanzas".into() },
        LawCategoryInfo { id: "justicia".into(), label: "Justicia y Anticorrupción".into(), icon_uri: "svg://cat/justicia/48".into(), committee_role: "justicia".into() },
        LawCategoryInfo { id: "trabajo".into(), label: "Trabajo y Pensiones".into(), icon_uri: "svg://cat/trabajo/48".into(), committee_role: "economia".into() },
        LawCategoryInfo { id: "educacion".into(), label: "Educación".into(), icon_uri: "svg://cat/educacion/48".into(), committee_role: "asuntos_constitucionales".into() },
    ]
}

/// Impactos reales cuantitativos que produce una ley promulgada sobre la nación.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, Default)]
pub struct LawImpacts {
    /// Cambio porcentual en el PIB total (ej. +1.8 o -0.6).
    pub gdp_pct_delta: f32,
    /// Cambio porcentual en ingresos anuales de la nación.
    pub revenue_pct_delta: f32,
    /// Cambio porcentual en gasto público anual.
    pub expense_pct_delta: f32,
    /// Variación en puntos porcentuales de inflación.
    pub inflation_delta: f32,
    /// Variación en puntos porcentuales de desempleo.
    pub unemployment_delta: f32,
    /// Variación de la tasa de robo (por 100k hab.; negativo = mejora).
    pub theft_delta: f32,
    /// Variación de la tasa de homicidios (por 100k hab.; negativo = mejora).
    pub murder_delta: f32,
    /// Variación de migración neta (en miles/año).
    pub immigration_delta: f32,
    /// Variación del índice de representación democrática (0..100).
    pub democracy_delta: f32,
    /// Variación de aprobación presidencial/ciudadana.
    pub approval_delta: f32,
    /// Variación del índice de felicidad ciudadana (solo indicador visual por ahora).
    #[serde(default)]
    pub happiness_delta: f32,
}

/// Plantilla de una ley real del catálogo (30 leyes reales en 10 categorías).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LawCatalogEntry {
    pub id: String,
    pub title: String,
    pub category: String,
    pub law_type: LawType,
    pub voting_threshold: VotingThreshold,
    pub summary: String,
    /// Complejidad jurídica (1 = rápida, 5 = reforma estructural/constitucional).
    pub complexity: u8,
    /// Días base de redacción antes de ajustar por habilidad del miembro asignado.
    pub base_draft_days: u32,
    /// Comisión o puesto competente (`finanzas`, `seguridad`, `interior`, `economia`, `justicia`, `asuntos_constitucionales`).
    pub committee_role: String,
    pub ideology: IdeologyVector,
    pub impacts: LawImpacts,
}

/// Opción seleccionable (beneficio o sacrificio obligatorio) al crear una ley personalizada.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomLawOption {
    pub id: String,
    /// Categoría específica (`"robo"`, `"pib"`, etc.) o `"all"` si aplica a cualquier ley.
    pub category: String,
    /// `"benefit"` | `"sacrifice"`
    pub kind: String,
    pub label: String,
    pub description: String,
    /// Coste en puntos (beneficio) o crédito en puntos (sacrificio).
    pub points: u8,
    pub ideology: IdeologyVector,
    pub impacts: LawImpacts,
}

/// Especificación enviada desde la UI nativa para crear una ley personalizada en redacción.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomLawSpec {
    pub title: String,
    #[serde(default)]
    pub summary: String,
    pub category: String,
    #[serde(default)]
    pub law_type: LawType,
    #[serde(default)]
    pub voting_threshold: VotingThreshold,
    pub benefit_ids: Vec<String>,
    pub sacrifice_ids: Vec<String>,
    pub drafter_id: u64,
}

/// Puesto o presidencia de comisión parlamentaria (ej. Finanzas, Seguridad, Interior).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CommitteeRoleSeat {
    pub role_id: String,
    pub title: String,
    pub holder_party_id: String,
    #[serde(default)]
    pub holder_politician_id: Option<u64>,
    #[serde(default)]
    pub holder_name: String,
}

/// Estado del ciclo de vida de una ley redactada por un miembro del partido.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum LawDraftStatus {
    Drafting,
    Ready,
    Scheduled,
    InDiscussion,
    Passed,
    Rejected,
    Postponed,
}

/// Tarea de redacción, biblioteca lista y programación de presentación de una ley real.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LawDraftTask {
    pub id: u64,
    pub catalog_id: String,
    pub title: String,
    pub category: String,
    pub law_type: LawType,
    pub voting_threshold: VotingThreshold,
    pub summary: String,
    pub committee_role: String,
    pub complexity: u8,
    pub drafter_id: u64,
    pub drafter_name: String,
    pub progress_days: u32,
    pub total_days: u32,
    pub status: LawDraftStatus,
    #[serde(default)]
    pub scheduled_day: Option<u64>,
    #[serde(default)]
    pub presenter_id: Option<u64>,
    #[serde(default)]
    pub presenter_name: String,
    #[serde(default)]
    pub presenter_has_committee_post: bool,
    pub ideology: IdeologyVector,
    pub impacts: LawImpacts,
    pub chamber_target: String,
}

/// Postura y cálculo realista de cada bancada durante la discusión de una ley.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PartyDebateStance {
    pub party_id: String,
    pub party_name: String,
    pub acronym: String,
    pub color_hex: String,
    pub seats: u32,
    /// `"approve"` | `"reject"` | `"abstain"` | `"free_vote"`
    pub stance: String,
    /// Componente por amistad/relación con tu partido (-1..+1).
    pub friendliness: f32,
    /// Componente por beneficio objetivo a la nación (-1..+1).
    pub nation_benefit: f32,
    /// Componente por afinidad ideológica con la ley (-1..+1).
    pub party_alignment: f32,
    /// Puntaje combinado de apoyo (-1..+1).
    pub support_score: f32,
    pub reason: String,
}

/// Intervención hablada en cámara (construida desde los archivos `.txt` moddeables).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DebateLine {
    pub speaker_name: String,
    pub party_acronym: String,
    pub color_hex: String,
    pub role: String,
    pub stance: String,
    pub text: String,
}

/// Sesión activa de discusión parlamentaria (se ejecuta el mismo día salvo prórroga realista).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct LawDiscussionSession {
    pub draft_id: u64,
    pub title: String,
    pub category: String,
    pub law_type: LawType,
    pub voting_threshold: VotingThreshold,
    pub chamber_name: String,
    pub committee_role: String,
    pub presenter_name: String,
    pub presenter_has_committee_post: bool,
    pub day: u64,
    pub round: u32,
    pub postponed_once: bool,
    pub resolved: bool,
    pub approved: bool,
    pub can_postpone: bool,
    pub votes_yes: u32,
    pub votes_no: u32,
    pub votes_abstain: u32,
    pub required_votes: u32,
    pub total_seats: u32,
    pub impacts: LawImpacts,
    pub party_stances: Vec<PartyDebateStance>,
    pub lines: Vec<DebateLine>,
    pub last_note: String,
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

fn default_true() -> bool {
    true
}

fn default_constitutional_threshold() -> VotingThreshold {
    VotingThreshold::TwoThirds
}

/// Configuración del país jugable y sus reglas electorales y legislativas.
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
    #[serde(default)]
    pub normal_law_threshold: VotingThreshold,
    #[serde(default = "default_constitutional_threshold")]
    pub constitutional_law_threshold: VotingThreshold,
    #[serde(default = "default_true")]
    pub has_vice_president: bool,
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

/// Fórmula presidencial y vicepresidencial del partido del jugador.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PresidentialTicket {
    #[serde(default)]
    pub election_active: bool,
    #[serde(default)]
    pub election_day: u64,
    #[serde(default)]
    pub party_id: String,
    #[serde(default = "default_slate_mode")]
    pub mode: String, // "auto" | "manual"
    #[serde(default)]
    pub president_candidate_id: Option<u64>,
    #[serde(default)]
    pub vice_president_candidate_id: Option<u64>,
    #[serde(default)]
    pub pool: Vec<DeputyCandidate>,
}

impl Default for PresidentialTicket {
    fn default() -> Self {
        Self {
            election_active: false,
            election_day: 0,
            party_id: String::new(),
            mode: default_slate_mode(),
            president_candidate_id: None,
            vice_president_candidate_id: None,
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
    #[serde(default)]
    pub scheduled_speeches: Vec<ScheduledSpeech>,
    #[serde(default = "default_personal_support")]
    pub leader_personal_support: f32,
    #[serde(default)]
    pub parliament_dissolved: bool,
    pub news: Vec<NewsItem>,
    #[serde(default)]
    pub deputy_slate: DeputyElectionSlate,
    #[serde(default)]
    pub presidential_ticket: PresidentialTicket,
    #[serde(default)]
    pub law_drafts: Vec<LawDraftTask>,
    #[serde(default)]
    pub committees: Vec<CommitteeRoleSeat>,
    #[serde(default)]
    pub active_discussion: Option<LawDiscussionSession>,
    pub next_id: u64,
    pub lua_version: String,
    pub engine_version: String,
}

/// Resumen liviano enviado en cada frame/tick a la interfaz.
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
    #[serde(default)]
    pub vice_president_name: String,
    pub president_party_id: String,
    pub president_approval: f32,
    pub days_to_election: i64,
    #[serde(default)]
    pub parliament_election_start_day: u64,
    #[serde(default)]
    pub presidential_election_day: u64,
    #[serde(default)]
    pub parliament_dissolved: bool,
    #[serde(default = "default_personal_support")]
    pub leader_personal_support: f32,
    #[serde(default)]
    pub pending_speeches_count: usize,
    pub active_bills_count: usize,
    #[serde(default)]
    pub drafting_count: usize,
    #[serde(default)]
    pub ready_drafts_count: usize,
    #[serde(default)]
    pub discussion_active: bool,
    pub indicators: CountryIndicators,
    pub latest_news: Option<NewsItem>,
}

fn default_personal_support() -> f32 {
    50.0
}
