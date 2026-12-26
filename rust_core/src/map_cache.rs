//! Caché binaria en disco para mallas 3D `.glb`, polígonos de selección y binarios de shaders GLES 3.0.
//!
//! Propósito y lógica:
//! - Evita re-parsear `world_political_map.glb` y los JSON de países/estados en cada arranque.
//! - Almacena un formato binario propio little-endian (sin dependencias extra, compatible con
//!   `arm64-v8a` y `armeabi-v7a`) protegido con número mágico, versión, longitud y hash FNV-1a
//!   de 64 bits de los bytes fuente para invalidación automática al actualizar el APK.
//! - Incluye escritura atómica (`.tmp` -> `rename`) y límites estrictos de lectura para que
//!   un archivo corrupto o truncado nunca provoque pánicos ni alto consumo de memoria.
//! - También serializa/deserializa el contenedor de binarios de programa GLES 3.0 (`PCGB`).

use crate::map_common::{parse_pick_entries_from_json, PickEntry};
#[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
use crate::map_common::{load_glb_meshes, MeshKind, ParsedGlbMesh};
#[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
use glam::Mat4;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

const MAGIC_GLB_CACHE: [u8; 4] = *b"PCGM";
const MAGIC_PICK_CACHE: [u8; 4] = *b"PCGP";
const MAGIC_SHADER_CACHE: [u8; 4] = *b"PCGB";
const CACHE_VERSION: u32 = 1;

const MAX_CACHE_FILE_BYTES: u64 = 64 * 1024 * 1024; // 64 MB
const MAX_MESH_COUNT: usize = 20_000;
const MAX_PICK_COUNT: usize = 10_000;
const MAX_RINGS_PER_ENTRY: usize = 20_000;
const MAX_POINTS_PER_RING: usize = 500_000;
const MAX_FLOATS_PER_MESH: usize = 6 * 1_000_000;
const MAX_INDICES_PER_MESH: usize = 6 * 1_000_000;
const MAX_SHADER_BINARY_BYTES: usize = 8 * 1024 * 1024; // 8 MB

const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

/// Hash FNV-1a de 64 bits (rápido y determinista entre 32 y 64 bits).
pub fn fnv1a_64(bytes: &[u8]) -> u64 {
    fnv1a_64_chain(FNV_OFFSET, bytes)
}

