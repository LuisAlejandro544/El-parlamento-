//! Leyes personalizadas con sacrificio obligatorio (trade-offs reales).
//!
//! Propósito y lógica:
//! - Permite al jugador diseñar una ley propia eligiendo categoría (de las 10 existentes),
//!   tipo (`normal` / `constitutional`), umbral de votación, entre 1 y 3 **beneficios**
//!   y entre 1 y 3 **sacrificios** compatibles con esa categoría (o generales).
//! - Impide crear leyes "todo positivo": la suma de puntos de sacrificio debe ser
//!   mayor o igual que la suma de puntos de beneficio (`sacrifice_points >= benefit_points`).
//! - Combina `LawImpacts`, `IdeologyVector`, complejidad y días base, e inserta el proyecto
//!   en la cola real `state.law_drafts` para que pase por redacción, comisión, debate `.txt`
//!   y votación parlamentaria.

use super::{alloc_id, PoliticalSimulation};
use crate::models::{
    law_category_catalog, CustomLawOption, CustomLawSpec, IdeologyVector, LawDraftStatus,
    LawDraftTask, LawImpacts, LawType,
};
use std::collections::HashSet;

fn ideo(
    economic: f32,
    social: f32,
    institutional: f32,
    environmental: f32,
    trade: f32,
) -> IdeologyVector {
    IdeologyVector {
        economic,
        social,
        institutional,
        environmental,
        trade,
    }
}

fn add_impacts(a: &mut LawImpacts, b: &LawImpacts) {
    a.gdp_pct_delta += b.gdp_pct_delta;
    a.revenue_pct_delta += b.revenue_pct_delta;
    a.expense_pct_delta += b.expense_pct_delta;
    a.inflation_delta += b.inflation_delta;
    a.unemployment_delta += b.unemployment_delta;
    a.theft_delta += b.theft_delta;
    a.murder_delta += b.murder_delta;
    a.immigration_delta += b.immigration_delta;
    a.democracy_delta += b.democracy_delta;
    a.approval_delta += b.approval_delta;
    a.happiness_delta += b.happiness_delta;
}

fn add_ideology(a: &mut IdeologyVector, b: &IdeologyVector) {
    a.economic = (a.economic + b.economic).clamp(-1.0, 1.0);
    a.social = (a.social + b.social).clamp(-1.0, 1.0);
    a.institutional = (a.institutional + b.institutional).clamp(-1.0, 1.0);
    a.environmental = (a.environmental + b.environmental).clamp(-1.0, 1.0);
    a.trade = (a.trade + b.trade).clamp(-1.0, 1.0);
}

