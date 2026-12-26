//! Selección manual o automática de candidatos a diputados en época electoral parlamentaria.
//!
//! Propósito y lógica:
//! - Cuando se acerca la elección (`days_to_election <= 90`), abre automáticamente la
//!   ventana electoral y genera un padrón determinista de aspirantes a diputados del
//!   partido jugador (también consultable/preseleccionable antes de tiempo).
//! - El usuario puede elegir cada candidato manualmente o dejar que el juego complete
//!   o seleccione toda la lista de forma automática (`auto`) según carisma, lealtad y
//!   afinidad ideológica con el partido.
//! - Al celebrarse la elección (`apply_elected_deputies_after_election`), los diputados
//!   elegidos pasan a ocupar curules reales en `state.legislators` conservando su `seed`,
//!   `gender` y `age`, de modo que sus avatares 3D low-poly coinciden 1:1 con sus retratos `.svg`.

use super::{alloc_id, format_date, PoliticalSimulation};
use crate::models::{
    DeputyCandidate, DeputyElectionSlate, GenderPresentation, Politician, PresidentialTicket,
};
use crate::name_gen::{generate_person_name, DetRng};

const CANDIDATE_OCCUPATIONS: &[&str] = &[
    "Abogado constitucionalista",
    "Economista",
    "Médico general",
    "Docente universitario",
    "Ingeniero civil",
    "Líder comunitario",
    "Periodista político",
    "Representante sindical",
    "Productor agrícola",
    "Administrador público",
    "Urbanista",
    "Defensor ambiental",
];

pub const PARLIAMENT_ELECTION_WINDOW_DAYS: i64 = 30;

impl PoliticalSimulation {
    /// Devuelve la lista actual de candidatos parlamentarios, creándola si aún no existe
    /// o si el jugador cambió de partido.
    pub fn get_deputy_slate(&mut self) -> DeputyElectionSlate {
        self.ensure_deputy_election_pool(false);
        self.state.deputy_slate.clone()
    }

    /// Cambia el modo de selección de candidatos entre `"manual"` y `"auto"`.
    pub fn set_deputy_slate_mode(&mut self, mode: &str) -> Result<DeputyElectionSlate, String> {
        self.ensure_deputy_election_pool(false);
        let norm = if mode.trim().eq_ignore_ascii_case("manual") {
            "manual"
        } else {
            "auto"
        };
        self.state.deputy_slate.mode = norm.to_string();
        if norm == "auto" {
            self.fill_slate_by_score(false);
        }
        Ok(self.state.deputy_slate.clone())
    }

    /// Marca o desmarca manualmente a un candidato a diputado.
    pub fn toggle_deputy_candidate(
        &mut self,
        candidate_id: u64,
    ) -> Result<DeputyElectionSlate, String> {
        self.ensure_deputy_election_pool(false);
        let max_c = self.state.deputy_slate.max_candidates as usize;
        let current_selected = self
            .state
            .deputy_slate
            .pool
            .iter()
            .filter(|c| c.selected)
            .count();

        let Some(cand) = self
            .state
            .deputy_slate
            .pool
            .iter_mut()
            .find(|c| c.id == candidate_id)
        else {
            return Err("Candidato no encontrado.".to_string());
        };

        if cand.selected {
            cand.selected = false;
        } else {
            if current_selected >= max_c {
                return Err(format!(
                    "Ya elegiste el máximo de {max_c} candidatos. Desmarca uno o usa modo automático."
                ));
            }
            cand.selected = true;
        }
        self.state.deputy_slate.mode = "manual".to_string();
        Ok(self.state.deputy_slate.clone())
    }

    /// Permite que el juego elija automáticamente los mejores candidatos (todos o solo faltantes).
    pub fn auto_fill_deputy_slate(
        &mut self,
        replace_all: bool,
    ) -> Result<DeputyElectionSlate, String> {
        self.ensure_deputy_election_pool(false);
        self.fill_slate_by_score(replace_all);
        if replace_all {
            self.state.deputy_slate.mode = "auto".to_string();
        }
        Ok(self.state.deputy_slate.clone())
    }

