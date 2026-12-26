/*
 * Implementación del renderizador OpenGL ES 3.0 para RmlUi 6.2 con soporte LunaSVG.
 *
 * Propósito y lógica:
 * - Usa dos shaders GLSL ES 3.00 ligeros (con textura y de color plano) con mezcla
 *   premultiplicada (`GL_ONE`, `GL_ONE_MINUS_SRC_ALPHA`) compatible con RmlUi 6.x y LunaSVG.
 * - Rasteriza URIs `svg://...` dinámicamente en memoria mediante la API C FFI de Rust
 *   (`pulso_generate_*_svg`) o SVGs registrados (como el hemiciclo) con LunaSVG v3.2.1.
 */

#include "rml_render_gles3.h"
#include "pulso_ffi.h"

#include <android/log.h>
#include <lunasvg.h>
#include <sys/stat.h>

#include <algorithm>
#include <cctype>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <fstream>
#include <sstream>
#include <vector>

#define LOG_TAG "PulsoRmlRender"
#define LOGE(...) __android_log_print(ANDROID_LOG_ERROR, LOG_TAG, __VA_ARGS__)
#define LOGI(...) __android_log_print(ANDROID_LOG_INFO, LOG_TAG, __VA_ARGS__)

namespace {

struct CompiledGeoGLES3 {
    GLuint vao = 0;
    GLuint vbo = 0;
    GLuint ibo = 0;
    GLsizei index_count = 0;
};

const char* kVertShaderSrc = R"(#version 300 es
precision highp float;
layout(location = 0) in vec2 in_pos;
layout(location = 1) in vec4 in_col;
layout(location = 2) in vec2 in_uv;

uniform mat4 u_transform;
uniform vec2 u_translate;

out vec4 v_col;
out vec2 v_uv;

void main() {
    v_col = in_col;
    v_uv = in_uv;
    vec2 pos = in_pos + u_translate;
    gl_Position = u_transform * vec4(pos, 0.0, 1.0);
}
)";

const char* kFragTexSrc = R"(#version 300 es
precision mediump float;
in vec4 v_col;
in vec2 v_uv;
uniform sampler2D u_tex;
out vec4 out_col;

void main() {
    out_col = texture(u_tex, v_uv) * v_col;
}
)";

const char* kFragColSrc = R"(#version 300 es
precision mediump float;
in vec4 v_col;
out vec4 out_col;

void main() {
    out_col = v_col;
}
)";

constexpr uint32_t kShaderCacheMagic = 0x50434742u; // "PCGB"
constexpr uint32_t kShaderCacheVersion = 1u;
constexpr size_t kMaxShaderBinaryBytes = 8u * 1024u * 1024u;

#pragma pack(push, 1)
struct ShaderBinaryHeader {
    uint32_t magic;
    uint32_t version;
    uint32_t format;
    uint32_t payload_len;
    uint64_t key_hash;
};
#pragma pack(pop)

void DrainGlErrors() {
    for (int i = 0; i < 8; ++i) {
        if (glGetError() == GL_NO_ERROR) break;
    }
}

uint64_t Fnv1a64Chain(uint64_t h, const void* ptr, size_t len) {
    const auto* bytes = static_cast<const uint8_t*>(ptr);
    for (size_t i = 0; i < len; ++i) {
        h ^= static_cast<uint64_t>(bytes[i]);
        h *= 0x100000001b3ULL;
    }
    return h;
}

uint64_t ComputeProgramCacheKey(const char* vert_src, const char* frag_src) {
    const char* renderer = reinterpret_cast<const char*>(glGetString(GL_RENDERER));
    const char* version = reinterpret_cast<const char*>(glGetString(GL_VERSION));
    const uint8_t sep = 0;
    uint64_t h = 0xcbf29ce484222325ULL;
    if (vert_src) h = Fnv1a64Chain(h, vert_src, std::strlen(vert_src));
    h = Fnv1a64Chain(h, &sep, 1);
    if (frag_src) h = Fnv1a64Chain(h, frag_src, std::strlen(frag_src));
    h = Fnv1a64Chain(h, &sep, 1);
    if (renderer) h = Fnv1a64Chain(h, renderer, std::strlen(renderer));
    h = Fnv1a64Chain(h, &sep, 1);
    if (version) h = Fnv1a64Chain(h, version, std::strlen(version));
    return h;
}

