#ifndef VULKAN_CONTEXT_H
#define VULKAN_CONTEXT_H

/*
 * Contexto Vulkan 1.1 nativo para Android con soporte de **Khronos Vulkan Validation Layers**.
 *
 * Propósito y lógica:
 * - Crea la instancia Vulkan 1.1 (`VkInstance`), verifica soporte en tiempo de ejecución
 *   (`vkEnumerateInstanceVersion`) y activa `VK_LAYER_KHRONOS_validation` + `VK_EXT_debug_utils`
 *   cuando el dispositivo es Android 8.0+ (API 26+) y la librería está disponible.
 * - Redirige todos los errores/advertencias de Khronos directamente a `LogManager`.
 * - Administra `VkSurfaceKHR`, `VkPhysicalDevice`, `VkDevice`, `VkSwapchainKHR`, profundidad,
 *   `VkRenderPass`, framebuffers y sincronización (2 fotogramas en vuelo).
 * - Comparte `VkInstance`, `VkPhysicalDevice`, `VkDevice`, `VkRenderPass` y `VkCommandBuffer`
 *   con `RmlRenderVK11` (C++) y `GlbMapVulkanRenderer` (Rust `ash 0.38`) en un solo render pass.
 */

#define VK_USE_PLATFORM_ANDROID_KHR
#include <vulkan/vulkan.h>
#include <android/native_window.h>

#include <cstdint>
#include <string>
#include <vector>

class VulkanContext {
public:
    VulkanContext() = default;
    ~VulkanContext();

    void SetCacheDir(const std::string& cache_dir);
    bool Init(ANativeWindow* window, bool enable_validation, std::string& out_error);
    void Destroy();
    bool RecreateSwapchain(int width, int height, std::string& out_error);
    void SavePipelineCache();

    // Ciclo de cuadro
    bool BeginFrame(VkCommandBuffer& out_cmd, uint32_t& out_image_index, bool& out_need_resize);
    bool EndFrame(uint32_t image_index, bool& out_need_resize);
    void WaitIdle() const;

    // Helpers de memoria/comandos compartidos con RmlRenderVK11
    uint32_t FindMemoryType(uint32_t type_filter, VkMemoryPropertyFlags props) const;
    VkCommandBuffer BeginSingleTimeCommands() const;
    void EndSingleTimeCommands(VkCommandBuffer cmd) const;

    // Consultas de estado y handles raw para Rust (`ash 0.38`)
    bool IsReady() const { return m_ready; }
    bool IsValidationActive() const { return m_validation_active; }
    const std::string& GetGpuName() const { return m_gpu_name; }
    VkInstance GetInstance() const { return m_instance; }
    VkPhysicalDevice GetPhysicalDevice() const { return m_phys_device; }
    VkDevice GetDevice() const { return m_device; }
    VkQueue GetGraphicsQueue() const { return m_graphics_queue; }
    uint32_t GetGraphicsFamily() const { return m_graphics_family; }
    VkRenderPass GetRenderPass() const { return m_render_pass; }
    VkPipelineCache GetPipelineCache() const { return m_pipeline_cache; }
    VkExtent2D GetExtent() const { return m_extent; }
    VkFormat GetColorFormat() const { return m_color_format; }
    VkFormat GetDepthFormat() const { return m_depth_format; }
    PFN_vkGetInstanceProcAddr GetInstanceProcAddrFn() const { return vkGetInstanceProcAddr; }

private:
    bool CreateInstance(bool enable_validation, std::string& out_error);
    bool PickPhysicalDeviceAndCreateDevice(std::string& out_error);
    void LoadOrCreatePipelineCache();
    bool CreateSwapchainResources(int req_w, int req_h, std::string& out_error);
    void DestroySwapchainResources();
    VkFormat ChooseDepthFormat() const;

    static constexpr int kMaxFramesInFlight = 2;

    bool m_ready = false;
    bool m_validation_active = false;
    std::string m_gpu_name;

    ANativeWindow* m_window = nullptr;
    VkInstance m_instance = VK_NULL_HANDLE;
    VkDebugUtilsMessengerEXT m_debug_messenger = VK_NULL_HANDLE;
    VkSurfaceKHR m_surface = VK_NULL_HANDLE;
    VkPhysicalDevice m_phys_device = VK_NULL_HANDLE;
    VkDevice m_device = VK_NULL_HANDLE;
    VkQueue m_graphics_queue = VK_NULL_HANDLE;
    uint32_t m_graphics_family = 0;

    VkSwapchainKHR m_swapchain = VK_NULL_HANDLE;
    VkFormat m_color_format = VK_FORMAT_B8G8R8A8_UNORM;
    VkFormat m_depth_format = VK_FORMAT_D24_UNORM_S8_UINT;
    VkExtent2D m_extent { 1280, 720 };
    std::vector<VkImage> m_swapchain_images;
    std::vector<VkImageView> m_swapchain_views;

    VkImage m_depth_image = VK_NULL_HANDLE;
    VkDeviceMemory m_depth_memory = VK_NULL_HANDLE;
    VkImageView m_depth_view = VK_NULL_HANDLE;

    VkRenderPass m_render_pass = VK_NULL_HANDLE;
    std::vector<VkFramebuffer> m_framebuffers;

    VkCommandPool m_cmd_pool = VK_NULL_HANDLE;
    std::vector<VkCommandBuffer> m_cmd_buffers;

    std::vector<VkSemaphore> m_image_available;
    std::vector<VkSemaphore> m_render_finished;
    std::vector<VkFence> m_in_flight;
    int m_current_frame = 0;

    std::string m_cache_dir;
    VkPipelineCache m_pipeline_cache = VK_NULL_HANDLE;
    uint32_t m_gpu_vendor_id = 0;
    uint32_t m_gpu_device_id = 0;
    uint8_t m_pipeline_cache_uuid[VK_UUID_SIZE] {};
    uint64_t m_last_saved_cache_hash = 0;
    size_t m_last_saved_cache_size = 0;
};

#endif // VULKAN_CONTEXT_H