/// Continúa un hash FNV-1a de 64 bits sobre otro bloque de bytes.
pub fn fnv1a_64_chain(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= b as u64;
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

fn write_atomic(path: &Path, data: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("bin.tmp");
    if let Err(e) = fs::write(&tmp, data) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    if let Err(e) = fs::rename(&tmp, path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

fn read_bounded(path: &Path) -> Option<Vec<u8>> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 || meta.len() > MAX_CACHE_FILE_BYTES {
        return None;
    }
    fs::read(path).ok()
}

struct BinReader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> BinReader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0 }
    }

    fn read_bytes(&mut self, len: usize) -> Option<&'a [u8]> {
        let end = self.pos.checked_add(len)?;
        if end > self.data.len() {
            return None;
        }
        let slice = &self.data[self.pos..end];
        self.pos = end;
        Some(slice)
    }

    fn read_u8(&mut self) -> Option<u8> {
        Some(self.read_bytes(1)?[0])
    }

    fn read_u32(&mut self) -> Option<u32> {
        let b = self.read_bytes(4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn read_u64(&mut self) -> Option<u64> {
        let b = self.read_bytes(8)?;
        Some(u64::from_le_bytes([
            b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7],
        ]))
    }

    fn read_f32(&mut self) -> Option<f32> {
        Some(f32::from_bits(self.read_u32()?))
    }

    fn read_string(&mut self, max_len: usize) -> Option<String> {
        let len = self.read_u32()? as usize;
        if len > max_len {
            return None;
        }
        let b = self.read_bytes(len)?;
        std::str::from_utf8(b).ok().map(|s| s.to_string())
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_u64(out: &mut Vec<u8>, v: u64) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn push_f32(out: &mut Vec<u8>, v: f32) {
    out.extend_from_slice(&v.to_bits().to_le_bytes());
}

fn push_string(out: &mut Vec<u8>, s: &str) {
    let bytes = s.as_bytes();
    push_u32(out, bytes.len() as u32);
    out.extend_from_slice(bytes);
}

fn map_cache_dir(cache_root: &Path) -> PathBuf {
    cache_root.join("map_cache")
}

fn shader_cache_dir(cache_root: &Path) -> PathBuf {
    cache_root.join("gles_shaders")
}

// ==========================================
// 1. CACHÉ BINARIA DE POLÍGONOS DE PICKING
// ==========================================

pub fn encode_pick_cache(source_len: u64, source_hash: u64, entries: &[PickEntry]) -> Vec<u8> {
    let mut out = Vec::with_capacity(64 + entries.len() * 64);
    out.extend_from_slice(&MAGIC_PICK_CACHE);
    push_u32(&mut out, CACHE_VERSION);
    push_u64(&mut out, source_len);
    push_u64(&mut out, source_hash);
    push_u32(&mut out, entries.len() as u32);

    for e in entries {
        push_string(&mut out, &e.id);
        push_string(&mut out, &e.name);
        push_f32(&mut out, e.min_x);
        push_f32(&mut out, e.min_y);
        push_f32(&mut out, e.max_x);
        push_f32(&mut out, e.max_y);
        push_u32(&mut out, e.rings.len() as u32);
        for ring in &e.rings {
            push_u32(&mut out, ring.len() as u32);
            for pt in ring {
                push_f32(&mut out, pt[0]);
                push_f32(&mut out, pt[1]);
            }
        }
    }
    out
}

pub fn decode_pick_cache(data: &[u8], expected_len: u64, expected_hash: u64) -> Option<Vec<PickEntry>> {
    let mut r = BinReader::new(data);
    if r.read_bytes(4)? != MAGIC_PICK_CACHE {
        return None;
    }
    if r.read_u32()? != CACHE_VERSION {
        return None;
    }
    if r.read_u64()? != expected_len || r.read_u64()? != expected_hash {
        return None;
    }
    let count = r.read_u32()? as usize;
    if count > MAX_PICK_COUNT {
        return None;
    }
    let mut entries = Vec::with_capacity(count.min(512));
    for _ in 0..count {
        let id = r.read_string(256)?;
        let name = r.read_string(512)?;
        let min_x = r.read_f32()?;
        let min_y = r.read_f32()?;
        let max_x = r.read_f32()?;
        let max_y = r.read_f32()?;
        let ring_count = r.read_u32()? as usize;
        if ring_count > MAX_RINGS_PER_ENTRY {
            return None;
        }
        let mut rings = Vec::with_capacity(ring_count.min(64));
        for _ in 0..ring_count {
            let pt_count = r.read_u32()? as usize;
            if pt_count > MAX_POINTS_PER_RING || r.remaining() < pt_count.checked_mul(8)? {
                return None;
            }
            let mut ring = Vec::with_capacity(pt_count);
            for _ in 0..pt_count {
                ring.push([r.read_f32()?, r.read_f32()?]);
            }
            rings.push(ring);
        }
        entries.push(PickEntry {
            id,
            name,
            min_x,
            min_y,
            max_x,
            max_y,
            rings,
        });
    }
    Some(entries)
}

fn detect_playable_tag(json_str: &str) -> Option<&'static str> {
    let head = if json_str.len() > 2048 {
        let mut end = 2048;
        while end > 0 && !json_str.is_char_boundary(end) {
            end -= 1;
        }
        &json_str[..end]
    } else {
        json_str
    };
    if head.contains("\"MX-") || head.contains("\"MEX\"") {
        Some("MEX")
    } else if head.contains("\"AR-") || head.contains("\"ARG\"") {
        Some("ARG")
    } else if head.contains("\"CO-") || head.contains("\"COL\"") {
        Some("COL")
    } else {
        None
    }
}

fn load_pick_entries_cached_file(
    json_str: &str,
    array_key: &str,
    cache_root: Option<&Path>,
    file_name: &str,
) -> (Vec<PickEntry>, bool) {
    let Some(root) = cache_root else {
        return (parse_pick_entries_from_json(json_str, array_key), false);
    };
    let bytes = json_str.as_bytes();
    let src_len = bytes.len() as u64;
    let src_hash = fnv1a_64(bytes);
    let cache_path = map_cache_dir(root).join(file_name);

    if let Some(raw) = read_bounded(&cache_path) {
        if let Some(entries) = decode_pick_cache(&raw, src_len, src_hash) {
            return (entries, true);
        }
    }

    let entries = parse_pick_entries_from_json(json_str, array_key);
    if !entries.is_empty() {
        let encoded = encode_pick_cache(src_len, src_hash, &entries);
        let _ = write_atomic(&cache_path, &encoded);
    }
    (entries, false)
}

/// Carga polígonos de países del mundo usando caché binaria (`world_countries_v1.bin`).
pub fn load_world_countries_cached(json_str: &str, cache_root: Option<&Path>) -> (Vec<PickEntry>, bool) {
    load_pick_entries_cached_file(json_str, "countries", cache_root, "world_countries_v1.bin")
}

/// Carga polígonos de un país jugable (`MEX`/`ARG`/`COL`) usando caché binaria.
pub fn load_playable_country_cached(json_str: &str, cache_root: Option<&Path>) -> (Vec<PickEntry>, bool) {
    let Some(tag) = detect_playable_tag(json_str) else {
        return (parse_pick_entries_from_json(json_str, "states"), false);
    };
    let fname = format!("playable_{tag}_v1.bin");
    load_pick_entries_cached_file(json_str, "states", cache_root, &fname)
}

// ==========================================
// 2. CACHÉ BINARIA DE MALLAS 3D `.GLB`
// ==========================================

#[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
pub fn encode_glb_cache(
    source_len: u64,
    source_hash: u64,
    meshes: &[ParsedGlbMesh],
    country_count: usize,
    state_count: usize,
) -> Vec<u8> {
    let approx_bytes: usize = 64 + meshes
        .iter()
        .map(|m| 96 + m.id.len() + m.interleaved.len() * 4 + m.indices.len() * 4)
        .sum::<usize>();
    let mut out = Vec::with_capacity(approx_bytes);
    out.extend_from_slice(&MAGIC_GLB_CACHE);
    push_u32(&mut out, CACHE_VERSION);
    push_u64(&mut out, source_len);
    push_u64(&mut out, source_hash);
    push_u32(&mut out, country_count as u32);
    push_u32(&mut out, state_count as u32);
    push_u32(&mut out, meshes.len() as u32);

    for m in meshes {
        let kind_byte: u8 = match m.kind {
            MeshKind::State => 0,
            MeshKind::Country => 1,
            MeshKind::Border => 2,
        };
        out.push(kind_byte);
        push_string(&mut out, &m.id);
        for v in m.base_model.to_cols_array() {
            push_f32(&mut out, v);
        }
        for c in m.default_rgb {
            push_f32(&mut out, c);
        }
        push_u32(&mut out, m.interleaved.len() as u32);
        for f in &m.interleaved {
            push_f32(&mut out, *f);
        }
        push_u32(&mut out, m.indices.len() as u32);
        for idx in &m.indices {
            push_u32(&mut out, *idx);
        }
    }
    out
}

#[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
pub fn decode_glb_cache(
    data: &[u8],
    expected_len: u64,
    expected_hash: u64,
) -> Option<(Vec<ParsedGlbMesh>, usize, usize)> {
    let mut r = BinReader::new(data);
    if r.read_bytes(4)? != MAGIC_GLB_CACHE {
        return None;
    }
    if r.read_u32()? != CACHE_VERSION {
        return None;
    }
    if r.read_u64()? != expected_len || r.read_u64()? != expected_hash {
        return None;
    }
    let country_count = r.read_u32()? as usize;
    let state_count = r.read_u32()? as usize;
    let mesh_count = r.read_u32()? as usize;
    if mesh_count > MAX_MESH_COUNT {
        return None;
    }

    let mut meshes = Vec::with_capacity(mesh_count);
    for _ in 0..mesh_count {
        let kind = match r.read_u8()? {
            0 => MeshKind::State,
            1 => MeshKind::Country,
            2 => MeshKind::Border,
            _ => return None,
        };
        let id = r.read_string(256)?;
        let mut mat_cols = [0.0f32; 16];
        for slot in &mut mat_cols {
            *slot = r.read_f32()?;
        }
        let default_rgb = [r.read_f32()?, r.read_f32()?, r.read_f32()?];

        let f_count = r.read_u32()? as usize;
        if f_count > MAX_FLOATS_PER_MESH || r.remaining() < f_count.checked_mul(4)? {
            return None;
        }
        let mut interleaved = Vec::with_capacity(f_count);
        for _ in 0..f_count {
            interleaved.push(r.read_f32()?);
        }

        let i_count = r.read_u32()? as usize;
        if i_count > MAX_INDICES_PER_MESH || r.remaining() < i_count.checked_mul(4)? {
            return None;
        }
        let mut indices = Vec::with_capacity(i_count);
        for _ in 0..i_count {
            indices.push(r.read_u32()?);
        }

        meshes.push(ParsedGlbMesh {
            kind,
            id,
            interleaved,
            indices,
            base_model: Mat4::from_cols_array(&mat_cols),
            default_rgb,
        });
    }

    Some((meshes, country_count, state_count))
}

/// Decodifica mallas `.glb` reutilizando `glb_meshes_v1.bin` si coincide con el hash fuente.
/// Devuelve `(meshes, country_count, state_count, from_cache)`.
#[cfg(any(feature = "gles_renderer", feature = "vulkan_renderer"))]
pub fn load_glb_meshes_cached(
    bytes: &[u8],
    cache_root: Option<&Path>,
) -> Result<(Vec<ParsedGlbMesh>, usize, usize, bool), String> {
    let Some(root) = cache_root else {
        let (m, cc, sc) = load_glb_meshes(bytes)?;
        return Ok((m, cc, sc, false));
    };

    let src_len = bytes.len() as u64;
    let src_hash = fnv1a_64(bytes);
    let cache_path = map_cache_dir(root).join("glb_meshes_v1.bin");

    if let Some(raw) = read_bounded(&cache_path) {
        if let Some((meshes, cc, sc)) = decode_glb_cache(&raw, src_len, src_hash) {
            return Ok((meshes, cc, sc, true));
        }
    }

    let (meshes, cc, sc) = load_glb_meshes(bytes)?;
    if !meshes.is_empty() {
        let encoded = encode_glb_cache(src_len, src_hash, &meshes, cc, sc);
        let _ = write_atomic(&cache_path, &encoded);
    }
    Ok((meshes, cc, sc, false))
}

// ==========================================
// 3. CACHÉ BINARIA DE SHADERS GLES 3.0
// ==========================================

pub fn encode_shader_binary(key_hash: u64, format: u32, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(24 + payload.len());
    out.extend_from_slice(&MAGIC_SHADER_CACHE);
    push_u32(&mut out, CACHE_VERSION);
    push_u32(&mut out, format);
    push_u32(&mut out, payload.len() as u32);
    push_u64(&mut out, key_hash);
    out.extend_from_slice(payload);
    out
}

pub fn decode_shader_binary(data: &[u8], expected_key_hash: u64) -> Option<(u32, Vec<u8>)> {
    let mut r = BinReader::new(data);
    if r.read_bytes(4)? != MAGIC_SHADER_CACHE {
        return None;
    }
    if r.read_u32()? != CACHE_VERSION {
        return None;
    }
    let format = r.read_u32()?;
    let payload_len = r.read_u32()? as usize;
    let key_hash = r.read_u64()?;
    if key_hash != expected_key_hash || payload_len == 0 || payload_len > MAX_SHADER_BINARY_BYTES {
        return None;
    }
    if r.remaining() != payload_len {
        return None;
    }
    let payload = r.read_bytes(payload_len)?.to_vec();
    Some((format, payload))
}

pub fn load_shader_binary_file(
    cache_root: &Path,
    file_name: &str,
    expected_key_hash: u64,
) -> Option<(u32, Vec<u8>)> {
    let path = shader_cache_dir(cache_root).join(file_name);
    let raw = read_bounded(&path)?;
    match decode_shader_binary(&raw, expected_key_hash) {
        Some(res) => Some(res),
        None => {
            let _ = fs::remove_file(&path);
            None
        }
    }
}

pub fn save_shader_binary_file(
    cache_root: &Path,
    file_name: &str,
    key_hash: u64,
    format: u32,
    payload: &[u8],
) -> io::Result<()> {
    if payload.is_empty() || payload.len() > MAX_SHADER_BINARY_BYTES {
        return Ok(());
    }
    let path = shader_cache_dir(cache_root).join(file_name);
    let encoded = encode_shader_binary(key_hash, format, payload);
    write_atomic(&path, &encoded)
}

pub fn remove_shader_binary_file(cache_root: &Path, file_name: &str) {
    let path = shader_cache_dir(cache_root).join(file_name);
    let _ = fs::remove_file(path);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pick_cache_roundtrip_and_invalidation() {
        let entries = vec![PickEntry {
            id: "MX-CMX".to_string(),
            name: "Ciudad de México".to_string(),
            min_x: -99.4,
            min_y: 19.0,
            max_x: -98.9,
            max_y: 19.6,
            rings: vec![vec![[-99.3, 19.1], [-99.0, 19.1], [-99.0, 19.5]]],
        }];
        let bytes = encode_pick_cache(123, 0xABCD, &entries);
        let decoded = decode_pick_cache(&bytes, 123, 0xABCD).expect("pick cache válido");
        assert_eq!(decoded.len(), 1);
        assert_eq!(decoded[0].id, "MX-CMX");
        assert_eq!(decoded[0].rings[0].len(), 3);
        // Hash distinto invalida cleanly.
        assert!(decode_pick_cache(&bytes, 123, 0xABCE).is_none());
        // Truncado no hace panic.
        assert!(decode_pick_cache(&bytes[..12], 123, 0xABCD).is_none());
    }

    #[test]
    fn shader_binary_roundtrip_and_corruption() {
        let payload = vec![1u8, 2, 3, 4, 5, 6];
        let encoded = encode_shader_binary(0x11223344, 0x87FF, &payload);
        let (fmt, out) = decode_shader_binary(&encoded, 0x11223344).expect("shader cache válido");
        assert_eq!(fmt, 0x87FF);
        assert_eq!(out, payload);
        assert!(decode_shader_binary(&encoded, 0x9999).is_none());
        let mut corrupt = encoded.clone();
        corrupt.pop();
        assert!(decode_shader_binary(&corrupt, 0x11223344).is_none());
    }
}
