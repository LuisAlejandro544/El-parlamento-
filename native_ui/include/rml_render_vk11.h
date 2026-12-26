#ifndef RML_RENDER_VK11_H
#define RML_RENDER_VK11_H

/*
 * Backend Vulkan 1.1 para RmlUi 6.2 con rasterización SVG vía LunaSVG.
 *
 * Propósito y lógica:
 * - Implementa `Rml::RenderInterface` (RmlUi 6.2) grabando draw calls directamente sobre el
 *   `VkCommandBuffer` abierto por `VulkanContext`, compartiendo el mismo render pass que el
 *   mapa 3D `.glb` en Rust (`ash 0.38`).
 * - Soporta los mismos URIs `svg://logo/`, `svg://mini/`, `svg://portrait/` y `svg://custom/`
 *   con mezcla premultiplicada (`VK_BLEND_FACTOR_ONE`, `VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA`).
 */

#include "vulkan_context.h"

#include <RmlUi/Core/RenderInterface.h>
#include <string>
#include <unordered_map>

class RmlRenderVK11 : public Rml::RenderInterface {
public:
    RmlRenderVK11();
    ~RmlRenderVK11() override;

    bool Init(VulkanContext* vk_ctx, std::string& out_error);
    void Destroy();
    void SetViewport(int width, int height);
    void BeginFrame(VkCommandBuffer cmd);
    void EndFrame();

    void RegisterCustomSvg(const std::string& key, const std::string& svg_xml);

    // Rml::RenderInterface (RmlUi 6.2)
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
    struct VkBufferPair {
        VkBuffer buffer = VK_NULL_HANDLE;
        VkDeviceMemory memory = VK_NULL_HANDLE;
    };

    bool CreateHostBuffer(const void* data, size_t size, VkBufferUsageFlags usage, VkBufferPair& out);
    VkShaderModule CreateShaderModule(const uint8_t* code, size_t len);
    bool BuildSvgFromUri(const std::string& uri, std::string& out_svg, int& out_size);
    static std::string UrlDecode(const std::string& encoded);
    void UpdateProjection();

    VulkanContext* m_vk = nullptr;
    VkCommandBuffer m_cmd = VK_NULL_HANDLE;
    int m_width = 1280;
    int m_height = 720;

    VkDescriptorSetLayout m_desc_layout = VK_NULL_HANDLE;
    VkDescriptorPool m_desc_pool = VK_NULL_HANDLE;
    VkSampler m_sampler = VK_NULL_HANDLE;
    VkPipelineLayout m_layout_tex = VK_NULL_HANDLE;
    VkPipelineLayout m_layout_col = VK_NULL_HANDLE;
    VkPipeline m_pipe_tex = VK_NULL_HANDLE;
    VkPipeline m_pipe_col = VK_NULL_HANDLE;

    Rml::Matrix4f m_projection;
    Rml::Matrix4f m_transform;
    bool m_has_transform = false;
    bool m_scissor_enabled = false;
    Rml::Rectanglei m_scissor_region;

    std::unordered_map<std::string, std::string> m_custom_svgs;
};

#endif // RML_RENDER_VK11_H