GLuint TryLoadProgramBinary(const std::string& path, uint64_t expected_key) {
    if (path.empty()) return 0;
    std::ifstream ifs(path, std::ios::binary | std::ios::ate);
    if (!ifs.is_open()) return 0;
    const std::streamsize file_sz = ifs.tellg();
    if (file_sz <= static_cast<std::streamsize>(sizeof(ShaderBinaryHeader)) ||
        static_cast<size_t>(file_sz) > sizeof(ShaderBinaryHeader) + kMaxShaderBinaryBytes) {
        return 0;
    }
    ifs.seekg(0, std::ios::beg);
    ShaderBinaryHeader hdr {};
    if (!ifs.read(reinterpret_cast<char*>(&hdr), sizeof(hdr))) return 0;

    const size_t payload_sz = static_cast<size_t>(file_sz) - sizeof(hdr);
    if (hdr.magic != kShaderCacheMagic ||
        hdr.version != kShaderCacheVersion ||
        hdr.key_hash != expected_key ||
        hdr.payload_len == 0 ||
        hdr.payload_len != payload_sz) {
        std::remove(path.c_str());
        return 0;
    }

    std::vector<uint8_t> payload(payload_sz);
    if (!ifs.read(reinterpret_cast<char*>(payload.data()), static_cast<std::streamsize>(payload_sz))) {
        return 0;
    }

    GLuint prog = glCreateProgram();
    if (!prog) return 0;
    glProgramBinary(prog, static_cast<GLenum>(hdr.format), payload.data(), static_cast<GLsizei>(payload.size()));
    DrainGlErrors();
    GLint ok = 0;
    glGetProgramiv(prog, GL_LINK_STATUS, &ok);
    if (!ok) {
        glDeleteProgram(prog);
        std::remove(path.c_str());
        return 0;
    }
    return prog;
}

void SaveProgramBinary(GLuint prog, const std::string& dir, const std::string& path, uint64_t key_hash) {
    if (!prog || path.empty()) return;
    GLint bin_len = 0;
    glGetProgramiv(prog, GL_PROGRAM_BINARY_LENGTH, &bin_len);
    DrainGlErrors();
    if (bin_len <= 0 || static_cast<size_t>(bin_len) > kMaxShaderBinaryBytes) return;

    std::vector<uint8_t> payload(static_cast<size_t>(bin_len));
    GLsizei written = 0;
    GLenum format = 0;
    glGetProgramBinary(prog, bin_len, &written, &format, payload.data());
    DrainGlErrors();
    if (written <= 0 || static_cast<size_t>(written) > payload.size()) return;
    payload.resize(static_cast<size_t>(written));

    mkdir(dir.c_str(), 0755);
    const std::string tmp_path = path + ".tmp";
    ShaderBinaryHeader hdr {};
    hdr.magic = kShaderCacheMagic;
    hdr.version = kShaderCacheVersion;
    hdr.format = static_cast<uint32_t>(format);
    hdr.payload_len = static_cast<uint32_t>(payload.size());
    hdr.key_hash = key_hash;

    std::ofstream ofs(tmp_path, std::ios::binary | std::ios::trunc);
    if (!ofs.is_open()) return;
    ofs.write(reinterpret_cast<const char*>(&hdr), sizeof(hdr));
    ofs.write(reinterpret_cast<const char*>(payload.data()), static_cast<std::streamsize>(payload.size()));
    bool ok = ofs.good();
    ofs.close();
    if (ok) {
        if (std::rename(tmp_path.c_str(), path.c_str()) != 0) {
            std::remove(tmp_path.c_str());
        }
    } else {
        std::remove(tmp_path.c_str());
    }
}

GLuint LinkProgram(GLuint vert, GLuint frag, bool retrievable_hint) {
    GLuint prog = glCreateProgram();
    glAttachShader(prog, vert);
    glAttachShader(prog, frag);
    if (retrievable_hint) {
        glProgramParameteri(prog, GL_PROGRAM_BINARY_RETRIEVABLE_HINT, GL_TRUE);
    }
    glLinkProgram(prog);

    GLint ok = 0;
    glGetProgramiv(prog, GL_LINK_STATUS, &ok);
    if (!ok) {
        char buf[512];
        glGetProgramInfoLog(prog, sizeof(buf), nullptr, buf);
        LOGE("Error enlazando shader RmlUi: %s", buf);
        glDeleteProgram(prog);
        return 0;
    }
    return prog;
}

