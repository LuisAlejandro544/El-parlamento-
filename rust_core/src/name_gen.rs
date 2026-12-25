//! Generador determinista de nombres aleatorios realistas para Latinoamérica.
//!
//! Propósito y lógica:
//! - Contiene un PRNG ligero SplitMix64 propio para producir resultados reproducibles a partir
//!   de una semilla (`seed: u64`), sin depender de llamadas costosas del sistema por cada diputado.
//! - Incluye bancos amplios de nombres y apellidos comunes en México, Argentina y Colombia
//!   con concordancia de género para generar líderes, candidatos, legisladores y presidentes.

use crate::models::GenderPresentation;

/// Generador pseudoaleatorio determinista de 64 bits (SplitMix64).
#[derive(Debug, Clone)]
pub struct DetRng {
    state: u64,
}

impl DetRng {
    pub fn new(seed: u64) -> Self {
        Self { state: seed.wrapping_add(0x9E37_79B9_7F4A_7C15) }
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn next_usize(&mut self, upper: usize) -> usize {
        if upper == 0 {
            return 0;
        }
        (self.next_u64() as usize) % upper
    }

    pub fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u64 << 24) as f32)
    }

    pub fn range_f32(&mut self, min: f32, max: f32) -> f32 {
        min + self.next_f32() * (max - min)
    }

    pub fn pick<'a>(&mut self, items: &'a [&'a str]) -> &'a str {
        items[self.next_usize(items.len())]
    }
}

const FEMININE_NAMES: &[&str] = &[
    "Sofía", "Valentina", "Camila", "Mariana", "Lucía", "Gabriela", "Paula", "Valeria",
    "Daniela", "Isabela", "Elena", "Carolina", "Fernanda", "Andrea", "Natalia", "Claudia",
    "Patricia", "Beatriz", "Mónica", "Rosa", "Adriana", "Jimena", "Renata", "Julieta",
    "Ximena", "Martina", "Agustina", "Florencia", "Catalina", "Rocío", "Verónica", "Silvia",
    "Alejandra", "Lorena", "Miriam", "Cecilia", "Lourdes", "Inés", "Pilar", "Teresa",
];

const MASCULINE_NAMES: &[&str] = &[
    "Mateo", "Santiago", "Sebastián", "Alejandro", "Diego", "Daniel", "Nicolás", "Emiliano",
    "Tomás", "Lucas", "Martín", "Joaquín", "Andrés", "Gabriel", "Carlos", "Javier",
    "Fernando", "Ricardo", "Roberto", "Miguel", "Jorge", "Héctor", "Raúl", "Eduardo",
    "Arturo", "Ernesto", "Francisco", "Enrique", "Guillermo", "Sergio", "Pablo", "Álvaro",
    "César", "Gustavo", "Óscar", "Marcos", "Fabián", "Ramiro", "Nicolás", "Mauricio",
];

const NEUTRAL_NAMES: &[&str] = &[
    "Ariel", "Alex", "Andrea", "Cruz", "Gael", "René", "Yael", "Dominique", "Cris", "Jael",
];

const SURNAMES_MEX: &[&str] = &[
    "Hernández", "García", "Martínez", "López", "González", "Pérez", "Rodríguez", "Sánchez",
    "Ramírez", "Cruz", "Flores", "Gómez", "Morales", "Vázquez", "Jiménez", "Reyes",
    "Díaz", "Torres", "Gutiérrez", "Ruiz", "Mendoza", "Aguilar", "Ortiz", "Moreno",
    "Castillo", "Romero", "Álvarez", "Méndez", "Chávez", "Rivera", "Juárez", "Ramos",
    "Vargas", "Salazar", "Herrera", "Medina", "Ibarra", "Cervantes", "Pacheco", "Montes",
];

const SURNAMES_ARG: &[&str] = &[
    "González", "Rodríguez", "Gómez", "Fernández", "López", "Díaz", "Martínez", "Pérez",
    "García", "Sánchez", "Romero", "Sosa", "Álvarez", "Torres", "Ruiz", "Ramírez",
    "Flores", "Benítez", "Acosta", "Medina", "Herrera", "Suárez", "Aguirre", "Giménez",
    "Gutiérrez", "Pereyra", "Rojas", "Molina", "Castro", "Ortiz", "Silva", "Núñez",
    "Cabrera", "Ríos", "Ferreyra", "Rossi", "Bianchi", "Vega", "Paz", "Ledesma",
];

const SURNAMES_COL: &[&str] = &[
    "Rodríguez", "Gómez", "González", "Martínez", "García", "López", "Hernández", "Sánchez",
    "Ramírez", "Pérez", "Díaz", "Torres", "Muñoz", "Rojas", "Moreno", "Jiménez",
    "Vargas", "Castro", "Ortiz", "Álvarez", "Ruiz", "Suárez", "Romero", "Herrera",
    "Valencia", "Quintero", "Gutiérrez", "Mendoza", "Salazar", "Ospina", "Cardona", "Mejía",
    "Restrepo", "Castaño", "Patiño", "Rincón", "Bautista", "Peña", "Arias", "Córdoba",
];

/// Genera un nombre completo realista y presentación de género usando la semilla dada.
pub fn generate_person_name(seed: u64, country_id: &str) -> (String, GenderPresentation) {
    let mut rng = DetRng::new(seed ^ 0xA5A5_5A5A_1234_5678);
    let roll = rng.next_f32();
    let gender = if roll < 0.48 {
        GenderPresentation::Feminine
    } else if roll < 0.96 {
        GenderPresentation::Masculine
    } else {
        GenderPresentation::Neutral
    };

    let first = match gender {
        GenderPresentation::Feminine => rng.pick(FEMININE_NAMES),
        GenderPresentation::Masculine => rng.pick(MASCULINE_NAMES),
        GenderPresentation::Neutral => rng.pick(NEUTRAL_NAMES),
    };

    let pool = match country_id {
        "MEX" => SURNAMES_MEX,
        "ARG" => SURNAMES_ARG,
        "COL" => SURNAMES_COL,
        _ => SURNAMES_MEX,
    };

    let surname1 = rng.pick(pool);
    let mut surname2 = rng.pick(pool);
    if surname2 == surname1 {
        surname2 = pool[(rng.next_usize(pool.len()) + 3) % pool.len()];
    }

    // En Argentina es más frecuente un solo apellido; en México y Colombia, dos.
    let full_name = if country_id == "ARG" && rng.next_f32() < 0.62 {
        format!("{first} {surname1}")
    } else {
        format!("{first} {surname1} {surname2}")
    };

    (full_name, gender)
}

/// Genera el nombre de un partido político nuevo o rival aleatorio (sin marcas registradas).
pub fn generate_party_name_hint(seed: u64) -> (String, String) {
    let mut rng = DetRng::new(seed ^ 0x51F0_12AB_8899_CCDD);
    const PREFIXES: &[&str] = &[
        "Alianza", "Frente", "Movimiento", "Unión", "Partido", "Coalición", "Red", "Acción",
    ];
    const CORES: &[&str] = &[
        "Cívica", "Ciudadana", "Federal", "Democrática", "Popular", "Republicana",
        "Progresista", "Nacional", "Soberana", "Renovadora", "Verde", "Solidaria",
    ];
    let p = rng.pick(PREFIXES);
    let c = rng.pick(CORES);
    let name = format!("{p} {c}");
    let acronym = format!(
        "{}{}",
        p.chars().next().unwrap_or('P'),
        c.chars().next().unwrap_or('C')
    );
    (name, acronym)
}
