#ifndef RML_RENDER_GLES3_H
#define RML_RENDER_GLES3_H

/*
 * Backend OpenGL ES 3.0 para RmlUi 6.2.
 *
 * Propósito y lógica:
 * - Compila y dibuja las geometrías emitidas por RmlUi directamente con shaders GLSL ES 3.00
 *   (sin WebView ni compute shaders, compatible con Android `arm64-v8a` y `armeabi-v7a`).
 * - Soporta texturas SVG generadas en memoria mediante el esquema `svg://`:
 *     - `svg://logo/<hex>/<size>`
 *     - `svg://mini/<seed>/<gender>/<age>/<hex>/<size>`
 *     - `svg://portrait/<seed>/<gender>/<age>/<hex>/<size>`
 *     - `svg://custom/<key>` (p. ej. gráfico vectorial de hemiciclo parlamentario)
 *   rasterizadas al vuelo con **LunaSVG** y cacheadas en GPU con política LRU.
 */

#include <GLES3/gl3.h>
#include <RmlUi/Core/RenderInterface.h>
#include <list>
#include <string>
#include <unordered_map>

class RmlRenderGLES3 : public Rml::RenderInterface {
public:
    RmlRenderGLES3();
    ~RmlRenderGLES3() override;

    void SetCacheDir(const std::string& cache_dir);
    bool InitGL();
    void DestroyGL();
    void SetViewport(int width, int height);
    void BeginFrame();
    void EndFrame();

    // Registra o reemplaza una cadena SVG personalizada (como el hemiciclo parlamentario).
    void RegisterCustomSvg(const std::string& key, const std::string& svg_xml);
    void ClearSvgCache();

    // Implementación de Rml::RenderInterface (RmlUi 6.2)
    Rml::CompiledGeometryHandle CompileGeometry(Rml::Span<const Rml::Vertex> vertices, Rml::Span<const int> indices) override;
    void RenderGeometry(Rml::CompiledGeometryHandle geometry, Rml::Vector2f translation, Rml::TextureHandle texture) override;
    void ReleaseGeometry(Rml::CompiledGeometryHandle geometry) override;

    Rml::TextureHandle LoadTexture(Rml::Vector2i& texture_dimensions, const Rml::String& source) override;
    Rml::TextureHandle GenerateTexture(Rml::Span<const Rml::byte> source, Rml::Vector2i source_dimensions) override;
    void ReleaseTexture(Rml::TextureHandle texture) override;

    void EnableScissorRegion(bool enable) override;
    void SetScissorRegion(Rml::Rectanglei region) override;
    void SetTransform(const Rml::Matrix4f* transform) override;

private:
    bool BuildSvgFromUri(const std::string& uri, std::string& out_svg, int& out_size);
    static std::string UrlDecode(const std::string& encoded);
    static GLuint CompileShader(GLenum type, const char* src);
    void UpdateProjection();

    int m_width = 1280;
    int m_height = 720;
    GLuint m_program_tex = 0;
    GLuint m_program_col = 0;
    GLint m_tex_u_transform = -1;
    GLint m_tex_u_translate = -1;
    GLint m_tex_u_sampler = -1;
    GLint m_col_u_transform = -1;
    GLint m_col_u_translate = -1;

    Rml::Matrix4f m_projection;
    Rml::Matrix4f m_transform;
    bool m_has_transform = false;
    bool m_scissor_enabled = false;
    Rml::Rectanglei m_scissor_region;

    std::string m_cache_dir;
    std::unordered_map<std::string, std::string> m_custom_svgs;
};

#endif // RML_RENDER_GLES3_H