std::vector<std::string> SplitSlash(const std::string& s) {
    std::vector<std::string> parts;
    size_t start = 0;
    while (start <= s.size()) {
        size_t pos = s.find('/', start);
        if (pos == std::string::npos) {
            parts.push_back(s.substr(start));
            break;
        }
        parts.push_back(s.substr(start, pos - start));
        start = pos + 1;
    }
    return parts;
}

std::string TakeOwnedRustStr(char* ptr) {
    if (!ptr) return {};
    std::string out(ptr);
    pulso_free_string(ptr);
    return out;
}

} // namespace

RmlRenderGLES3::RmlRenderGLES3()
    : m_projection(Rml::Matrix4f::Identity()), m_transform(Rml::Matrix4f::Identity()) {}

RmlRenderGLES3::~RmlRenderGLES3() {
    DestroyGL();
}

GLuint RmlRenderGLES3::CompileShader(GLenum type, const char* src) {
    GLuint shader = glCreateShader(type);
    glShaderSource(shader, 1, &src, nullptr);
    glCompileShader(shader);
    GLint ok = 0;
    glGetShaderiv(shader, GL_COMPILE_STATUS, &ok);
    if (!ok) {
        char buf[512];
        glGetShaderInfoLog(shader, sizeof(buf), nullptr, buf);
        LOGE("Error compilando shader GLES3: %s", buf);
        glDeleteShader(shader);
        return 0;
    }
    return shader;
}

void RmlRenderGLES3::SetCacheDir(const std::string& cache_dir) {
    m_cache_dir = cache_dir;
}

bool RmlRenderGLES3::InitGL() {
    DestroyGL();

    GLint num_formats = 0;
    glGetIntegerv(GL_NUM_PROGRAM_BINARY_FORMATS, &num_formats);
    DrainGlErrors();
    const bool can_cache = (num_formats > 0) && !m_cache_dir.empty();
    const std::string shader_dir = can_cache ? (m_cache_dir + "/gles_shaders") : std::string();
    const std::string tex_cache_path = can_cache ? (shader_dir + "/rml_tex_v1.bin") : std::string();
    const std::string col_cache_path = can_cache ? (shader_dir + "/rml_col_v1.bin") : std::string();
    const uint64_t tex_key = can_cache ? ComputeProgramCacheKey(kVertShaderSrc, kFragTexSrc) : 0;
    const uint64_t col_key = can_cache ? ComputeProgramCacheKey(kVertShaderSrc, kFragColSrc) : 0;

    bool tex_cached = false;
    bool col_cached = false;
    if (can_cache) {
        m_program_tex = TryLoadProgramBinary(tex_cache_path, tex_key);
        tex_cached = (m_program_tex != 0);
        m_program_col = TryLoadProgramBinary(col_cache_path, col_key);
        col_cached = (m_program_col != 0);
    }

    if (!m_program_tex || !m_program_col) {
        GLuint vs = CompileShader(GL_VERTEX_SHADER, kVertShaderSrc);
        if (!vs) {
            DestroyGL();
            return false;
        }
        if (!m_program_tex) {
            GLuint fs_tex = CompileShader(GL_FRAGMENT_SHADER, kFragTexSrc);
            if (!fs_tex) {
                glDeleteShader(vs);
                DestroyGL();
                return false;
            }
            m_program_tex = LinkProgram(vs, fs_tex, can_cache);
            glDeleteShader(fs_tex);
            if (m_program_tex && can_cache) {
                SaveProgramBinary(m_program_tex, shader_dir, tex_cache_path, tex_key);
            }
        }
        if (!m_program_col) {
            GLuint fs_col = CompileShader(GL_FRAGMENT_SHADER, kFragColSrc);
            if (!fs_col) {
                glDeleteShader(vs);
                DestroyGL();
                return false;
            }
            m_program_col = LinkProgram(vs, fs_col, can_cache);
            glDeleteShader(fs_col);
            if (m_program_col && can_cache) {
                SaveProgramBinary(m_program_col, shader_dir, col_cache_path, col_key);
            }
        }
        glDeleteShader(vs);
    }

    if (!m_program_tex || !m_program_col) {
        DestroyGL();
        return false;
    }

    m_tex_u_transform = glGetUniformLocation(m_program_tex, "u_transform");
    m_tex_u_translate = glGetUniformLocation(m_program_tex, "u_translate");
    m_tex_u_sampler = glGetUniformLocation(m_program_tex, "u_tex");
    m_col_u_transform = glGetUniformLocation(m_program_col, "u_transform");
    m_col_u_translate = glGetUniformLocation(m_program_col, "u_translate");

    UpdateProjection();
    LOGI(
        "RmlRenderGLES3 listo (shader_tex=%s, shader_col=%s)",
        tex_cached ? "cache" : "glsl",
        col_cached ? "cache" : "glsl"
    );
    return true;
}

