#ifndef RML_FILE_ANDROID_H
#define RML_FILE_ANDROID_H

/*
 * Implementación de Rml::FileInterface para Android con soporte de **mods de UI**.
 *
 * Propósito y lógica:
 * - Antes de leer un archivo `.rml`, `.rcss` o fuente desde el APK (`AAssetManager`),
 *   comprueba si existe una versión modificada por el jugador dentro de:
 *     `<filesDir>/mods/ui/<ruta_relativa>`
 * - Esto permite crear e instalar mods que cambien o mejoren la interfaz sin recompilar el APK.
 */

#include <RmlUi/Core/FileInterface.h>
#include <android/asset_manager.h>
#include <string>

class RmlFileAndroid : public Rml::FileInterface {
public:
    RmlFileAndroid(AAssetManager* mgr, std::string internal_files_dir);

    void SetAssetManager(AAssetManager* mgr);
    void SetInternalFilesDir(const std::string& dir);

    Rml::FileHandle Open(const Rml::String& path) override;
    void Close(Rml::FileHandle file) override;
    size_t Read(void* buffer, size_t size, Rml::FileHandle file) override;
    bool Seek(Rml::FileHandle file, long offset, int origin) override;
    size_t Tell(Rml::FileHandle file) override;
    size_t Length(Rml::FileHandle file) override;

private:
    AAssetManager* m_asset_mgr = nullptr;
    std::string m_files_dir;
    std::string NormalizeRelative(const Rml::String& path) const;
};

#endif // RML_FILE_ANDROID_H