/// Catálogo completo de beneficios y sacrificios para leyes personalizadas.
pub fn custom_law_options_catalog() -> Vec<CustomLawOption> {
    vec![
        // ==================== BENEFICIOS POR CATEGORÍA ====================
        CustomLawOption {
            id: "BEN_ROBO_PATRULLA".into(),
            category: "robo".into(),
            kind: "benefit".into(),
            label: "Patrullaje focalizado e inteligencia".into(),
            description: "Reduce robos urbanos y comerciales con vigilancia digital.".into(),
            points: 2,
            ideology: ideo(0.0, 0.35, 0.25, 0.0, 0.0),
            impacts: LawImpacts { theft_delta: -28.0, approval_delta: 2.0, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "BEN_ROBO_PREVENCION".into(),
            category: "robo".into(),
            kind: "benefit".into(),
            label: "Prevención barrial y alumbrado".into(),
            description: "Baja hurtos callejeros y mejora percepción ciudadana.".into(),
            points: 1,
            ideology: ideo(-0.15, -0.15, 0.0, 0.05, 0.0),
            impacts: LawImpacts { theft_delta: -14.0, approval_delta: 1.4, happiness_delta: 1.2, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "BEN_ASE_BLINDAJE".into(),
            category: "asesinato".into(),
            kind: "benefit".into(),
            label: "Unidad élite contra crimen organizado".into(),
            description: "Frena homicidios dolosos y fortalece control territorial.".into(),
            points: 3,
            ideology: ideo(0.0, 0.45, 0.35, 0.0, 0.0),
            impacts: LawImpacts { murder_delta: -2.4, theft_delta: -12.0, approval_delta: 2.5, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "BEN_ASE_VICTIMAS".into(),
            category: "asesinato".into(),
            kind: "benefit".into(),
            label: "Protección a testigos y víctimas".into(),
            description: "Aumenta condenas efectivas y baja la impunidad.".into(),
            points: 1,
            ideology: ideo(-0.10, -0.20, -0.15, 0.0, 0.0),
            impacts: LawImpacts { murder_delta: -0.9, democracy_delta: 1.2, approval_delta: 1.0, happiness_delta: 1.0, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "BEN_PIB_INVERSION".into(),
            category: "pib".into(),
            kind: "benefit".into(),
            label: "Inversión estratégica en infraestructura".into(),
            description: "Impulsa crecimiento del PIB y empleo formal.".into(),
            points: 3,
            ideology: ideo(-0.20, 0.0, 0.10, -0.10, 0.25),
            impacts: LawImpacts { gdp_pct_delta: 2.10, unemployment_delta: -0.95, approval_delta: 1.6, happiness_delta: 1.4, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "BEN_PIB_PYMES".into(),
            category: "pib".into(),
            kind: "benefit".into(),
            label: "Desregulación y crédito para pymes".into(),
            description: "Acelera apertura de empresas y dinamiza el comercio.".into(),
            points: 2,
            ideology: ideo(0.45, 0.0, -0.20, 0.0, 0.25),
            impacts: LawImpacts { gdp_pct_delta: 1.35, unemployment_delta: -0.60, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "BEN_INM_VISAS".into(),
            category: "inmigracion".into(),
            kind: "benefit".into(),
            label: "Corredor de talento y visas laborales".into(),
            description: "Atrae mano de obra calificada y eleva el PIB.".into(),
            points: 2,
            ideology: ideo(0.30, -0.35, -0.10, 0.0, 0.40),
            impacts: LawImpacts { gdp_pct_delta: 1.05, immigration_delta: 45.0, revenue_pct_delta: 0.90, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "BEN_INM_FRONTERA".into(),
            category: "inmigracion".into(),
            kind: "benefit".into(),
            label: "Control biométrico fronterizo".into(),
            description: "Ordena el flujo migratorio y reduce delitos transfronterizos.".into(),
            points: 2,
            ideology: ideo(0.0, 0.40, 0.25, 0.0, -0.30),
            impacts: LawImpacts { immigration_delta: -35.0, theft_delta: -8.0, approval_delta: 1.1, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "BEN_REP_TRANSP".into(),
            category: "representacion".into(),
            kind: "benefit".into(),
            label: "Transparencia total y listas abiertas".into(),
            description: "Mejora la representación democrática y confianza institucional.".into(),
            points: 2,
            ideology: ideo(0.0, -0.20, -0.55, 0.0, 0.05),
            impacts: LawImpacts { democracy_delta: 4.2, approval_delta: 2.1, happiness_delta: 1.2, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "BEN_INF_ESTAB".into(),
            category: "inflacion".into(),
            kind: "benefit".into(),
            label: "Ancla antiinflacionaria y disciplina".into(),
            description: "Reduce presiones de precios y estabiliza el poder adquisitivo.".into(),
            points: 2,
            ideology: ideo(0.40, 0.0, -0.15, 0.0, 0.15),
            impacts: LawImpacts { inflation_delta: -1.40, approval_delta: 1.2, happiness_delta: 1.5, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "BEN_IMP_RECAUDA".into(),
            category: "impuestos".into(),
            kind: "benefit".into(),
            label: "Modernización fiscal y recaudación".into(),
            description: "Aumenta ingresos públicos al cerrar evasión y elusión.".into(),
            points: 2,
            ideology: ideo(-0.25, 0.0, 0.15, 0.0, -0.05),
            impacts: LawImpacts { revenue_pct_delta: 3.10, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "BEN_JUS_ANTICORR".into(),
            category: "justicia".into(),
            kind: "benefit".into(),
            label: "Auditoría judicial y penas por desfalco".into(),
            description: "Aumenta integridad pública, recupera fondos y baja impunidad.".into(),
            points: 2,
            ideology: ideo(0.05, -0.15, -0.50, 0.0, 0.05),
            impacts: LawImpacts { democracy_delta: 3.6, revenue_pct_delta: 1.40, theft_delta: -10.0, approval_delta: 2.0, happiness_delta: 1.6, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "BEN_TRB_EMPLEO".into(),
            category: "trabajo".into(),
            kind: "benefit".into(),
            label: "Incentivo formal y protección laboral".into(),
            description: "Baja el desempleo y mejora la aprobación social.".into(),
            points: 2,
            ideology: ideo(-0.35, -0.15, 0.0, 0.05, -0.05),
            impacts: LawImpacts { unemployment_delta: -1.05, approval_delta: 2.4, happiness_delta: 2.5, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "BEN_EDU_CAPITAL".into(),
            category: "educacion".into(),
            kind: "benefit".into(),
            label: "Becas tecnológicas y mejora escolar".into(),
            description: "Eleva productividad futura y reduce desigualdad y delito.".into(),
            points: 2,
            ideology: ideo(-0.30, -0.25, 0.0, 0.10, 0.10),
            impacts: LawImpacts { gdp_pct_delta: 0.90, unemployment_delta: -0.55, theft_delta: -6.0, approval_delta: 2.1, happiness_delta: 2.2, ..LawImpacts::default() },
        },
        // ==================== BENEFICIOS GENERALES ====================
        CustomLawOption {
            id: "BEN_GEN_APROBACION".into(),
            category: "all".into(),
            kind: "benefit".into(),
            label: "Bonos de alivio social inmediato".into(),
            description: "Eleva rápidamente la aprobación ciudadana de corto plazo.".into(),
            points: 1,
            ideology: ideo(-0.35, -0.10, 0.10, 0.0, -0.05),
            impacts: LawImpacts { approval_delta: 2.2, happiness_delta: 2.4, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "BEN_GEN_DIGITAL".into(),
            category: "all".into(),
            kind: "benefit".into(),
            label: "Simplificación digital del Estado".into(),
            description: "Aumenta ligeramente el PIB y mejora la transparencia.".into(),
            points: 1,
            ideology: ideo(0.20, -0.05, -0.20, 0.05, 0.15),
            impacts: LawImpacts { gdp_pct_delta: 0.55, democracy_delta: 1.0, ..LawImpacts::default() },
        },

        // ==================== SACRIFICIOS POR CATEGORÍA ====================
        CustomLawOption {
            id: "SAC_ROBO_GASTO".into(),
            category: "robo".into(),
            kind: "sacrifice".into(),
            label: "Fuerte gasto en seguridad y equipo".into(),
            description: "Eleva el gasto público anual y presiona el presupuesto.".into(),
            points: 2,
            ideology: ideo(-0.15, 0.15, 0.10, 0.0, 0.0),
            impacts: LawImpacts { expense_pct_delta: 2.40, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "SAC_ASE_LIBERTADES".into(),
            category: "asesinato".into(),
            kind: "sacrifice".into(),
            label: "Recorte de garantías y controles".into(),
            description: "Deteriora la calidad democrática por poderes excepcionales.".into(),
            points: 2,
            ideology: ideo(0.0, 0.45, 0.55, 0.0, -0.10),
            impacts: LawImpacts { democracy_delta: -3.2, approval_delta: -0.9, happiness_delta: -2.2, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "SAC_PIB_DEUDA".into(),
            category: "pib".into(),
            kind: "sacrifice".into(),
            label: "Mayor gasto e inflación de demanda".into(),
            description: "Aumenta el déficit y recalienta los precios.".into(),
            points: 2,
            ideology: ideo(-0.35, 0.0, 0.10, -0.15, 0.0),
            impacts: LawImpacts { expense_pct_delta: 2.60, inflation_delta: 0.70, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "SAC_PIB_RECORTE".into(),
            category: "pib".into(),
            kind: "sacrifice".into(),
            label: "Menor protección social y ambiental".into(),
            description: "Ahorra impuestos pero golpea la aprobación y genera fricción.".into(),
            points: 1,
            ideology: ideo(0.45, 0.10, -0.10, -0.30, 0.15),
            impacts: LawImpacts { revenue_pct_delta: -1.10, approval_delta: -1.8, happiness_delta: -1.9, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "SAC_INM_TENSION".into(),
            category: "inmigracion".into(),
            kind: "sacrifice".into(),
            label: "Costo social y menor crecimiento".into(),
            description: "Restringir o absorber flujos presiona gasto o aprobación.".into(),
            points: 2,
            ideology: ideo(-0.10, 0.10, 0.10, 0.0, -0.25),
            impacts: LawImpacts { expense_pct_delta: 1.65, approval_delta: -1.9, happiness_delta: -1.4, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "SAC_REP_LENTITUD".into(),
            category: "representacion".into(),
            kind: "sacrifice".into(),
            label: "Más burocracia y menor agilidad".into(),
            description: "Resta dinamismo económico a cambio de mayores contrapesos.".into(),
            points: 2,
            ideology: ideo(-0.20, -0.10, -0.25, 0.0, 0.0),
            impacts: LawImpacts { gdp_pct_delta: -0.55, expense_pct_delta: 1.40, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "SAC_INF_ENFRIAMIENTO".into(),
            category: "inflacion".into(),
            kind: "sacrifice".into(),
            label: "Enfriamiento económico y desempleo".into(),
            description: "Contener precios frena la actividad y sube el paro.".into(),
            points: 2,
            ideology: ideo(0.35, 0.0, 0.0, 0.0, 0.0),
            impacts: LawImpacts { gdp_pct_delta: -0.75, unemployment_delta: 0.75, approval_delta: -1.6, happiness_delta: -1.8, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "SAC_IMP_FRENO".into(),
            category: "impuestos".into(),
            kind: "sacrifice".into(),
            label: "Pérdida de competitividad y aprobación".into(),
            description: "Subir impuestos encarece bienes y reduce inversión.".into(),
            points: 2,
            ideology: ideo(-0.40, 0.0, 0.15, 0.0, -0.15),
            impacts: LawImpacts { gdp_pct_delta: -0.70, inflation_delta: 0.45, approval_delta: -2.3, happiness_delta: -2.1, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "SAC_JUS_PRESUP".into(),
            category: "justicia".into(),
            kind: "sacrifice".into(),
            label: "Financiamiento rígido de fiscalías".into(),
            description: "Restringe margen fiscal y puede ralentizar licitaciones.".into(),
            points: 2,
            ideology: ideo(-0.10, -0.10, -0.20, 0.0, 0.0),
            impacts: LawImpacts { expense_pct_delta: 1.95, gdp_pct_delta: -0.35, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "SAC_TRB_CARGA".into(),
            category: "trabajo".into(),
            kind: "sacrifice".into(),
            label: "Sobrecosto previsional o menor ingreso".into(),
            description: "Aumenta el gasto estatal o sube el costo de contratar.".into(),
            points: 2,
            ideology: ideo(-0.30, 0.0, 0.0, 0.0, -0.10),
            impacts: LawImpacts { expense_pct_delta: 2.35, inflation_delta: 0.40, gdp_pct_delta: -0.30, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "SAC_EDU_DEFICIT".into(),
            category: "educacion".into(),
            kind: "sacrifice".into(),
            label: "Expansión del gasto educativo anual".into(),
            description: "Compromete presupuesto corriente durante años.".into(),
            points: 2,
            ideology: ideo(-0.25, -0.10, 0.0, 0.0, 0.0),
            impacts: LawImpacts { expense_pct_delta: 2.50, revenue_pct_delta: -0.40, ..LawImpacts::default() },
        },

        // ==================== SACRIFICIOS GENERALES ====================
        CustomLawOption {
            id: "SAC_GEN_AUSTERIDAD".into(),
            category: "all".into(),
            kind: "sacrifice".into(),
            label: "Recorte de seguridad y obra menor".into(),
            description: "Libera margen presupuestario pero sube robos y malestar.".into(),
            points: 1,
            ideology: ideo(0.35, 0.0, -0.10, -0.10, 0.10),
            impacts: LawImpacts { theft_delta: 11.0, approval_delta: -1.4, happiness_delta: -1.7, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "SAC_GEN_RECARGO_FISCAL".into(),
            category: "all".into(),
            kind: "sacrifice".into(),
            label: "Tasa temporal de financiamiento".into(),
            description: "Golpea el bolsillo ciudadano y frena ligeramente el PIB.".into(),
            points: 1,
            ideology: ideo(-0.25, 0.0, 0.10, 0.0, -0.10),
            impacts: LawImpacts { gdp_pct_delta: -0.40, inflation_delta: 0.30, approval_delta: -1.5, happiness_delta: -1.6, ..LawImpacts::default() },
        },
        CustomLawOption {
            id: "SAC_GEN_DESGASTE".into(),
            category: "all".into(),
            kind: "sacrifice".into(),
            label: "Alta impopularidad y desgaste político".into(),
            description: "El ajuste afecta de inmediato el respaldo al gobierno.".into(),
            points: 2,
            ideology: ideo(0.15, 0.15, 0.15, 0.0, 0.0),
            impacts: LawImpacts { approval_delta: -3.2, democracy_delta: -0.8, happiness_delta: -2.8, ..LawImpacts::default() },
        },
    ]
}

/// Filtra las opciones compatibles con una categoría (`"all"` devuelve todo el catálogo).
pub fn custom_law_options_for_category(category: &str) -> Vec<CustomLawOption> {
    let key = category.trim().to_lowercase();
    custom_law_options_catalog()
        .into_iter()
        .filter(|o| key.is_empty() || key == "all" || o.category == key || o.category == "all")
        .collect()
}

impl PoliticalSimulation {
    /// Valida y encola una ley personalizada con sacrificio obligatorio en `law_drafts`.
    pub fn create_custom_law_draft(&mut self, spec: CustomLawSpec) -> Result<LawDraftTask, String> {
        let title = spec.title.trim();
        if title.chars().count() < 4 || title.chars().count() > 90 {
            return Err("El título debe tener entre 4 y 90 caracteres.".to_string());
        }

        let cat_key = spec.category.trim().to_lowercase();
        let cat_info = law_category_catalog()
            .into_iter()
            .find(|c| c.id == cat_key)
            .ok_or_else(|| "Categoría legislativa inválida.".to_string())?;

        if spec.benefit_ids.is_empty() || spec.benefit_ids.len() > 3 {
            return Err("Debes elegir entre 1 y 3 beneficios.".to_string());
        }
        if spec.sacrifice_ids.is_empty() || spec.sacrifice_ids.len() > 3 {
            return Err("Debes elegir al menos 1 sacrificio obligatorio (máximo 3).".to_string());
        }

        let player_id = self.state.player_party_id.clone();
        let drafter = self
            .party_members(&player_id)
            .into_iter()
            .find(|m| m.id == spec.drafter_id)
            .ok_or_else(|| "Debes elegir a un miembro o diputado de tu partido como redactor.".to_string())?;

        let all_opts = custom_law_options_catalog();
        let mut seen = HashSet::new();
        let mut impacts = LawImpacts::default();
        let mut ideology = IdeologyVector::default();
        let mut benefit_points: u32 = 0;
        let mut sacrifice_points: u32 = 0;
        let mut ben_labels = Vec::new();
        let mut sac_labels = Vec::new();

        for bid in &spec.benefit_ids {
            if !seen.insert(bid.as_str()) {
                return Err("No puedes repetir el mismo beneficio.".to_string());
            }
            let opt = all_opts
                .iter()
                .find(|o| o.id == *bid && o.kind == "benefit")
                .ok_or_else(|| format!("Beneficio inválido: {bid}"))?;
            if opt.category != "all" && opt.category != cat_key {
                return Err(format!("'{}' no es compatible con {}.", opt.label, cat_info.label));
            }
            benefit_points += opt.points as u32;
            add_impacts(&mut impacts, &opt.impacts);
            add_ideology(&mut ideology, &opt.ideology);
            ben_labels.push(opt.label.clone());
        }

        for sid in &spec.sacrifice_ids {
            if !seen.insert(sid.as_str()) {
                return Err("No puedes repetir el mismo sacrificio.".to_string());
            }
            let opt = all_opts
                .iter()
                .find(|o| o.id == *sid && o.kind == "sacrifice")
                .ok_or_else(|| format!("Sacrificio inválido: {sid}"))?;
            if opt.category != "all" && opt.category != cat_key {
                return Err(format!("'{}' no es compatible con {}.", opt.label, cat_info.label));
            }
            sacrifice_points += opt.points as u32;
            add_impacts(&mut impacts, &opt.impacts);
            add_ideology(&mut ideology, &opt.ideology);
            sac_labels.push(opt.label.clone());
        }

        if sacrifice_points < benefit_points {
            let missing = benefit_points - sacrifice_points;
            return Err(format!(
                "Ley desequilibrada: tienes {benefit_points} pts de beneficios y solo {sacrifice_points} pts de sacrificios. Agrega al menos {missing} pt(s) más de sacrificio."
            ));
        }

        let summary_base = spec.summary.trim();
        let summary = if summary_base.is_empty() {
            format!(
                "Ley personalizada ({}). Aporta: {}. Sacrifica: {}.",
                cat_info.label,
                ben_labels.join(", "),
                sac_labels.join(", ")
            )
        } else {
            format!(
                "{} | Beneficios: {} | Sacrificios: {}",
                summary_base,
                ben_labels.join(", "),
                sac_labels.join(", ")
            )
        };

        let complexity = (1 + ((benefit_points + sacrifice_points) / 2)).clamp(2, 5) as u8;
        let const_mult = if spec.law_type == LawType::Constitutional {
            1.35_f32
        } else {
            1.0_f32
        };
        let base_days = 16.0_f32 + (benefit_points as f32 * 5.0) + (sacrifice_points as f32 * 3.0);
        let skill = (drafter.charisma * 0.45 + drafter.loyalty * 0.35 + 0.20).clamp(0.45, 1.0);
        let total_days = ((base_days * const_mult) / (0.75 + skill * 0.45))
            .round()
            .clamp(10.0, 150.0) as u32;

        let id = alloc_id(&mut self.state.next_id);
        let task = LawDraftTask {
            id,
            catalog_id: format!("CUSTOM_{id}"),
            title: title.to_string(),
            category: cat_key,
            law_type: spec.law_type,
            voting_threshold: spec.voting_threshold,
            summary,
            committee_role: cat_info.committee_role,
            complexity,
            drafter_id: drafter.id,
            drafter_name: drafter.full_name,
            progress_days: 0,
            total_days,
            status: LawDraftStatus::Drafting,
            scheduled_day: None,
            presenter_id: None,
            presenter_name: String::new(),
            presenter_has_committee_post: false,
            ideology,
            impacts,
            chamber_target: self.state.country.lower_house_name.clone(),
        };

        self.state.law_drafts.insert(0, task.clone());
        self.push_news(
            "Ley Personalizada",
            format!("{} redacta ley propia: {}", task.drafter_name, task.title),
            format!(
                "Balance {benefit_points}/{sacrifice_points} pts (beneficios/sacrificios) · ~{total_days} días."
            ),
        );
        Ok(task)
    }
}