void RmlRenderGLES3::DestroyGL() {
    if (m_program_tex) {
        glDeleteProgram(m_program_tex);
        m_program_tex = 0;
    }
    if (m_program_col) {
        glDeleteProgram(m_program_col);
        m_program_col = 0;
    }
}

void RmlRenderGLES3::SetViewport(int width, int height) {
    m_width = std::max(1, width);
    m_height = std::max(1, height);
    UpdateProjection();
}

void RmlRenderGLES3::UpdateProjection() {
    m_projection = Rml::Matrix4f::ProjectOrtho(
        0.0f,
        static_cast<float>(m_width),
        static_cast<float>(m_height),
        0.0f,
        -10000.0f,
        10000.0f
    );
}

void RmlRenderGLES3::BeginFrame() {
    glViewport(0, 0, m_width, m_height);
    glDisable(GL_DEPTH_TEST);
    glDisable(GL_CULL_FACE);
    glDisable(GL_STENCIL_TEST);
    glDisable(GL_SCISSOR_TEST);
    glEnable(GL_BLEND);
    glBlendEquation(GL_FUNC_ADD);
    glBlendFunc(GL_ONE, GL_ONE_MINUS_SRC_ALPHA);
    m_scissor_enabled = false;
    m_has_transform = false;
}

void RmlRenderGLES3::EndFrame() {
    glDisable(GL_SCISSOR_TEST);
    glBindVertexArray(0);
    glUseProgram(0);
}

void RmlRenderGLES3::RegisterCustomSvg(const std::string& key, const std::string& svg_xml) {
    m_custom_svgs[key] = svg_xml;
}

void RmlRenderGLES3::ClearSvgCache() {
    // Las texturas SVG se regeneran por RmlUi al cambiar el atributo `src` o recargar el documento.
}

std::string RmlRenderGLES3::UrlDecode(const std::string& encoded) {
    std::string out;
    out.reserve(encoded.size());
    for (size_t i = 0; i < encoded.size(); ++i) {
        if (encoded[i] == '%' && i + 2 < encoded.size()) {
            char hex[3] = { encoded[i + 1], encoded[i + 2], 0 };
            char* end = nullptr;
            long val = std::strtol(hex, &end, 16);
            if (end == hex + 2) {
                out.push_back(static_cast<char>(val));
                i += 2;
                continue;
            }
        }
        out.push_back(encoded[i]);
    }
    return out;
}

bool RmlRenderGLES3::BuildSvgFromUri(const std::string& uri, std::string& out_svg, int& out_size) {
    const std::string prefix = "svg://";
    if (uri.rfind(prefix, 0) != 0) return false;

    std::string rest = uri.substr(prefix.size());
    // Elimina parámetros de versión (?v=...) empleados para invalidar caché de RmlUi.
    size_t qpos = rest.find('?');
    if (qpos != std::string::npos) {
        rest = rest.substr(0, qpos);
    }

    auto parts = SplitSlash(rest);
    if (parts.empty()) return false;

    const std::string& kind = parts[0];
    if (kind == "custom" && parts.size() >= 2) {
        auto it = m_custom_svgs.find(parts[1]);
        if (it == m_custom_svgs.end()) return false;
        out_svg = it->second;
        out_size = 0; // Usa dimensiones intrínsecas del viewBox/width/height
        return true;
    }

    if (kind == "logo" && parts.size() >= 3) {
        std::string hex = UrlDecode(parts[1]);
        int sz = std::clamp(std::atoi(parts[2].c_str()), 24, 512);
        out_svg = TakeOwnedRustStr(pulso_generate_party_logo_svg(hex.c_str(), sz));
        out_size = sz;
        return !out_svg.empty();
    }

    if (kind == "cat" && parts.size() >= 3) {
        std::string cat = UrlDecode(parts[1]);
        int sz = std::clamp(std::atoi(parts[2].c_str()), 24, 256);
        out_svg = TakeOwnedRustStr(pulso_generate_category_icon_svg(cat.c_str(), sz));
        out_size = sz;
        return !out_svg.empty();
    }

    if ((kind == "mini" || kind == "portrait") && parts.size() >= 6) {
        int64_t seed = std::atoll(parts[1].c_str());
        std::string gender = UrlDecode(parts[2]);
        int64_t age = std::atoll(parts[3].c_str());
        std::string hex = UrlDecode(parts[4]);
        int sz = std::clamp(std::atoi(parts[5].c_str()), 24, 512);
        if (kind == "mini") {
            out_svg = TakeOwnedRustStr(pulso_generate_mini_person_svg(seed, gender.c_str(), age, hex.c_str(), sz));
        } else {
            out_svg = TakeOwnedRustStr(pulso_generate_portrait_svg(seed, gender.c_str(), age, hex.c_str(), sz));
        }
        out_size = sz;
        return !out_svg.empty();
    }

    return false;
}

