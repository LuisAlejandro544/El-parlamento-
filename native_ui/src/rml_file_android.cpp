/*
 * Implementación de Rml::FileInterface para Android con soporte de mods en `mods/ui/`.
 *
 * Propósito y lógica:
 * - Normaliza rutas relativas y bloquea intentos de traversal (`..`).
 * - Prioriza `<filesDir>/mods/ui/<ruta>` sobre los assets empaquetados en el APK
 *   (`AAssetManager`), permitiendo sustituir `.rml`, `.rcss` o fuentes sin recompilar.
 */

#include "rml_file_android.h"

#include <cstdio>
#include <cstdlib>

namespace {

struct DualFileHandle {
    bool is_disk = false;
    FILE* fp = nullptr;
    AAsset* asset = nullptr;
};

} // namespace

RmlFileAndroid::RmlFileAndroid(AAssetManager* mgr, std::string internal_files_dir)
    : m_asset_mgr(mgr), m_files_dir(std::move(internal_files_dir)) {}

void RmlFileAndroid::SetAssetManager(AAssetManager* mgr) {
    m_asset_mgr = mgr;
}

void RmlFileAndroid::SetInternalFilesDir(const std::string& dir) {
    m_files_dir = dir;
}

std::string RmlFileAndroid::NormalizeRelative(const Rml::String& path) const {
    std::string rel = path;
    // Elimina prefijos absolutos virtuales o ./ repetidos
    while (rel.rfind("./", 0) == 0) rel = rel.substr(2);
    while (!rel.empty() && rel.front() == '/') rel.erase(rel.begin());

    // Normaliza barras invertidas y bloquea escape de directorio
    for (char& ch : rel) {
        if (ch == '\\') ch = '/';
    }
    if (rel.find("..") != std::string::npos) {
        return {};
    }

    // Si RmlUi pide una ruta relativa que no incluye el prefijo `ui/`, antepón `ui/` para assets.
    if (rel.rfind("ui/", 0) == 0) {
        return rel.substr(3);
    }
    return rel;
}

Rml::FileHandle RmlFileAndroid::Open(const Rml::String& path) {
    // Permite abrir fuentes absolutas del sistema Android (p. ej. /system/fonts/Roboto-Regular.ttf)
    if (!path.empty() && path.front() == '/') {
        if (path.rfind("/system/fonts/", 0) == 0 || path.rfind(m_files_dir, 0) == 0) {
            FILE* fp = std::fopen(path.c_str(), "rb");
            if (fp) {
                auto* h = new DualFileHandle();
                h->is_disk = true;
                h->fp = fp;
                return reinterpret_cast<Rml::FileHandle>(h);
            }
        }
        return 0;
    }

    const std::string rel = NormalizeRelative(path);
    if (rel.empty()) return 0;

    // 1. Buscar primero en carpeta de mods del usuario (`<filesDir>/mods/ui/<rel>`)
    if (!m_files_dir.empty()) {
        std::string mod_path = m_files_dir + "/mods/ui/" + rel;
        FILE* fp = std::fopen(mod_path.c_str(), "rb");
        if (fp) {
            auto* h = new DualFileHandle();
            h->is_disk = true;
            h->fp = fp;
            return reinterpret_cast<Rml::FileHandle>(h);
        }
    }

    // 2. Fallback a los assets empaquetados en el APK (`assets/ui/<rel>`)
    if (m_asset_mgr) {
        std::string asset_path = "ui/" + rel;
        AAsset* asset = AAssetManager_open(m_asset_mgr, asset_path.c_str(), AASSET_MODE_STREAMING);
        if (asset) {
            auto* h = new DualFileHandle();
            h->is_disk = false;
            h->asset = asset;
            return reinterpret_cast<Rml::FileHandle>(h);
        }
    }

    return 0;
}

void RmlFileAndroid::Close(Rml::FileHandle file) {
    auto* h = reinterpret_cast<DualFileHandle*>(file);
    if (!h) return;
    if (h->is_disk && h->fp) std::fclose(h->fp);
    if (!h->is_disk && h->asset) AAsset_close(h->asset);
    delete h;
}

size_t RmlFileAndroid::Read(void* buffer, size_t size, Rml::FileHandle file) {
    auto* h = reinterpret_cast<DualFileHandle*>(file);
    if (!h || !buffer || size == 0) return 0;
    if (h->is_disk && h->fp) {
        return std::fread(buffer, 1, size, h->fp);
    }
    if (!h->is_disk && h->asset) {
        int n = AAsset_read(h->asset, buffer, size);
        return n > 0 ? static_cast<size_t>(n) : 0;
    }
    return 0;
}

bool RmlFileAndroid::Seek(Rml::FileHandle file, long offset, int origin) {
    auto* h = reinterpret_cast<DualFileHandle*>(file);
    if (!h) return false;
    if (h->is_disk && h->fp) {
        return std::fseek(h->fp, offset, origin) == 0;
    }
    if (!h->is_disk && h->asset) {
        return AAsset_seek(h->asset, offset, origin) >= 0;
    }
    return false;
}

size_t RmlFileAndroid::Tell(Rml::FileHandle file) {
    auto* h = reinterpret_cast<DualFileHandle*>(file);
    if (!h) return 0;
    if (h->is_disk && h->fp) {
        long pos = std::ftell(h->fp);
        return pos >= 0 ? static_cast<size_t>(pos) : 0;
    }
    if (!h->is_disk && h->asset) {
        off_t len = AAsset_getLength(h->asset);
        off_t rem = AAsset_getRemainingLength(h->asset);
        return len >= rem ? static_cast<size_t>(len - rem) : 0;
    }
    return 0;
}

size_t RmlFileAndroid::Length(Rml::FileHandle file) {
    auto* h = reinterpret_cast<DualFileHandle*>(file);
    if (!h) return 0;
    if (h->is_disk && h->fp) {
        long cur = std::ftell(h->fp);
        std::fseek(h->fp, 0, SEEK_END);
        long end = std::ftell(h->fp);
        std::fseek(h->fp, cur, SEEK_SET);
        return end >= 0 ? static_cast<size_t>(end) : 0;
    }
    if (!h->is_disk && h->asset) {
        off_t len = AAsset_getLength(h->asset);
        return len >= 0 ? static_cast<size_t>(len) : 0;
    }
    return 0;
}
