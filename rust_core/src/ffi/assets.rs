//! Exportaciones FFI para descomprimir `.glb.zst` y leer archivos desde `.tar.zst`.
//!
//! Propósito y lógica:
//! - Expone una interfaz C ABI segura (`catch_unwind`) para que C++ (`AppController`)
//!   abra `data.tar.zst`, `parliament_models.tar.zst` y `world_political_map.glb.zst`
//!   usando el decodificador Rust puro (`asset_pack.rs`).
//! - Toda memoria devuelta por `pulso_zstd_decompress` se libera exclusivamente con
//!   `pulso_buffer_free`; las lecturas de `pulso_tar_zst_read` son préstamos sin copia
//!   válidos mientras `PulsoPack*` siga abierto.

use super::{cstr_to_string, emit_log};
use crate::asset_pack::{decompress_zstd, load_tar_zst_entries, normalize_entry_path};
use std::collections::HashMap;
use std::os::raw::c_char;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::ptr;

/// Paquete `.tar.zst` indexado en memoria, propiedad de C++ hasta llamar `pulso_tar_zst_close`.
pub struct PulsoPack {
    entries: HashMap<String, Vec<u8>>,
}

/// Descomprime un búfer `.zst` en memoria. El llamador debe liberar el resultado con `pulso_buffer_free`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_zstd_decompress(
    src: *const u8,
    src_len: usize,
    out_ptr: *mut *mut u8,
    out_len: *mut usize,
) -> bool {
    if src.is_null() || src_len == 0 || out_ptr.is_null() || out_len.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let compressed = unsafe { std::slice::from_raw_parts(src, src_len) };
        match decompress_zstd(compressed) {
            Ok(bytes) => {
                if bytes.is_empty() {
                    unsafe {
                        *out_ptr = ptr::null_mut();
                        *out_len = 0;
                    }
                    return true;
                }
                let boxed = bytes.into_boxed_slice();
                let len = boxed.len();
                let raw = Box::into_raw(boxed) as *mut u8;
                unsafe {
                    *out_ptr = raw;
                    *out_len = len;
                }
                true
            }
            Err(e) => {
                emit_log(2, "AssetPack", &e);
                false
            }
        }
    }))
    .unwrap_or(false)
}

/// Libera un búfer asignado por `pulso_zstd_decompress`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_buffer_free(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        let slice = std::slice::from_raw_parts_mut(ptr, len);
        let _ = Box::from_raw(slice as *mut [u8]);
    }));
}

/// Descomprime e indexa en memoria un paquete `.tar.zst`. Devuelve `NULL` si falla.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_tar_zst_open(src: *const u8, src_len: usize) -> *mut PulsoPack {
    if src.is_null() || src_len == 0 {
        return ptr::null_mut();
    }
    catch_unwind(AssertUnwindSafe(|| {
        let compressed = unsafe { std::slice::from_raw_parts(src, src_len) };
        match load_tar_zst_entries(compressed) {
            Ok(entries) => {
                emit_log(
                    1,
                    "AssetPack",
                    &format!("Paquete .tar.zst abierto ({} archivos).", entries.len()),
                );
                Box::into_raw(Box::new(PulsoPack { entries }))
            }
            Err(e) => {
                emit_log(2, "AssetPack", &e);
                ptr::null_mut()
            }
        }
    }))
    .unwrap_or(ptr::null_mut())
}

/// Obtiene un préstamo sin copia de los bytes de `entry_path` dentro de `pack`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_tar_zst_read(
    pack: *const PulsoPack,
    entry_path: *const c_char,
    out_ptr: *mut *const u8,
    out_len: *mut usize,
) -> bool {
    if pack.is_null() || entry_path.is_null() || out_ptr.is_null() || out_len.is_null() {
        return false;
    }
    catch_unwind(AssertUnwindSafe(|| {
        let key = normalize_entry_path(&cstr_to_string(entry_path));
        let p = unsafe { &*pack };
        match p.entries.get(&key) {
            Some(bytes) => {
                unsafe {
                    *out_ptr = bytes.as_ptr();
                    *out_len = bytes.len();
                }
                true
            }
            None => false,
        }
    }))
    .unwrap_or(false)
}

/// Libera un paquete `.tar.zst` abierto con `pulso_tar_zst_open`.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn pulso_tar_zst_close(pack: *mut PulsoPack) {
    if pack.is_null() {
        return;
    }
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        drop(Box::from_raw(pack));
    }));
}