Rml::CompiledGeometryHandle RmlRenderGLES3::CompileGeometry(
    Rml::Span<const Rml::Vertex> vertices,
    Rml::Span<const int> indices
) {
    if (vertices.empty() || indices.empty()) return 0;

    auto* geo = new CompiledGeoGLES3();
    geo->index_count = static_cast<GLsizei>(indices.size());

    glGenVertexArrays(1, &geo->vao);
    glGenBuffers(1, &geo->vbo);
    glGenBuffers(1, &geo->ibo);

    glBindVertexArray(geo->vao);

    glBindBuffer(GL_ARRAY_BUFFER, geo->vbo);
    glBufferData(
        GL_ARRAY_BUFFER,
        static_cast<GLsizeiptr>(vertices.size() * sizeof(Rml::Vertex)),
        vertices.data(),
        GL_STATIC_DRAW
    );

    glBindBuffer(GL_ELEMENT_ARRAY_BUFFER, geo->ibo);
    glBufferData(
        GL_ELEMENT_ARRAY_BUFFER,
        static_cast<GLsizeiptr>(indices.size() * sizeof(int)),
        indices.data(),
        GL_STATIC_DRAW
    );

    glEnableVertexAttribArray(0);
    glVertexAttribPointer(0, 2, GL_FLOAT, GL_FALSE, sizeof(Rml::Vertex), reinterpret_cast<const void*>(offsetof(Rml::Vertex, position)));

    glEnableVertexAttribArray(1);
    glVertexAttribPointer(1, 4, GL_UNSIGNED_BYTE, GL_TRUE, sizeof(Rml::Vertex), reinterpret_cast<const void*>(offsetof(Rml::Vertex, colour)));

    glEnableVertexAttribArray(2);
    glVertexAttribPointer(2, 2, GL_FLOAT, GL_FALSE, sizeof(Rml::Vertex), reinterpret_cast<const void*>(offsetof(Rml::Vertex, tex_coord)));

    glBindVertexArray(0);
    return reinterpret_cast<Rml::CompiledGeometryHandle>(geo);
}

void RmlRenderGLES3::RenderGeometry(
    Rml::CompiledGeometryHandle geometry,
    Rml::Vector2f translation,
    Rml::TextureHandle texture
) {
    auto* geo = reinterpret_cast<CompiledGeoGLES3*>(geometry);
    if (!geo || geo->index_count <= 0) return;

    const Rml::Matrix4f mvp = m_has_transform ? (m_projection * m_transform) : m_projection;

    if (texture != 0) {
        glUseProgram(m_program_tex);
        glUniformMatrix4fv(m_tex_u_transform, 1, GL_FALSE, mvp.data());
        glUniform2f(m_tex_u_translate, translation.x, translation.y);
        glActiveTexture(GL_TEXTURE0);
        glBindTexture(GL_TEXTURE_2D, static_cast<GLuint>(texture));
        glUniform1i(m_tex_u_sampler, 0);
    } else {
        glUseProgram(m_program_col);
        glUniformMatrix4fv(m_col_u_transform, 1, GL_FALSE, mvp.data());
        glUniform2f(m_col_u_translate, translation.x, translation.y);
    }

    glBindVertexArray(geo->vao);
    glDrawElements(GL_TRIANGLES, geo->index_count, GL_UNSIGNED_INT, nullptr);
    glBindVertexArray(0);
}

