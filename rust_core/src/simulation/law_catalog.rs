//! Catálogo de 21 leyes reales distribuidas en las 7 categorías temáticas.
//!
//! Propósito y lógica:
//! - Cada categoría (`robo`, `asesinato`, `pib`, `inmigracion`, `representacion`,
//!   `inflacion`, `impuestos`) tiene 3 leyes realistas con impactos cuantitativos
//!   concretos sobre PIB, presupuesto/ingresos de la nación, criminalidad, migración,
//!   inflación y democracia, además de complejidad y días/meses base de redacción.

use crate::models::{IdeologyVector, LawCatalogEntry, LawImpacts, LawType, VotingThreshold};

fn ideo(economic: f32, social: f32, institutional: f32, environmental: f32, trade: f32) -> IdeologyVector {
    IdeologyVector { economic, social, institutional, environmental, trade }
}

/// Devuelve las 21 leyes reales disponibles para encargar su redacción a un miembro del partido.
pub fn real_law_catalog() -> Vec<LawCatalogEntry> {
    vec![
        // ===================== 1. ROBO (3 leyes) =====================
        LawCatalogEntry {
            id: "ROBO_CAMARAS".into(),
            title: "Red Nacional de Videovigilancia Urbana".into(),
            category: "robo".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::AbsoluteMajority,
            summary: "Financia cámaras con lectura de placas e integración municipal para reducir robos callejeros y vehiculares.".into(),
            complexity: 2,
            base_draft_days: 22,
            committee_role: "seguridad".into(),
            ideology: ideo(0.10, -0.25, 0.25, 0.0, 0.0),
            impacts: LawImpacts {
                gdp_pct_delta: 0.35,
                revenue_pct_delta: 0.20,
                expense_pct_delta: 0.65,
                theft_delta: -75.0,
                murder_delta: -0.9,
                approval_delta: 3.4,
                ..LawImpacts::default()
            },
        },
        LawCatalogEntry {
            id: "ROBO_REINCIDENCIA".into(),
            title: "Endurecimiento Penal contra Robo Reincidente".into(),
            category: "robo".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::AbsoluteMajority,
            summary: "Eleva penas para robo agravado y limita la liberación anticipada en reincidentes.".into(),
            complexity: 3,
            base_draft_days: 35,
            committee_role: "justicia".into(),
            ideology: ideo(0.15, -0.60, 0.35, 0.0, 0.0),
            impacts: LawImpacts {
                gdp_pct_delta: 0.15,
                expense_pct_delta: 0.55,
                theft_delta: -110.0,
                murder_delta: -0.5,
                democracy_delta: -1.2,
                approval_delta: 2.8,
                ..LawImpacts::default()
            },
        },
        LawCatalogEntry {
            id: "ROBO_TRAZABILIDAD".into(),
            title: "Ley de Trazabilidad de Bienes y Recuperación Fiscal".into(),
            category: "robo".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::SimpleMajority,
            summary: "Bloquea la reventa ilegal de equipos y autopartes y multa comercios sin factura verificable.".into(),
            complexity: 2,
            base_draft_days: 18,
            committee_role: "seguridad".into(),
            ideology: ideo(-0.10, -0.10, 0.20, 0.0, 0.15),
            impacts: LawImpacts {
                gdp_pct_delta: 0.25,
                revenue_pct_delta: 0.85,
                expense_pct_delta: 0.15,
                theft_delta: -55.0,
                approval_delta: 1.9,
                ..LawImpacts::default()
            },
        },

        // ===================== 2. ASESINATO (3 leyes) =====================
        LawCatalogEntry {
            id: "ASES_UNIDADES".into(),
            title: "Unidades Especiales Anti-Homicidios".into(),
            category: "asesinato".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::AbsoluteMajority,
            summary: "Crea fiscalías y equipos forenses de respuesta rápida con inteligencia financiera contra el crimen organizado.".into(),
            complexity: 3,
            base_draft_days: 40,
            committee_role: "justicia".into(),
            ideology: ideo(-0.05, -0.35, 0.30, 0.0, 0.0),
            impacts: LawImpacts {
                gdp_pct_delta: 0.65,
                revenue_pct_delta: 0.40,
                expense_pct_delta: 1.15,
                theft_delta: -35.0,
                murder_delta: -4.2,
                approval_delta: 4.5,
                ..LawImpacts::default()
            },
        },
        LawCatalogEntry {
            id: "ASES_ARMAS".into(),
            title: "Control Estricto y Registro Balístico de Armas".into(),
            category: "asesinato".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::AbsoluteMajority,
            summary: "Restringe porte de alto calibre, exige registro digital y sanciona el tráfico ilegal de municiones.".into(),
            complexity: 3,
            base_draft_days: 38,
            committee_role: "seguridad".into(),
            ideology: ideo(-0.20, 0.25, 0.25, 0.0, 0.0),
            impacts: LawImpacts {
                gdp_pct_delta: 0.20,
                revenue_pct_delta: 0.30,
                expense_pct_delta: 0.30,
                murder_delta: -2.8,
                theft_delta: -18.0,
                approval_delta: 1.6,
                ..LawImpacts::default()
            },
        },
        LawCatalogEntry {
            id: "ASES_REFORMA_PENAL".into(),
            title: "Reforma Constitucional del Sistema Penal Acusatorio".into(),
            category: "asesinato".into(),
            law_type: LawType::Constitutional,
            voting_threshold: VotingThreshold::TwoThirds,
            summary: "Reestructura la carrera judicial, elimina vacíos procesales y acelera sentencias por homicidio doloso.".into(),
            complexity: 5,
            base_draft_days: 85,
            committee_role: "asuntos_constitucionales".into(),
            ideology: ideo(0.0, -0.20, 0.40, 0.0, 0.0),
            impacts: LawImpacts {
                gdp_pct_delta: 0.85,
                revenue_pct_delta: 0.55,
                expense_pct_delta: 0.90,
                murder_delta: -5.6,
                theft_delta: -42.0,
                democracy_delta: 2.5,
                approval_delta: 4.8,
                ..LawImpacts::default()
            },
        },

        // ===================== 3. PIB (3 leyes) =====================
        LawCatalogEntry {
            id: "PIB_INFRA".into(),
            title: "Plan Plurianual de Infraestructura Logística".into(),
            category: "pib".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::AbsoluteMajority,
            summary: "Invierte en carreteras, puertos y redes ferroviarias para abaratar fletes e impulsar la producción.".into(),
            complexity: 4,
            base_draft_days: 52,
            committee_role: "economia".into(),
            ideology: ideo(-0.35, 0.05, 0.15, -0.15, 0.35),
            impacts: LawImpacts {
                gdp_pct_delta: 2.40,
                revenue_pct_delta: 1.15,
                expense_pct_delta: 2.30,
                unemployment_delta: -0.9,
                inflation_delta: 0.45,
                approval_delta: 3.1,
                ..LawImpacts::default()
            },
        },
        LawCatalogEntry {
            id: "PIB_PYMES".into(),
            title: "Ley de Desregulación y Crédito a PyMEs".into(),
            category: "pib".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::SimpleMajority,
            summary: "Simplifica licencias de apertura en 48 horas y crea garantías parciales para créditos productivos.".into(),
            complexity: 2,
            base_draft_days: 20,
            committee_role: "economia".into(),
            ideology: ideo(0.55, 0.10, -0.25, 0.0, 0.45),
            impacts: LawImpacts {
                gdp_pct_delta: 1.55,
                revenue_pct_delta: 0.75,
                expense_pct_delta: 0.25,
                unemployment_delta: -0.7,
                approval_delta: 2.6,
                ..LawImpacts::default()
            },
        },
        LawCatalogEntry {
            id: "PIB_ENERGIA".into(),
            title: "Estatuto de Transición Industrial y Energía Limpia".into(),
            category: "pib".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::AbsoluteMajority,
            summary: "Atrae inversión tecnológica y manufactura verde mediante contratos eléctricos estables de largo plazo.".into(),
            complexity: 4,
            base_draft_days: 48,
            committee_role: "economia".into(),
            ideology: ideo(0.20, 0.35, -0.10, 0.80, 0.55),
            impacts: LawImpacts {
                gdp_pct_delta: 1.95,
                revenue_pct_delta: 0.90,
                expense_pct_delta: 0.95,
                inflation_delta: -0.25,
                unemployment_delta: -0.5,
                approval_delta: 2.4,
                ..LawImpacts::default()
            },
        },

        // ===================== 4. INMIGRACIÓN (3 leyes) =====================
        LawCatalogEntry {
            id: "INM_VISAS_TALENTO".into(),
            title: "Programa de Visas Laborales y Talento Calificado".into(),
            category: "inmigracion".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::SimpleMajority,
            summary: "Agiliza permisos para ingenieros, médicos y técnicos con contrato formal y aporte tributario.".into(),
            complexity: 2,
            base_draft_days: 24,
            committee_role: "interior".into(),
            ideology: ideo(0.35, 0.45, -0.10, 0.10, 0.65),
            impacts: LawImpacts {
                gdp_pct_delta: 0.95,
                revenue_pct_delta: 0.80,
                expense_pct_delta: 0.20,
                immigration_delta: 65.0,
                inflation_delta: -0.15,
                approval_delta: 0.8,
                ..LawImpacts::default()
            },
        },
        LawCatalogEntry {
            id: "INM_FRONTERA".into(),
            title: "Ley de Control Fronterizo Biométrico".into(),
            category: "inmigracion".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::AbsoluteMajority,
            summary: "Refuerza puertos de entrada con registro biométrico digital y cooperación contra tráfico de personas.".into(),
            complexity: 3,
            base_draft_days: 34,
            committee_role: "interior".into(),
            ideology: ideo(0.15, -0.55, 0.35, 0.0, -0.45),
            impacts: LawImpacts {
                gdp_pct_delta: -0.15,
                revenue_pct_delta: 0.15,
                expense_pct_delta: 0.85,
                immigration_delta: -55.0,
                theft_delta: -20.0,
                murder_delta: -0.8,
                approval_delta: 1.4,
                ..LawImpacts::default()
            },
        },
        LawCatalogEntry {
            id: "INM_INTEGRACION".into(),
            title: "Estatuto de Regularización e Integración Fiscal".into(),
            category: "inmigracion".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::AbsoluteMajority,
            summary: "Incorpora trabajadores residentes a la seguridad social y financia fondos compensatorios municipales.".into(),
            complexity: 3,
            base_draft_days: 42,
            committee_role: "interior".into(),
            ideology: ideo(-0.35, 0.65, -0.10, 0.15, 0.30),
            impacts: LawImpacts {
                gdp_pct_delta: 0.60,
                revenue_pct_delta: 1.05,
                expense_pct_delta: 0.70,
                immigration_delta: 40.0,
                democracy_delta: 1.5,
                approval_delta: 0.5,
                ..LawImpacts::default()
            },
        },

        // ===================== 5. REPRESENTACIÓN DEMOCRÁTICA (3 leyes) =====================
        LawCatalogEntry {
            id: "REP_BOLETA".into(),
            title: "Reforma de Boleta Única y Auditoría Abierta".into(),
            category: "representacion".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::AbsoluteMajority,
            summary: "Implanta boleta única con conteo ciudadano transmitido en abierto y reduce costos electorales.".into(),
            complexity: 3,
            base_draft_days: 36,
            committee_role: "asuntos_constitucionales".into(),
            ideology: ideo(0.10, 0.35, -0.40, 0.0, 0.10),
            impacts: LawImpacts {
                gdp_pct_delta: 0.25,
                expense_pct_delta: -0.25,
                democracy_delta: 7.5,
                approval_delta: 3.6,
                ..LawImpacts::default()
            },
        },
        LawCatalogEntry {
            id: "REP_PROPORCIONAL".into(),
            title: "Reforma Constitucional de Representación Proporcional".into(),
            category: "representacion".into(),
            law_type: LawType::Constitutional,
            voting_threshold: VotingThreshold::TwoThirds,
            summary: "Equilibra distritos subrepresentados, habilita segunda vuelta legislativa y limita la sobrerrepresentación.".into(),
            complexity: 5,
            base_draft_days: 90,
            committee_role: "asuntos_constitucionales".into(),
            ideology: ideo(-0.10, 0.45, -0.60, 0.0, 0.15),
            impacts: LawImpacts {
                gdp_pct_delta: 0.30,
                democracy_delta: 11.0,
                approval_delta: 3.2,
                ..LawImpacts::default()
            },
        },
        LawCatalogEntry {
            id: "REP_FINANCIAMIENTO".into(),
            title: "Ley de Tope y Transparencia en Campañas".into(),
            category: "representacion".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::ThreeFifths,
            summary: "Recorta subsidios partidarios opacos, obliga registro digital de donantes y sanciona campañas anticipadas.".into(),
            complexity: 3,
            base_draft_days: 32,
            committee_role: "asuntos_constitucionales".into(),
            ideology: ideo(0.0, 0.30, -0.25, 0.0, 0.0),
            impacts: LawImpacts {
                expense_pct_delta: -0.45,
                democracy_delta: 6.0,
                approval_delta: 4.1,
                ..LawImpacts::default()
            },
        },

        // ===================== 6. INFLACIÓN (3 leyes) =====================
        LawCatalogEntry {
            id: "INF_REGLA_FISCAL".into(),
            title: "Regla Constitucional de Disciplina Fiscal".into(),
            category: "inflacion".into(),
            law_type: LawType::Constitutional,
            voting_threshold: VotingThreshold::TwoThirds,
            summary: "Limita la emisión monetaria para cubrir déficit y establece techos de gasto público ligados al PIB.".into(),
            complexity: 5,
            base_draft_days: 78,
            committee_role: "finanzas".into(),
            ideology: ideo(0.75, -0.10, -0.20, 0.0, 0.45),
            impacts: LawImpacts {
                gdp_pct_delta: -0.25,
                revenue_pct_delta: 0.30,
                expense_pct_delta: -2.40,
                inflation_delta: -4.2,
                unemployment_delta: 0.4,
                approval_delta: -1.1,
                ..LawImpacts::default()
            },
        },
        LawCatalogEntry {
            id: "INF_COMPETENCIA".into(),
            title: "Ley de Libre Competencia y Desmonte de Monopolios".into(),
            category: "inflacion".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::AbsoluteMajority,
            summary: "Sanciona carteles de distribución en alimentos y medicamentos y abre importaciones competitivas.".into(),
            complexity: 3,
            base_draft_days: 30,
            committee_role: "finanzas".into(),
            ideology: ideo(0.25, 0.25, -0.15, 0.0, 0.60),
            impacts: LawImpacts {
                gdp_pct_delta: 0.70,
                revenue_pct_delta: 0.35,
                inflation_delta: -1.8,
                approval_delta: 2.9,
                ..LawImpacts::default()
            },
        },
        LawCatalogEntry {
            id: "INF_CANASTA".into(),
            title: "Estabilización Temporal de Canasta Básica".into(),
            category: "inflacion".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::SimpleMajority,
            summary: "Reduce aranceles e impuestos locales a alimentos esenciales durante 12 meses con subsidio logístico.".into(),
            complexity: 2,
            base_draft_days: 16,
            committee_role: "finanzas".into(),
            ideology: ideo(-0.45, 0.20, 0.15, 0.0, -0.10),
            impacts: LawImpacts {
                gdp_pct_delta: 0.20,
                revenue_pct_delta: -1.20,
                expense_pct_delta: 0.65,
                inflation_delta: -1.4,
                approval_delta: 3.5,
                ..LawImpacts::default()
            },
        },

        // ===================== 7. IMPUESTOS (3 leyes) =====================
        LawCatalogEntry {
            id: "IMP_PROGRESIVO".into(),
            title: "Reforma Tributaria Progresiva de Altos Ingresos".into(),
            category: "impuestos".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::AbsoluteMajority,
            summary: "Crea tramos más altos para grandes fortunas y rentas extraordinarias, aliviando impuestos al salario bajo.".into(),
            complexity: 4,
            base_draft_days: 54,
            committee_role: "finanzas".into(),
            ideology: ideo(-0.75, 0.35, 0.25, 0.10, -0.15),
            impacts: LawImpacts {
                gdp_pct_delta: -0.45,
                revenue_pct_delta: 4.80,
                inflation_delta: -0.5,
                unemployment_delta: 0.2,
                approval_delta: 1.8,
                ..LawImpacts::default()
            },
        },
        LawCatalogEntry {
            id: "IMP_ALIVIO_CORP".into(),
            title: "Recorte de Impuesto Corporativo e Incentivo de Inversión".into(),
            category: "impuestos".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::AbsoluteMajority,
            summary: "Reduce la tasa empresarial para reinversión productiva y contratación formal en zonas industriales.".into(),
            complexity: 3,
            base_draft_days: 36,
            committee_role: "finanzas".into(),
            ideology: ideo(0.80, -0.05, -0.25, -0.10, 0.55),
            impacts: LawImpacts {
                gdp_pct_delta: 1.85,
                revenue_pct_delta: -3.60,
                unemployment_delta: -0.8,
                inflation_delta: 0.2,
                approval_delta: -0.4,
                ..LawImpacts::default()
            },
        },
        LawCatalogEntry {
            id: "IMP_IVA_DIGITAL".into(),
            title: "Actualización de IVA Digital y Combate a la Evasión".into(),
            category: "impuestos".into(),
            law_type: LawType::Normal,
            voting_threshold: VotingThreshold::SimpleMajority,
            summary: "Grava servicios digitales transfronterizos con facturación electrónica y automatiza el cruce fiscal.".into(),
            complexity: 2,
            base_draft_days: 21,
            committee_role: "finanzas".into(),
            ideology: ideo(-0.15, 0.0, 0.20, 0.0, -0.15),
            impacts: LawImpacts {
                gdp_pct_delta: -0.10,
                revenue_pct_delta: 2.65,
                inflation_delta: 0.35,
                approval_delta: -0.9,
                ..LawImpacts::default()
            },
        },
    ]
}

/// Busca una ley real del catálogo por su identificador.
pub fn find_catalog_law(id: &str) -> Option<LawCatalogEntry> {
    real_law_catalog().into_iter().find(|l| l.id == id)
}
