/*
 * Implementación del renderizador Vulkan 1.1 para RmlUi 6.2 con LunaSVG y push constants de 72 B.
 *
 * Propósito y lógica:
 * - Usa los SPIR-V incrustados generados en build-time por `glslc` (NDK).
 * - Respeta las reglas de sincronización de Khronos Vulkan Validation Layers al liberar
 *   geometrías o texturas (`vkDeviceWaitIdle` seguro antes de destruir recursos).
 */

#include "rml_render_vk11.h"
#include "log_manager.h"
#include "pulso_ffi.h"
#include "generated_spv.h"

#include <lunasvg.h>

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdlib>
#include <cstring>
#include <vector>

namespace {

struct VkCompiledGeo {
    VkBuffer vbo = VK_NULL_HANDLE;
    VkDeviceMemory vbo_mem = VK_NULL_HANDLE;
    VkBuffer ibo = VK_NULL_HANDLE;
    VkDeviceMemory ibo_mem = VK_NULL_HANDLE;
    uint32_t index_count = 0;
};

struct VkTextureObj {
    VkImage image = VK_NULL_HANDLE;
    VkDeviceMemory memory = VK_NULL_HANDLE;
    VkImageView view = VK_NULL_HANDLE;
    VkDescriptorSet desc_set = VK_NULL_HANDLE;
};

struct UiPushConstants {
    float transform[16];
    float translate[2];
};

std::vector<std::string> SplitSlashVk(const std::string& s) {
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

std::string TakeRustStrVk(char* ptr) {
    if (!ptr) return {};
    std::string out(ptr);
    pulso_free_string(ptr);
    return out;
}

void TransitionImageLayout(
    VkCommandBuffer cmd,
    VkImage image,
    VkImageLayout old_layout,
    VkImageLayout new_layout
) {
    VkImageMemoryBarrier barrier {};
    barrier.sType = VK_STRUCTURE_TYPE_IMAGE_MEMORY_BARRIER;
    barrier.oldLayout = old_layout;
    barrier.newLayout = new_layout;
    barrier.srcQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED;
    barrier.dstQueueFamilyIndex = VK_QUEUE_FAMILY_IGNORED;
    barrier.image = image;
    barrier.subresourceRange.aspectMask = VK_IMAGE_ASPECT_COLOR_BIT;
    barrier.subresourceRange.levelCount = 1;
    barrier.subresourceRange.layerCount = 1;

    VkPipelineStageFlags src_stage = VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT;
    VkPipelineStageFlags dst_stage = VK_PIPELINE_STAGE_TRANSFER_BIT;

    if (old_layout == VK_IMAGE_LAYOUT_UNDEFINED && new_layout == VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL) {
        barrier.srcAccessMask = 0;
        barrier.dstAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT;
    } else {
        barrier.srcAccessMask = VK_ACCESS_TRANSFER_WRITE_BIT;
        barrier.dstAccessMask = VK_ACCESS_SHADER_READ_BIT;
        src_stage = VK_PIPELINE_STAGE_TRANSFER_BIT;
        dst_stage = VK_PIPELINE_STAGE_FRAGMENT_SHADER_BIT;
    }

    vkCmdPipelineBarrier(cmd, src_stage, dst_stage, 0, 0, nullptr, 0, nullptr, 1, &barrier);
}

} // namespace

RmlRenderVK11::RmlRenderVK11()
    : m_projection(Rml::Matrix4f::Identity()), m_transform(Rml::Matrix4f::Identity()) {}

RmlRenderVK11::~RmlRenderVK11() {
    Destroy();
}

VkShaderModule RmlRenderVK11::CreateShaderModule(const uint8_t* code, size_t len) {
    VkShaderModuleCreateInfo ci {};
    ci.sType = VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO;
    ci.codeSize = len;
    ci.pCode = reinterpret_cast<const uint32_t*>(code);
    VkShaderModule mod = VK_NULL_HANDLE;
    vkCreateShaderModule(m_vk->GetDevice(), &ci, nullptr, &mod);
    return mod;
}

bool RmlRenderVK11::Init(VulkanContext* vk_ctx, std::string& out_error) {
    Destroy();
    m_vk = vk_ctx;
    if (!m_vk || !m_vk->IsReady()) {
        out_error = "VulkanContext no está listo para inicializar RmlRenderVK11.";
        return false;
    }
    VkDevice dev = m_vk->GetDevice();

    // Sampler y descriptor pool (hasta 512 texturas/retratos/atlas activos)
    VkSamplerCreateInfo sci {};
    sci.sType = VK_STRUCTURE_TYPE_SAMPLER_CREATE_INFO;
    sci.magFilter = VK_FILTER_LINEAR;
    sci.minFilter = VK_FILTER_LINEAR;
    sci.addressModeU = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;
    sci.addressModeV = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;
    sci.addressModeW = VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE;
    if (vkCreateSampler(dev, &sci, nullptr, &m_sampler) != VK_SUCCESS) {
        out_error = "No se pudo crear VkSampler para RmlUi Vulkan.";
        return false;
    }

    VkDescriptorSetLayoutBinding bind {};
    bind.binding = 0;
    bind.descriptorType = VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER;
    bind.descriptorCount = 1;
    bind.stageFlags = VK_SHADER_STAGE_FRAGMENT_BIT;
    VkDescriptorSetLayoutCreateInfo dslci {};
    dslci.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO;
    dslci.bindingCount = 1;
    dslci.pBindings = &bind;
    if (vkCreateDescriptorSetLayout(dev, &dslci, nullptr, &m_desc_layout) != VK_SUCCESS) {
        out_error = "No se pudo crear VkDescriptorSetLayout para RmlUi Vulkan.";
        return false;
    }

    VkDescriptorPoolSize pool_size { VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER, 512 };
    VkDescriptorPoolCreateInfo dpci {};
    dpci.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO;
    dpci.flags = VK_DESCRIPTOR_POOL_CREATE_FREE_DESCRIPTOR_SET_BIT;
    dpci.maxSets = 512;
    dpci.poolSizeCount = 1;
    dpci.pPoolSizes = &pool_size;
    if (vkCreateDescriptorPool(dev, &dpci, nullptr, &m_desc_pool) != VK_SUCCESS) {
        out_error = "No se pudo crear VkDescriptorPool para RmlUi Vulkan.";
        return false;
    }

    VkPushConstantRange pc_range { VK_SHADER_STAGE_VERTEX_BIT, 0, sizeof(UiPushConstants) };
    VkPipelineLayoutCreateInfo plci_tex {};
    plci_tex.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO;
    plci_tex.setLayoutCount = 1;
    plci_tex.pSetLayouts = &m_desc_layout;
    plci_tex.pushConstantRangeCount = 1;
    plci_tex.pPushConstantRanges = &pc_range;
    if (vkCreatePipelineLayout(dev, &plci_tex, nullptr, &m_layout_tex) != VK_SUCCESS) {
        out_error = "No se pudo crear pipeline layout texturizado RmlUi Vulkan.";
        return false;
    }

    VkPipelineLayoutCreateInfo plci_col {};
    plci_col.sType = VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO;
    plci_col.pushConstantRangeCount = 1;
    plci_col.pPushConstantRanges = &pc_range;
    if (vkCreatePipelineLayout(dev, &plci_col, nullptr, &m_layout_col) != VK_SUCCESS) {
        out_error = "No se pudo crear pipeline layout de color RmlUi Vulkan.";
        return false;
    }

    VkShaderModule vs = CreateShaderModule(kSpvRmlUiVert, kSpvRmlUiVertSize);
    VkShaderModule fs_tex = CreateShaderModule(kSpvRmlUiTexFrag, kSpvRmlUiTexFragSize);
    VkShaderModule fs_col = CreateShaderModule(kSpvRmlUiColFrag, kSpvRmlUiColFragSize);
    if (!vs || !fs_tex || !fs_col) {
        if (vs) vkDestroyShaderModule(dev, vs, nullptr);
        if (fs_tex) vkDestroyShaderModule(dev, fs_tex, nullptr);
        if (fs_col) vkDestroyShaderModule(dev, fs_col, nullptr);
        out_error = "Fallo creando shader modules SPIR-V para RmlUi Vulkan 1.1.";
        return false;
    }

    VkVertexInputBindingDescription v_bind { 0, sizeof(Rml::Vertex), VK_VERTEX_INPUT_RATE_VERTEX };
    VkVertexInputAttributeDescription v_attr[3] = {
        { 0, 0, VK_FORMAT_R32G32_SFLOAT, static_cast<uint32_t>(offsetof(Rml::Vertex, position)) },
        { 1, 0, VK_FORMAT_R8G8B8A8_UNORM, static_cast<uint32_t>(offsetof(Rml::Vertex, colour)) },
        { 2, 0, VK_FORMAT_R32G32_SFLOAT, static_cast<uint32_t>(offsetof(Rml::Vertex, tex_coord)) },
    };
    VkPipelineVertexInputStateCreateInfo vi {};
    vi.sType = VK_STRUCTURE_TYPE_PIPELINE_VERTEX_INPUT_STATE_CREATE_INFO;
    vi.vertexBindingDescriptionCount = 1;
    vi.pVertexBindingDescriptions = &v_bind;
    vi.vertexAttributeDescriptionCount = 3;
    vi.pVertexAttributeDescriptions = v_attr;

    VkPipelineInputAssemblyStateCreateInfo ia {};
    ia.sType = VK_STRUCTURE_TYPE_PIPELINE_INPUT_ASSEMBLY_STATE_CREATE_INFO;
    ia.topology = VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST;

    VkPipelineViewportStateCreateInfo vp {};
    vp.sType = VK_STRUCTURE_TYPE_PIPELINE_VIEWPORT_STATE_CREATE_INFO;
    vp.viewportCount = 1;
    vp.scissorCount = 1;

    VkPipelineRasterizationStateCreateInfo rs {};
    rs.sType = VK_STRUCTURE_TYPE_PIPELINE_RASTERIZATION_STATE_CREATE_INFO;
    rs.polygonMode = VK_POLYGON_MODE_FILL;
    rs.cullMode = VK_CULL_MODE_NONE;
    rs.frontFace = VK_FRONT_FACE_COUNTER_CLOCKWISE;
    rs.lineWidth = 1.0f;

    VkPipelineMultisampleStateCreateInfo ms {};
    ms.sType = VK_STRUCTURE_TYPE_PIPELINE_MULTISAMPLE_STATE_CREATE_INFO;
    ms.rasterizationSamples = VK_SAMPLE_COUNT_1_BIT;

    VkPipelineDepthStencilStateCreateInfo ds {};
    ds.sType = VK_STRUCTURE_TYPE_PIPELINE_DEPTH_STENCIL_STATE_CREATE_INFO;
    ds.depthTestEnable = VK_FALSE;
    ds.depthWriteEnable = VK_FALSE;

    VkPipelineColorBlendAttachmentState blend {};
    blend.blendEnable = VK_TRUE;
    blend.srcColorBlendFactor = VK_BLEND_FACTOR_ONE;
    blend.dstColorBlendFactor = VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA;
    blend.colorBlendOp = VK_BLEND_OP_ADD;
    blend.srcAlphaBlendFactor = VK_BLEND_FACTOR_ONE;
    blend.dstAlphaBlendFactor = VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA;
    blend.alphaBlendOp = VK_BLEND_OP_ADD;
    blend.colorWriteMask = VK_COLOR_COMPONENT_R_BIT | VK_COLOR_COMPONENT_G_BIT |
                           VK_COLOR_COMPONENT_B_BIT | VK_COLOR_COMPONENT_A_BIT;

    VkPipelineColorBlendStateCreateInfo cb {};
    cb.sType = VK_STRUCTURE_TYPE_PIPELINE_COLOR_BLEND_STATE_CREATE_INFO;
    cb.attachmentCount = 1;
    cb.pAttachments = &blend;

    VkDynamicState dyn_states[2] = { VK_DYNAMIC_STATE_VIEWPORT, VK_DYNAMIC_STATE_SCISSOR };
    VkPipelineDynamicStateCreateInfo dyn {};
    dyn.sType = VK_STRUCTURE_TYPE_PIPELINE_DYNAMIC_STATE_CREATE_INFO;
    dyn.dynamicStateCount = 2;
    dyn.pDynamicStates = dyn_states;

    VkPipelineShaderStageCreateInfo stages_tex[2] {};
    stages_tex[0].sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO;
    stages_tex[0].stage = VK_SHADER_STAGE_VERTEX_BIT;
    stages_tex[0].module = vs;
    stages_tex[0].pName = "main";
    stages_tex[1].sType = VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO;
    stages_tex[1].stage = VK_SHADER_STAGE_FRAGMENT_BIT;
    stages_tex[1].module = fs_tex;
    stages_tex[1].pName = "main";

    VkGraphicsPipelineCreateInfo gpci {};
    gpci.sType = VK_STRUCTURE_TYPE_GRAPHICS_PIPELINE_CREATE_INFO;
    gpci.stageCount = 2;
    gpci.pStages = stages_tex;
    gpci.pVertexInputState = &vi;
    gpci.pInputAssemblyState = &ia;
    gpci.pViewportState = &vp;
    gpci.pRasterizationState = &rs;
    gpci.pMultisampleState = &ms;
    gpci.pDepthStencilState = &ds;
    gpci.pColorBlendState = &cb;
    gpci.pDynamicState = &dyn;
    gpci.layout = m_layout_tex;
    gpci.renderPass = m_vk->GetRenderPass();
    gpci.subpass = 0;

    VkPipelineCache pipe_cache = m_vk->GetPipelineCache();
    VkResult res_tex = vkCreateGraphicsPipelines(dev, pipe_cache, 1, &gpci, nullptr, &m_pipe_tex);

    VkPipelineShaderStageCreateInfo stages_col[2] = { stages_tex[0], stages_tex[1] };
    stages_col[1].module = fs_col;
    gpci.pStages = stages_col;
    gpci.layout = m_layout_col;
    VkResult res_col = vkCreateGraphicsPipelines(dev, pipe_cache, 1, &gpci, nullptr, &m_pipe_col);

    vkDestroyShaderModule(dev, vs, nullptr);
    vkDestroyShaderModule(dev, fs_tex, nullptr);
    vkDestroyShaderModule(dev, fs_col, nullptr);

    if (res_tex != VK_SUCCESS || res_col != VK_SUCCESS) {
        out_error = "No se pudieron compilar los pipelines gráficos RmlUi Vulkan 1.1.";
        return false;
    }

    SetViewport(static_cast<int>(m_vk->GetExtent().width), static_cast<int>(m_vk->GetExtent().height));
    LogManager::Instance().Log(LogLevel::Vulkan, "RmlVK11", "Backend RmlUi 6.2 Vulkan 1.1 listo.");
    return true;
}

void RmlRenderVK11::Destroy() {
    if (!m_vk || !m_vk->GetDevice()) return;
    VkDevice dev = m_vk->GetDevice();
    vkDeviceWaitIdle(dev);
    if (m_pipe_tex) { vkDestroyPipeline(dev, m_pipe_tex, nullptr); m_pipe_tex = VK_NULL_HANDLE; }
    if (m_pipe_col) { vkDestroyPipeline(dev, m_pipe_col, nullptr); m_pipe_col = VK_NULL_HANDLE; }
    if (m_layout_tex) { vkDestroyPipelineLayout(dev, m_layout_tex, nullptr); m_layout_tex = VK_NULL_HANDLE; }
    if (m_layout_col) { vkDestroyPipelineLayout(dev, m_layout_col, nullptr); m_layout_col = VK_NULL_HANDLE; }
    if (m_desc_pool) { vkDestroyDescriptorPool(dev, m_desc_pool, nullptr); m_desc_pool = VK_NULL_HANDLE; }
    if (m_desc_layout) { vkDestroyDescriptorSetLayout(dev, m_desc_layout, nullptr); m_desc_layout = VK_NULL_HANDLE; }
    if (m_sampler) { vkDestroySampler(dev, m_sampler, nullptr); m_sampler = VK_NULL_HANDLE; }
    m_vk = nullptr;
}

void RmlRenderVK11::SetViewport(int width, int height) {
    m_width = std::max(1, width);
    m_height = std::max(1, height);
    UpdateProjection();
}

void RmlRenderVK11::UpdateProjection() {
    // Mapea coordenadas (0..w, 0..h) con origen superior-izquierdo directo al clip space de Vulkan.
    m_projection = Rml::Matrix4f::ProjectOrtho(
        0.0f,
        static_cast<float>(m_width),
        0.0f,
        static_cast<float>(m_height),
        -10000.0f,
        10000.0f
    );
}

void RmlRenderVK11::BeginFrame(VkCommandBuffer cmd) {
    m_cmd = cmd;
    m_scissor_enabled = false;
    m_has_transform = false;
    VkViewport vp { 0.0f, 0.0f, static_cast<float>(m_width), static_cast<float>(m_height), 0.0f, 1.0f };
    VkRect2D sc { { 0, 0 }, { static_cast<uint32_t>(m_width), static_cast<uint32_t>(m_height) } };
    vkCmdSetViewport(m_cmd, 0, 1, &vp);
    vkCmdSetScissor(m_cmd, 0, 1, &sc);
}

void RmlRenderVK11::EndFrame() {
    m_cmd = VK_NULL_HANDLE;
}

void RmlRenderVK11::RegisterCustomSvg(const std::string& key, const std::string& svg_xml) {
    m_custom_svgs[key] = svg_xml;
}

std::string RmlRenderVK11::UrlDecode(const std::string& encoded) {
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

bool RmlRenderVK11::BuildSvgFromUri(const std::string& uri, std::string& out_svg, int& out_size) {
    const std::string prefix = "svg://";
    if (uri.rfind(prefix, 0) != 0) return false;
    std::string rest = uri.substr(prefix.size());
    size_t qpos = rest.find('?');
    if (qpos != std::string::npos) rest = rest.substr(0, qpos);
    auto parts = SplitSlashVk(rest);
    if (parts.empty()) return false;

    const std::string& kind = parts[0];
    if (kind == "custom" && parts.size() >= 2) {
        auto it = m_custom_svgs.find(parts[1]);
        if (it == m_custom_svgs.end()) return false;
        out_svg = it->second;
        out_size = 0;
        return true;
    }
    if (kind == "logo" && parts.size() >= 3) {
        std::string hex = UrlDecode(parts[1]);
        int sz = std::clamp(std::atoi(parts[2].c_str()), 24, 512);
        out_svg = TakeRustStrVk(pulso_generate_party_logo_svg(hex.c_str(), sz));
        out_size = sz;
        return !out_svg.empty();
    }
    if (kind == "cat" && parts.size() >= 3) {
        std::string cat = UrlDecode(parts[1]);
        int sz = std::clamp(std::atoi(parts[2].c_str()), 24, 256);
        out_svg = TakeRustStrVk(pulso_generate_category_icon_svg(cat.c_str(), sz));
        out_size = sz;
        return !out_svg.empty();
    }
    if ((kind == "mini" || kind == "portrait") && parts.size() >= 6) {
        int64_t seed = std::atoll(parts[1].c_str());
        std::string gender = UrlDecode(parts[2]);
        int64_t age = std::atoll(parts[3].c_str());
        std::string hex = UrlDecode(parts[4]);
        int sz = std::clamp(std::atoi(parts[5].c_str()), 24, 512);
        out_svg = (kind == "mini")
            ? TakeRustStrVk(pulso_generate_mini_person_svg(seed, gender.c_str(), age, hex.c_str(), sz))
            : TakeRustStrVk(pulso_generate_portrait_svg(seed, gender.c_str(), age, hex.c_str(), sz));
        out_size = sz;
        return !out_svg.empty();
    }
    return false;
}

bool RmlRenderVK11::CreateHostBuffer(const void* data, size_t size, VkBufferUsageFlags usage, VkBufferPair& out) {
    VkDevice dev = m_vk->GetDevice();
    VkBufferCreateInfo bci {};
    bci.sType = VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO;
    bci.size = size;
    bci.usage = usage;
    bci.sharingMode = VK_SHARING_MODE_EXCLUSIVE;
    if (vkCreateBuffer(dev, &bci, nullptr, &out.buffer) != VK_SUCCESS) return false;

    VkMemoryRequirements mr {};
    vkGetBufferMemoryRequirements(dev, out.buffer, &mr);
    VkMemoryAllocateInfo mai {};
    mai.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO;
    mai.allocationSize = mr.size;
    mai.memoryTypeIndex = m_vk->FindMemoryType(
        mr.memoryTypeBits,
        VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT
    );
    if (vkAllocateMemory(dev, &mai, nullptr, &out.memory) != VK_SUCCESS) {
        vkDestroyBuffer(dev, out.buffer, nullptr);
        out.buffer = VK_NULL_HANDLE;
        return false;
    }
    vkBindBufferMemory(dev, out.buffer, out.memory, 0);
    if (data && size > 0) {
        void* mapped = nullptr;
        vkMapMemory(dev, out.memory, 0, size, 0, &mapped);
        std::memcpy(mapped, data, size);
        vkUnmapMemory(dev, out.memory);
    }
    return true;
}

Rml::CompiledGeometryHandle RmlRenderVK11::CompileGeometry(
    Rml::Span<const Rml::Vertex> vertices,
    Rml::Span<const int> indices
) {
    if (!m_vk || vertices.empty() || indices.empty()) return 0;
    auto* geo = new VkCompiledGeo();
    geo->index_count = static_cast<uint32_t>(indices.size());

    VkBufferPair vb, ib;
    if (!CreateHostBuffer(vertices.data(), vertices.size() * sizeof(Rml::Vertex), VK_BUFFER_USAGE_VERTEX_BUFFER_BIT, vb) ||
        !CreateHostBuffer(indices.data(), indices.size() * sizeof(int), VK_BUFFER_USAGE_INDEX_BUFFER_BIT, ib)) {
        if (vb.buffer) vkDestroyBuffer(m_vk->GetDevice(), vb.buffer, nullptr);
        if (vb.memory) vkFreeMemory(m_vk->GetDevice(), vb.memory, nullptr);
        delete geo;
        return 0;
    }
    geo->vbo = vb.buffer;
    geo->vbo_mem = vb.memory;
    geo->ibo = ib.buffer;
    geo->ibo_mem = ib.memory;
    return reinterpret_cast<Rml::CompiledGeometryHandle>(geo);
}

void RmlRenderVK11::RenderGeometry(
    Rml::CompiledGeometryHandle geometry,
    Rml::Vector2f translation,
    Rml::TextureHandle texture
) {
    if (!m_cmd || !geometry) return;
    auto* geo = reinterpret_cast<VkCompiledGeo*>(geometry);
    const Rml::Matrix4f mvp = m_has_transform ? (m_projection * m_transform) : m_projection;

    UiPushConstants pc {};
    std::memcpy(pc.transform, mvp.data(), sizeof(pc.transform));
    pc.translate[0] = translation.x;
    pc.translate[1] = translation.y;

    if (texture != 0) {
        auto* tex = reinterpret_cast<VkTextureObj*>(texture);
        vkCmdBindPipeline(m_cmd, VK_PIPELINE_BIND_POINT_GRAPHICS, m_pipe_tex);
        vkCmdPushConstants(m_cmd, m_layout_tex, VK_SHADER_STAGE_VERTEX_BIT, 0, sizeof(pc), &pc);
        vkCmdBindDescriptorSets(m_cmd, VK_PIPELINE_BIND_POINT_GRAPHICS, m_layout_tex, 0, 1, &tex->desc_set, 0, nullptr);
    } else {
        vkCmdBindPipeline(m_cmd, VK_PIPELINE_BIND_POINT_GRAPHICS, m_pipe_col);
        vkCmdPushConstants(m_cmd, m_layout_col, VK_SHADER_STAGE_VERTEX_BIT, 0, sizeof(pc), &pc);
    }

    VkDeviceSize offset = 0;
    vkCmdBindVertexBuffers(m_cmd, 0, 1, &geo->vbo, &offset);
    vkCmdBindIndexBuffer(m_cmd, geo->ibo, 0, VK_INDEX_TYPE_UINT32);
    vkCmdDrawIndexed(m_cmd, geo->index_count, 1, 0, 0, 0);
}

void RmlRenderVK11::ReleaseGeometry(Rml::CompiledGeometryHandle geometry) {
    auto* geo = reinterpret_cast<VkCompiledGeo*>(geometry);
    if (!geo) return;
    if (m_vk && m_vk->GetDevice()) {
        vkDeviceWaitIdle(m_vk->GetDevice());
        if (geo->vbo) vkDestroyBuffer(m_vk->GetDevice(), geo->vbo, nullptr);
        if (geo->vbo_mem) vkFreeMemory(m_vk->GetDevice(), geo->vbo_mem, nullptr);
        if (geo->ibo) vkDestroyBuffer(m_vk->GetDevice(), geo->ibo, nullptr);
        if (geo->ibo_mem) vkFreeMemory(m_vk->GetDevice(), geo->ibo_mem, nullptr);
    }
    delete geo;
}

Rml::TextureHandle RmlRenderVK11::LoadTexture(
    Rml::Vector2i& texture_dimensions,
    const Rml::String& source
) {
    std::string svg_xml;
    int req_size = 0;
    if (!BuildSvgFromUri(source, svg_xml, req_size)) return 0;

    auto doc = lunasvg::Document::loadFromData(svg_xml.data(), svg_xml.size());
    if (!doc) {
        LogManager::Instance().Log(LogLevel::Warn, "LunaSVG-VK", "No se pudo parsear SVG: " + source);
        return 0;
    }
    int w = std::clamp(req_size > 0 ? req_size : static_cast<int>(std::ceil(doc->width())), 16, 1024);
    int h = std::clamp(req_size > 0 ? req_size : static_cast<int>(std::ceil(doc->height())), 16, 1024);
    auto bitmap = doc->renderToBitmap(w, h);
    if (!bitmap.valid()) return 0;
    bitmap.convertToRGBA();

    texture_dimensions.x = bitmap.width();
    texture_dimensions.y = bitmap.height();
    size_t byte_len = static_cast<size_t>(texture_dimensions.x) * static_cast<size_t>(texture_dimensions.y) * 4;
    return GenerateTexture(Rml::Span<const Rml::byte>(bitmap.data(), byte_len), texture_dimensions);
}

Rml::TextureHandle RmlRenderVK11::GenerateTexture(
    Rml::Span<const Rml::byte> source,
    Rml::Vector2i dims
) {
    if (!m_vk || source.empty() || dims.x <= 0 || dims.y <= 0) return 0;
    VkDevice dev = m_vk->GetDevice();

    VkBufferPair staging;
    if (!CreateHostBuffer(source.data(), source.size(), VK_BUFFER_USAGE_TRANSFER_SRC_BIT, staging)) {
        return 0;
    }

    auto* tex = new VkTextureObj();
    VkImageCreateInfo ici {};
    ici.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO;
    ici.imageType = VK_IMAGE_TYPE_2D;
    ici.format = VK_FORMAT_R8G8B8A8_UNORM;
    ici.extent = { static_cast<uint32_t>(dims.x), static_cast<uint32_t>(dims.y), 1 };
    ici.mipLevels = 1;
    ici.arrayLayers = 1;
    ici.samples = VK_SAMPLE_COUNT_1_BIT;
    ici.tiling = VK_IMAGE_TILING_OPTIMAL;
    ici.usage = VK_IMAGE_USAGE_TRANSFER_DST_BIT | VK_IMAGE_USAGE_SAMPLED_BIT;
    ici.sharingMode = VK_SHARING_MODE_EXCLUSIVE;
    ici.initialLayout = VK_IMAGE_LAYOUT_UNDEFINED;

    if (vkCreateImage(dev, &ici, nullptr, &tex->image) != VK_SUCCESS) {
        vkDestroyBuffer(dev, staging.buffer, nullptr);
        vkFreeMemory(dev, staging.memory, nullptr);
        delete tex;
        return 0;
    }

    VkMemoryRequirements mr {};
    vkGetImageMemoryRequirements(dev, tex->image, &mr);
    VkMemoryAllocateInfo mai {};
    mai.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO;
    mai.allocationSize = mr.size;
    mai.memoryTypeIndex = m_vk->FindMemoryType(mr.memoryTypeBits, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT);
    vkAllocateMemory(dev, &mai, nullptr, &tex->memory);
    vkBindImageMemory(dev, tex->image, tex->memory, 0);

    VkCommandBuffer cmd = m_vk->BeginSingleTimeCommands();
    TransitionImageLayout(cmd, tex->image, VK_IMAGE_LAYOUT_UNDEFINED, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL);
    VkBufferImageCopy region {};
    region.imageSubresource.aspectMask = VK_IMAGE_ASPECT_COLOR_BIT;
    region.imageSubresource.layerCount = 1;
    region.imageExtent = { static_cast<uint32_t>(dims.x), static_cast<uint32_t>(dims.y), 1 };
    vkCmdCopyBufferToImage(cmd, staging.buffer, tex->image, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, 1, &region);
    TransitionImageLayout(cmd, tex->image, VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL);
    m_vk->EndSingleTimeCommands(cmd);

    vkDestroyBuffer(dev, staging.buffer, nullptr);
    vkFreeMemory(dev, staging.memory, nullptr);

    VkImageViewCreateInfo ivci {};
    ivci.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO;
    ivci.image = tex->image;
    ivci.viewType = VK_IMAGE_VIEW_TYPE_2D;
    ivci.format = VK_FORMAT_R8G8B8A8_UNORM;
    ivci.subresourceRange.aspectMask = VK_IMAGE_ASPECT_COLOR_BIT;
    ivci.subresourceRange.levelCount = 1;
    ivci.subresourceRange.layerCount = 1;
    vkCreateImageView(dev, &ivci, nullptr, &tex->view);

    VkDescriptorSetAllocateInfo dsai {};
    dsai.sType = VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO;
    dsai.descriptorPool = m_desc_pool;
    dsai.descriptorSetCount = 1;
    dsai.pSetLayouts = &m_desc_layout;
    if (vkAllocateDescriptorSets(dev, &dsai, &tex->desc_set) != VK_SUCCESS) {
        LogManager::Instance().Log(LogLevel::Warn, "RmlVK11", "Sin descriptor sets disponibles para nueva textura.");
        vkDestroyImageView(dev, tex->view, nullptr);
        vkDestroyImage(dev, tex->image, nullptr);
        vkFreeMemory(dev, tex->memory, nullptr);
        delete tex;
        return 0;
    }

    VkDescriptorImageInfo img_info { m_sampler, tex->view, VK_IMAGE_LAYOUT_SHADER_READ_ONLY_OPTIMAL };
    VkWriteDescriptorSet write {};
    write.sType = VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET;
    write.dstSet = tex->desc_set;
    write.dstBinding = 0;
    write.descriptorType = VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER;
    write.descriptorCount = 1;
    write.pImageInfo = &img_info;
    vkUpdateDescriptorSets(dev, 1, &write, 0, nullptr);

    return reinterpret_cast<Rml::TextureHandle>(tex);
}

void RmlRenderVK11::ReleaseTexture(Rml::TextureHandle texture) {
    auto* tex = reinterpret_cast<VkTextureObj*>(texture);
    if (!tex) return;
    if (m_vk && m_vk->GetDevice()) {
        VkDevice dev = m_vk->GetDevice();
        vkDeviceWaitIdle(dev);
        if (tex->desc_set && m_desc_pool) vkFreeDescriptorSets(dev, m_desc_pool, 1, &tex->desc_set);
        if (tex->view) vkDestroyImageView(dev, tex->view, nullptr);
        if (tex->image) vkDestroyImage(dev, tex->image, nullptr);
        if (tex->memory) vkFreeMemory(dev, tex->memory, nullptr);
    }
    delete tex;
}

void RmlRenderVK11::EnableScissorRegion(bool enable) {
    m_scissor_enabled = enable;
    if (!m_cmd) return;
    if (!enable) {
        VkRect2D sc { { 0, 0 }, { static_cast<uint32_t>(m_width), static_cast<uint32_t>(m_height) } };
        vkCmdSetScissor(m_cmd, 0, 1, &sc);
    }
}

void RmlRenderVK11::SetScissorRegion(Rml::Rectanglei region) {
    m_scissor_region = region;
    if (!m_cmd) return;
    int x = std::max(0, region.Left());
    int y = std::max(0, region.Top());
    int w = std::max(0, std::min(m_width - x, region.Width()));
    int h = std::max(0, std::min(m_height - y, region.Height()));
    VkRect2D sc { { x, y }, { static_cast<uint32_t>(w), static_cast<uint32_t>(h) } };
    vkCmdSetScissor(m_cmd, 0, 1, &sc);
}

void RmlRenderVK11::SetTransform(const Rml::Matrix4f* transform) {
    if (transform) {
        m_transform = *transform;
        m_has_transform = true;
    } else {
        m_transform = Rml::Matrix4f::Identity();
        m_has_transform = false;
    }
}