void RmlRenderGLES3::ReleaseGeometry(Rml::CompiledGeometryHandle geometry) {
    auto* geo = reinterpret_cast<CompiledGeoGLES3*>(geometry);
    if (!geo) return;
    if (geo->vao) glDeleteVertexArrays(1, &geo->vao);
    if (geo->vbo) glDeleteBuffers(1, &geo->vbo);
    if (geo->ibo) glDeleteBuffers(1, &geo->ibo);
    delete geo;
}

Rml::TextureHandle RmlRenderGLES3::LoadTexture(
    Rml::Vector2i& texture_dimensions,
    const Rml::String& source
) {
    std::string svg_xml;
    int req_size = 0;
    if (!BuildSvgFromUri(source, svg_xml, req_size)) {
        return 0;
    }

    auto doc = lunasvg::Document::loadFromData(svg_xml.data(), svg_xml.size());
    if (!doc) {
        LOGE("LunaSVG no pudo parsear URI: %s", source.c_str());
        return 0;
    }

    int target_w = req_size > 0 ? req_size : std::max(1, static_cast<int>(std::ceil(doc->width())));
    int target_h = req_size > 0 ? req_size : std::max(1, static_cast<int>(std::ceil(doc->height())));
    target_w = std::clamp(target_w, 16, 1024);
    target_h = std::clamp(target_h, 16, 1024);

    auto bitmap = doc->renderToBitmap(target_w, target_h);
    if (!bitmap.valid()) {
        LOGE("LunaSVG no pudo rasterizar URI: %s", source.c_str());
        return 0;
    }

    bitmap.convertToRGBA();
    texture_dimensions.x = bitmap.width();
    texture_dimensions.y = bitmap.height();

    GLuint tex = 0;
    glGenTextures(1, &tex);
    glBindTexture(GL_TEXTURE_2D, tex);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
    glTexImage2D(
        GL_TEXTURE_2D,
        0,
        GL_RGBA,
        texture_dimensions.x,
        texture_dimensions.y,
        0,
        GL_RGBA,
        GL_UNSIGNED_BYTE,
        bitmap.data()
    );
    glBindTexture(GL_TEXTURE_2D, 0);
    return static_cast<Rml::TextureHandle>(tex);
}

Rml::TextureHandle RmlRenderGLES3::GenerateTexture(
    Rml::Span<const Rml::byte> source,
    Rml::Vector2i source_dimensions
) {
    if (source.empty() || source_dimensions.x <= 0 || source_dimensions.y <= 0) return 0;

    GLuint tex = 0;
    glGenTextures(1, &tex);
    glBindTexture(GL_TEXTURE_2D, tex);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MIN_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_MAG_FILTER, GL_LINEAR);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_S, GL_CLAMP_TO_EDGE);
    glTexParameteri(GL_TEXTURE_2D, GL_TEXTURE_WRAP_T, GL_CLAMP_TO_EDGE);
    glPixelStorei(GL_UNPACK_ALIGNMENT, 1);
    glTexImage2D(
        GL_TEXTURE_2D,
        0,
        GL_RGBA,
        source_dimensions.x,
        source_dimensions.y,
        0,
        GL_RGBA,
        GL_UNSIGNED_BYTE,
        source.data()
    );
    glBindTexture(GL_TEXTURE_2D, 0);
    return static_cast<Rml::TextureHandle>(tex);
}

void RmlRenderGLES3::ReleaseTexture(Rml::TextureHandle texture) {
    if (texture == 0) return;
    GLuint tex = static_cast<GLuint>(texture);
    glDeleteTextures(1, &tex);
}

void RmlRenderGLES3::EnableScissorRegion(bool enable) {
    m_scissor_enabled = enable;
    if (enable) {
        glEnable(GL_SCISSOR_TEST);
    } else {
        glDisable(GL_SCISSOR_TEST);
    }
}

void RmlRenderGLES3::SetScissorRegion(Rml::Rectanglei region) {
    m_scissor_region = region;
    int x = region.Left();
    int y = m_height - region.Bottom();
    int w = std::max(0, region.Width());
    int h = std::max(0, region.Height());
    glScissor(x, y, w, h);
}

void RmlRenderGLES3::SetTransform(const Rml::Matrix4f* transform) {
    if (transform) {
        m_transform = *transform;
        m_has_transform = true;
    } else {
        m_transform = Rml::Matrix4f::Identity();
        m_has_transform = false;
    }
}