    /// Limpia toda la selección manual para volver a elegir desde cero.
    pub fn clear_deputy_slate(&mut self) -> Result<DeputyElectionSlate, String> {
        self.ensure_deputy_election_pool(false);
        for c in &mut self.state.deputy_slate.pool {
            c.selected = false;
        }
        self.state.deputy_slate.mode = "manual".to_string();
        Ok(self.state.deputy_slate.clone())
    }

    /// Verifica si entramos en ventana electoral y regenera el padrón si cambió de partido o ciclo.
    pub(super) fn ensure_deputy_election_pool(&mut self, announce: bool) {
        let days_left = self.state.president.next_election_day as i64 - self.state.day as i64;
        let in_window = days_left <= PARLIAMENT_ELECTION_WINDOW_DAYS;
        let was_active = self.state.deputy_slate.election_active;
        let player_id = self.state.player_party_id.clone();
        let cycle_day = self.state.president.next_election_day;

        let needs_rebuild = self.state.deputy_slate.pool.is_empty()
            || self.state.deputy_slate.party_id != player_id
            || self.state.deputy_slate.last_cycle_day != cycle_day;

        if needs_rebuild {
            let (projected_seats, party_prim, party_sec, party_ideo) = self
                .state
                .parties
                .iter()
                .find(|p| p.id == player_id)
                .map(|p| {
                    (
                        p.lower_seats,
                        p.primary_ideology.clone(),
                        p.secondary_ideology.clone(),
                        p.ideology,
                    )
                })
                .unwrap_or_else(|| {
                    (
                        12,
                        "centrismo".to_string(),
                        None,
                        self.player_ideology(),
                    )
                });

            let lower_cap = self.state.country.lower_house_seats.max(6);
            let est_seats = if projected_seats == 0 {
                let nat_pct = self
                    .state
                    .parties
                    .iter()
                    .find(|p| p.id == player_id)
                    .map(|p| p.national_support)
                    .unwrap_or(15.0);
                (((nat_pct / 100.0) * lower_cap as f32).round() as u32).max(10)
            } else {
                projected_seats
            };
            let max_candidates = (est_seats.saturating_add(4)).clamp(8, 28).min(lower_cap);
            let pool_size = (max_candidates.saturating_mul(2)).clamp(16, 44);

            let mut rng = DetRng::new(
                self.state
                    .seed
                    .wrapping_add(cycle_day.wrapping_mul(97))
                    .wrapping_add(player_id.len() as u64 * 53),
            );
            let mut pool = Vec::with_capacity(pool_size as usize);

            for i in 0..pool_size {
                let c_seed = rng.next_u64();
                let (full_name, gender): (String, GenderPresentation) =
                    generate_person_name(c_seed, &self.state.country.id);
                let st_opt = self
                    .state
                    .states
                    .get((i as usize) % self.state.states.len().max(1));
                let (state_id, state_name) = match st_opt {
                    Some(st) => (st.id.clone(), st.name.clone()),
                    None => ("NAT".to_string(), "Nacional".to_string()),
                };
                let occupation = rng.pick(CANDIDATE_OCCUPATIONS).to_string();
                let age = 26 + (rng.next_u64() % 44) as u8;
                let charisma = rng.range_f32(0.42, 0.96);
                let loyalty = rng.range_f32(0.55, 0.98);
                let mut cand_ideo = party_ideo;
                cand_ideo.economic += rng.range_f32(-0.18, 0.18);
                cand_ideo.social += rng.range_f32(-0.18, 0.18);
                cand_ideo.clamp_all();

                pool.push(DeputyCandidate {
                    id: alloc_id(&mut self.state.next_id),
                    seed: c_seed,
                    full_name,
                    gender,
                    age,
                    occupation,
                    state_id,
                    state_name,
                    party_id: player_id.clone(),
                    ideology_primary: party_prim.clone(),
                    ideology_secondary: party_sec.clone(),
                    ideology: cand_ideo,
                    charisma,
                    loyalty,
                    list_order: i + 1,
                    selected: false,
                });
            }

            self.state.deputy_slate = DeputyElectionSlate {
                election_active: in_window,
                mode: "auto".to_string(),
                max_candidates,
                party_id: player_id,
                last_cycle_day: cycle_day,
                pool,
            };
            self.fill_slate_by_score(true);
        } else {
            self.state.deputy_slate.election_active = in_window;
        }

        if announce && in_window && !was_active {
            self.push_news(
                "Elecciones",
                "Inicia selección de candidatos a diputados".to_string(),
                "Abre Congreso -> Candidatos para elegir tu lista manualmente o dejarla en automático.".to_string(),
            );
        }
    }

