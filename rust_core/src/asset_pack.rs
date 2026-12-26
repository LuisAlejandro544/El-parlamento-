//! Lector en memoria de paquetes comprimidos con Zstandard (`.zst` y `.tar.zst`).
//!
//! Propósito y lógica:
//! - Permite empaquetar todos los `.txt`/`.json` en `data.tar.zst`, los modelos 3D
//!   del parlamento en `parliament_models.tar.zst` y el mapa mundial en
//!   `world_political_map.glb.zst`, manteniendo compatibilidad con exploradores
//!   como ZArchiver, MT Manager o 7-Zip.
//! - Usa únicamente crates en Rust puro con licencias permisivas (`ruzstd` MIT y
//!   `tar` MIT/Apache-2.0) para compilar sin fricción tanto en `arm64-v8a` como
//!   en `armeabi-v7a`, sin escribir nada en disco del teléfono.

use ruzstd::decoding::StreamingDecoder;
use std::collections::HashMap;
use std::io::Read;
use tar::Archive;

/// Normaliza rutas internas de archivos TAR (`./data/foo.txt` -> `data/foo.txt`).
pub fn normalize_entry_path(raw: &str) -> String {
    let unified = raw.replace('\\', "/");
    let mut trimmed = unified.as_str();
    while let Some(rest) = trimmed.strip_prefix("./") {
        trimmed = rest;
    }
    trimmed.trim_start_matches('/').to_string()
}

/// Descomprime un búfer Zstandard de un solo frame a un `Vec<u8>` en memoria.
pub fn decompress_zstd(compressed: &[u8]) -> Result<Vec<u8>, String> {
    if compressed.is_empty() {
        return Err("Búfer Zstandard vacío.".to_string());
    }
    let mut decoder = StreamingDecoder::new(compressed)
        .map_err(|e| format!("No se pudo iniciar decodificador Zstandard: {e}"))?;
    let mut out = Vec::new();
    decoder
        .read_to_end(&mut out)
        .map_err(|e| format!("Error al descomprimir datos Zstandard: {e}"))?;
    Ok(out)
}

/// Descomprime un archivo `.tar.zst` y carga sus archivos regulares en un mapa `ruta -> bytes`.
pub fn load_tar_zst_entries(compressed: &[u8]) -> Result<HashMap<String, Vec<u8>>, String> {
    let raw_tar = decompress_zstd(compressed)?;
    let mut archive = Archive::new(raw_tar.as_slice());
    let entries = archive
        .entries()
        .map_err(|e| format!("No se pudieron leer las entradas TAR: {e}"))?;

    let mut files = HashMap::new();
    for entry_res in entries {
        let mut entry =
            entry_res.map_err(|e| format!("Entrada TAR inválida dentro del paquete: {e}"))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry
            .path()
            .map_err(|e| format!("Ruta inválida dentro del paquete TAR: {e}"))?;
        let key = normalize_entry_path(&path.to_string_lossy());
        if key.is_empty() {
            continue;
        }
        let mut data = Vec::new();
        entry
            .read_to_end(&mut data)
            .map_err(|e| format!("Error leyendo '{key}' desde el paquete TAR: {e}"))?;
        files.insert(key, data);
    }
    Ok(files)
}