    fn fill_slate_by_score(&mut self, replace_all: bool) {
        if replace_all {
            for c in &mut self.state.deputy_slate.pool {
                c.selected = false;
            }
        }
        let max_c = self.state.deputy_slate.max_candidates as usize;
        let mut selected_count = self
            .state
            .deputy_slate
            .pool
            .iter()
            .filter(|c| c.selected)
            .count();
        if selected_count >= max_c {
            return;
        }

        let party_ideo = self.player_ideology();
        let mut ranked: Vec<(usize, f32)> = self
            .state
            .deputy_slate
            .pool
            .iter()
            .enumerate()
            .filter(|(_, c)| !c.selected)
            .map(|(idx, c)| {
                let fit = (1.0 - party_ideo.distance(&c.ideology)).clamp(0.0, 1.0);
                let score = c.charisma * 0.52 + c.loyalty * 0.30 + fit * 0.18;
                (idx, score)
            })
            .collect();
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));

        for (idx, _) in ranked {
            if selected_count >= max_c {
                break;
            }
            self.state.deputy_slate.pool[idx].selected = true;
            selected_count += 1;
        }
    }

    /// Asienta en `state.legislators` a los diputados elegidos por el jugador (o por IA)
    /// para que aparezcan sentados en la sala 3D con su apariencia exacta.
    pub(super) fn apply_elected_deputies_after_election(&mut self) {
        self.ensure_deputy_election_pool(false);
        if self.state.deputy_slate.mode != "manual" {
            self.fill_slate_by_score(false);
        }

        let player_id = self.state.player_party_id.clone();
        let (won_lower, color_hex) = self
            .state
            .parties
            .iter()
            .find(|p| p.id == player_id)
            .map(|p| (p.lower_seats as usize, p.color_hex.clone()))
            .unwrap_or((0, "#235382".to_string()));
        let lower_name = self.state.country.lower_house_name.clone();

        let mut chosen: Vec<DeputyCandidate> = self
            .state
            .deputy_slate
            .pool
            .iter()
            .filter(|c| c.selected)
            .cloned()
            .collect();

        // Si en modo manual faltaron nombres, completamos automáticamente el resto de curules.
        if chosen.len() < won_lower {
            let party_ideo = self.player_ideology();
            let mut extras: Vec<DeputyCandidate> = self
                .state
                .deputy_slate
                .pool
                .iter()
                .filter(|c| !c.selected)
                .cloned()
                .collect();
            extras.sort_by(|a, b| {
                let sa = a.charisma * 0.52 + a.loyalty * 0.30 + (1.0 - party_ideo.distance(&a.ideology)) * 0.18;
                let sb = b.charisma * 0.52 + b.loyalty * 0.30 + (1.0 - party_ideo.distance(&b.ideology)) * 0.18;
                sb.partial_cmp(&sa).unwrap_or(std::cmp::Ordering::Equal)
            });
            for ex in extras {
                if chosen.len() >= won_lower {
                    break;
                }
                chosen.push(ex);
            }
        }
        chosen.truncate(won_lower);

        if !chosen.is_empty() {
            // Reemplaza los diputados de cámara baja del partido jugador (conservando senadores/secretario).
            let sec_id = self
                .state
                .parties
                .iter()
                .find(|p| p.id == player_id)
                .and_then(|p| p.secretary.as_ref().map(|s| s.id));
            self.state.legislators.retain(|l| {
                !(l.party_id == player_id
                    && l.chamber == lower_name
                    && Some(l.id) != sec_id)
            });
            for (idx, c) in chosen.iter().enumerate() {
                self.state.legislators.push(Politician {
                    id: c.id,
                    seed: c.seed,
                    full_name: c.full_name.clone(),
                    gender: c.gender,
                    age: c.age,
                    party_id: player_id.clone(),
                    state_id: c.state_id.clone(),
                    role: if idx == 0 {
                        "Coordinador de Bancada".to_string()
                    } else {
                        "Diputado electo".to_string()
                    },
                    chamber: lower_name.clone(),
                    occupation: c.occupation.clone(),
                    monthly_salary: 62_000.0,
                    ideology_primary: c.ideology_primary.clone(),
                    ideology_secondary: c.ideology_secondary.clone(),
                    ideology: c.ideology,
                    loyalty: c.loyalty,
                    charisma: c.charisma,
                    svg_color: color_hex.clone(),
                });
            }
            let mode_lbl = if self.state.deputy_slate.mode == "manual" {
                "selección manual"
            } else {
                "selección automática"
            };
            self.push_news(
                "Parlamento",
                format!("Asumen {} diputados electos de tu partido", chosen.len()),
                format!("Lista integrada mediante {mode_lbl}. Visibles en la sala 3D del Congreso."),
            );
        }

        // Prepara el próximo ciclo electoral en estado limpio.
        self.state.deputy_slate.election_active = false;
        self.state.deputy_slate.pool.clear();
    }

    /// Disuelve el Parlamento al llegar el día de inicio de elecciones parlamentarias
    /// y abre la selección de candidatos a diputados.
    pub(super) fn dissolve_parliament_for_election(&mut self) {
        if self.state.parliament_dissolved {
            self.ensure_deputy_election_pool(false);
            return;
        }
        self.state.parliament_dissolved = true;
        for p in &mut self.state.parties {
            p.lower_seats = 0;
            p.upper_seats = 0;
        }
        let dropped = self.state.active_bills.len();
        self.state.active_bills.clear();
        self.ensure_deputy_election_pool(false);
        let vote_date = format_date(self.state.start_year, self.state.president.next_election_day);
        let extra = if dropped > 0 {
            format!(" ({dropped} proyectos pendientes archivados)")
        } else {
            String::new()
        };
        self.push_news(
            "Elecciones",
            "Inician las elecciones parlamentarias: Parlamento disuelto".to_string(),
            format!(
                "Votación el {vote_date}{extra}. Ya puedes llenar tu lista de candidatos a diputados."
            ),
        );
    }

    /// Devuelve (y construye si hace falta) el padrón para elegir Presidente y Vicepresidente del partido.
    pub fn get_presidential_ticket(&mut self) -> PresidentialTicket {
        self.ensure_presidential_ticket_pool();
        self.state.presidential_ticket.clone()
    }

    /// Selecciona manualmente al candidato a `"president"` o `"vice_president"` del partido jugador.
    pub fn set_presidential_candidate(
        &mut self,
        role: &str,
        candidate_id: u64,
    ) -> Result<PresidentialTicket, String> {
        self.ensure_presidential_ticket_pool();
        if !self
            .state
            .presidential_ticket
            .pool
            .iter()
            .any(|c| c.id == candidate_id)
        {
            return Err("Candidato presidencial no encontrado.".to_string());
        }
        match role.trim().to_lowercase().as_str() {
            "vice_president" | "vp" | "vicepresidente" => {
                if !self.state.country.has_vice_president {
                    return Err("Este país no contempla el cargo de Vicepresidente.".to_string());
                }
                if self.state.presidential_ticket.president_candidate_id == Some(candidate_id) {
                    return Err("El Vicepresidente debe ser distinto del candidato a Presidente.".to_string());
                }
                self.state.presidential_ticket.vice_president_candidate_id = Some(candidate_id);
            }
            _ => {
                if self.state.presidential_ticket.vice_president_candidate_id == Some(candidate_id) {
                    self.state.presidential_ticket.vice_president_candidate_id = self
                        .state
                        .presidential_ticket
                        .pool
                        .iter()
                        .find(|c| c.id != candidate_id)
                        .map(|c| c.id);
                }
                self.state.presidential_ticket.president_candidate_id = Some(candidate_id);
            }
        }
        self.state.presidential_ticket.mode = "manual".to_string();
        Ok(self.state.presidential_ticket.clone())
    }

    /// Asigna automáticamente los 2 mejores perfiles como Presidente y Vicepresidente.
    pub fn auto_fill_presidential_ticket(&mut self) -> Result<PresidentialTicket, String> {
        self.ensure_presidential_ticket_pool();
        let party_ideo = self.player_ideology();
        let mut ranked: Vec<(u64, f32)> = self
            .state
            .presidential_ticket
            .pool
            .iter()
            .map(|c| {
                let fit = (1.0 - party_ideo.distance(&c.ideology)).clamp(0.0, 1.0);
                (c.id, c.charisma * 0.58 + c.loyalty * 0.25 + fit * 0.17)
            })
            .collect();
        ranked.sort_by(|a, b| b.1.partial_cmp(&a.1).unwrap_or(std::cmp::Ordering::Equal));
        if let Some((pres_id, _)) = ranked.first().copied() {
            self.state.presidential_ticket.president_candidate_id = Some(pres_id);
        }
        if self.state.country.has_vice_president {
            self.state.presidential_ticket.vice_president_candidate_id = ranked
                .iter()
                .map(|(id, _)| *id)
                .find(|id| Some(*id) != self.state.presidential_ticket.president_candidate_id);
        } else {
            self.state.presidential_ticket.vice_president_candidate_id = None;
        }
        self.state.presidential_ticket.mode = "auto".to_string();
        Ok(self.state.presidential_ticket.clone())
    }

    /// Garantiza que exista un padrón actualizado de precandidatos presidenciales y vicepresidenciales.
    pub(super) fn ensure_presidential_ticket_pool(&mut self) {
        let player_id = self.state.player_party_id.clone();
        let elec_day = self.state.president.presidential_election_day;
        let days_left = elec_day as i64 - self.state.day as i64;
        let active = days_left <= 60;

        let needs_rebuild = self.state.presidential_ticket.pool.is_empty()
            || self.state.presidential_ticket.party_id != player_id
            || self.state.presidential_ticket.election_day != elec_day;

        if needs_rebuild {
            let mut pool: Vec<DeputyCandidate> = Vec::new();
            let mut order = 1u32;
            let state_name_for = |states: &[crate::models::StateRegion], sid: &str| -> String {
                states
                    .iter()
                    .find(|s| s.id == sid)
                    .map(|s| s.name.clone())
                    .unwrap_or_else(|| "Nacional".to_string())
            };

            if let Some(p) = self.state.parties.iter().find(|p| p.id == player_id) {
                let mut push_pol = |pol: &Politician| {
                    if pool.iter().any(|c| c.id == pol.id) {
                        return;
                    }
                    pool.push(DeputyCandidate {
                        id: pol.id,
                        seed: pol.seed,
                        full_name: pol.full_name.clone(),
                        gender: pol.gender,
                        age: pol.age,
                        occupation: pol.occupation.clone(),
                        state_id: pol.state_id.clone(),
                        state_name: state_name_for(&self.state.states, &pol.state_id),
                        party_id: player_id.clone(),
                        ideology_primary: pol.ideology_primary.clone(),
                        ideology_secondary: pol.ideology_secondary.clone(),
                        ideology: pol.ideology,
                        charisma: pol.charisma,
                        loyalty: pol.loyalty,
                        list_order: order,
                        selected: false,
                    });
                    order += 1;
                };
                push_pol(&p.leader);
                if let Some(sec) = &p.secretary {
                    push_pol(sec);
                }
            }

            let existing_legs: Vec<Politician> = self
                .state
                .legislators
                .iter()
                .filter(|l| l.party_id == player_id)
                .take(8)
                .cloned()
                .collect();
            for pol in existing_legs {
                if pool.iter().any(|c| c.id == pol.id) {
                    continue;
                }
                pool.push(DeputyCandidate {
                    id: pol.id,
                    seed: pol.seed,
                    full_name: pol.full_name,
                    gender: pol.gender,
                    age: pol.age,
                    occupation: pol.occupation,
                    state_id: pol.state_id.clone(),
                    state_name: state_name_for(&self.state.states, &pol.state_id),
                    party_id: player_id.clone(),
                    ideology_primary: pol.ideology_primary,
                    ideology_secondary: pol.ideology_secondary,
                    ideology: pol.ideology,
                    charisma: pol.charisma,
                    loyalty: pol.loyalty,
                    list_order: order,
                    selected: false,
                });
                order += 1;
            }

            // Si aún faltan precandidatos (p. ej. partido recién fundado), añade figuras internas deterministas.
            let (prim, sec, ideo) = self
                .state
                .parties
                .iter()
                .find(|p| p.id == player_id)
                .map(|p| (p.primary_ideology.clone(), p.secondary_ideology.clone(), p.ideology))
                .unwrap_or_else(|| ("centrismo".to_string(), None, self.player_ideology()));
            let mut rng = DetRng::new(self.state.seed.wrapping_add(elec_day.wrapping_mul(131)));
            while pool.len() < 6 {
                let c_seed = rng.next_u64();
                let (full_name, gender) = generate_person_name(c_seed, &self.state.country.id);
                let st_opt = self
                    .state
                    .states
                    .get((pool.len()) % self.state.states.len().max(1));
                let (state_id, state_name) = match st_opt {
                    Some(st) => (st.id.clone(), st.name.clone()),
                    None => ("NAT".to_string(), "Nacional".to_string()),
                };
                pool.push(DeputyCandidate {
                    id: alloc_id(&mut self.state.next_id),
                    seed: c_seed,
                    full_name,
                    gender,
                    age: 35 + (rng.next_u64() % 33) as u8,
                    occupation: rng.pick(CANDIDATE_OCCUPATIONS).to_string(),
                    state_id,
                    state_name,
                    party_id: player_id.clone(),
                    ideology_primary: prim.clone(),
                    ideology_secondary: sec.clone(),
                    ideology: ideo,
                    charisma: rng.range_f32(0.50, 0.94),
                    loyalty: rng.range_f32(0.60, 0.98),
                    list_order: order,
                    selected: false,
                });
                order += 1;
            }

            let pres_id = pool.first().map(|c| c.id);
            let vp_id = if self.state.country.has_vice_president {
                pool.get(1).map(|c| c.id)
            } else {
                None
            };

            self.state.presidential_ticket = PresidentialTicket {
                election_active: active,
                election_day: elec_day,
                party_id: player_id,
                mode: "auto".to_string(),
                president_candidate_id: pres_id,
                vice_president_candidate_id: vp_id,
                pool,
            };
        } else {
            self.state.presidential_ticket.election_active = active;
        }
    }

    /// Convierte la fórmula elegida por el jugador en `(Presidente, Vicepresidente?)` si su partido gana.
    pub(super) fn resolve_player_presidential_ticket(
        &mut self,
        win_color: &str,
        fallback_leader: &Politician,
    ) -> (Politician, Option<Politician>) {
        self.ensure_presidential_ticket_pool();
        let to_politician = |c: &DeputyCandidate, role: &str| Politician {
            id: c.id,
            seed: c.seed,
            full_name: c.full_name.clone(),
            gender: c.gender,
            age: c.age,
            party_id: c.party_id.clone(),
            state_id: c.state_id.clone(),
            role: role.to_string(),
            chamber: "Ejecutivo".to_string(),
            occupation: c.occupation.clone(),
            monthly_salary: if role == "Presidente" { 120_000.0 } else { 95_000.0 },
            ideology_primary: c.ideology_primary.clone(),
            ideology_secondary: c.ideology_secondary.clone(),
            ideology: c.ideology,
            loyalty: c.loyalty,
            charisma: c.charisma,
            svg_color: win_color.to_string(),
        };

        let pres = self
            .state
            .presidential_ticket
            .president_candidate_id
            .and_then(|id| self.state.presidential_ticket.pool.iter().find(|c| c.id == id))
            .map(|c| to_politician(c, "Presidente"))
            .unwrap_or_else(|| fallback_leader.clone());

        let vp = if self.state.country.has_vice_president {
            self.state
                .presidential_ticket
                .vice_president_candidate_id
                .and_then(|id| self.state.presidential_ticket.pool.iter().find(|c| c.id == id))
                .map(|c| to_politician(c, "Vicepresidente"))
        } else {
            None
        };
        (pres, vp)
    }
}
