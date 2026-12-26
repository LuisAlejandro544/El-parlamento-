/*
 * Implementación de VulkanContext (Vulkan 1.1 + Khronos Validation Layers) para Android.
 *
 * Propósito y lógica:
 * - Valida soporte real de Vulkan 1.1 en el dispositivo antes de inicializar.
 * - Habilita `VK_LAYER_KHRONOS_validation` y `VK_EXT_debug_utils` si están disponibles
 *   en Android 8.0+ (API 26+), enviando cada hallazgo a `LogManager`.
 * - Crea swapchain, buffer de profundidad, render pass y sincronización seguros.
 */

#include "vulkan_context.h"
#include "log_manager.h"

#include <android/api-level.h>
#include <sys/stat.h>

#include <algorithm>
#include <array>
#include <cstdio>
#include <cstring>
#include <fstream>
#include <sstream>

namespace {

constexpr const char* kValidationLayerName = "VK_LAYER_KHRONOS_validation";
constexpr uint32_t kPipelineCacheMagic = 0x5043564Bu; // "PCVK"
constexpr uint32_t kPipelineCacheVersion = 1u;
constexpr size_t kMaxPipelineCacheBytes = 16u * 1024u * 1024u;

#pragma pack(push, 1)
struct PipelineCacheHeader {
    uint32_t magic;
    uint32_t version;
    uint32_t vendor_id;
    uint32_t device_id;
    uint8_t uuid[VK_UUID_SIZE];
    uint32_t data_size;
};
#pragma pack(pop)

uint64_t HashBytesFnv1a(const uint8_t* data, size_t len) {
    uint64_t h = 0xcbf29ce484222325ULL;
    for (size_t i = 0; i < len; ++i) {
        h ^= static_cast<uint64_t>(data[i]);
        h *= 0x100000001b3ULL;
    }
    return h;
}

VKAPI_ATTR VkBool32 VKAPI_CALL KhronosDebugCallback(
    VkDebugUtilsMessageSeverityFlagBitsEXT severity,
    VkDebugUtilsMessageTypeFlagsEXT /*type*/,
    const VkDebugUtilsMessengerCallbackDataEXT* data,
    void* /*user_data*/
) {
    LogLevel lvl = LogLevel::Vulkan;
    if (severity & VK_DEBUG_UTILS_MESSAGE_SEVERITY_ERROR_BIT_EXT) {
        lvl = LogLevel::Error;
    } else if (severity & VK_DEBUG_UTILS_MESSAGE_SEVERITY_WARNING_BIT_EXT) {
        lvl = LogLevel::Warn;
    } else if (severity & VK_DEBUG_UTILS_MESSAGE_SEVERITY_INFO_BIT_EXT) {
        lvl = LogLevel::Vulkan;
    } else {
        lvl = LogLevel::Debug;
    }
    const char* msg = (data && data->pMessage) ? data->pMessage : "(mensaje Vulkan vacío)";
    LogManager::Instance().Log(lvl, "KhronosValidation", msg);
    return VK_FALSE;
}

bool HasLayer(const std::vector<VkLayerProperties>& layers, const char* name) {
    for (const auto& l : layers) {
        if (std::strcmp(l.layerName, name) == 0) return true;
    }
    return false;
}

bool HasInstanceExt(const std::vector<VkExtensionProperties>& exts, const char* name) {
    for (const auto& e : exts) {
        if (std::strcmp(e.extensionName, name) == 0) return true;
    }
    return false;
}

std::string VkErr(const char* op, VkResult res) {
    std::ostringstream oss;
    oss << op << " falló con VkResult = " << static_cast<int>(res);
    return oss.str();
}

} // namespace

VulkanContext::~VulkanContext() {
    Destroy();
}

void VulkanContext::SetCacheDir(const std::string& cache_dir) {
    m_cache_dir = cache_dir;
}

bool VulkanContext::Init(ANativeWindow* window, bool enable_validation, std::string& out_error) {
    Destroy();
    if (!window) {
        out_error = "ANativeWindow nulo al iniciar Vulkan 1.1.";
        return false;
    }
    m_window = window;

    if (!CreateInstance(enable_validation, out_error)) {
        Destroy();
        return false;
    }

    VkAndroidSurfaceCreateInfoKHR surf_info {};
    surf_info.sType = VK_STRUCTURE_TYPE_ANDROID_SURFACE_CREATE_INFO_KHR;
    surf_info.window = m_window;
    VkResult res = vkCreateAndroidSurfaceKHR(m_instance, &surf_info, nullptr, &m_surface);
    if (res != VK_SUCCESS) {
        out_error = VkErr("vkCreateAndroidSurfaceKHR", res);
        Destroy();
        return false;
    }

    if (!PickPhysicalDeviceAndCreateDevice(out_error)) {
        Destroy();
        return false;
    }

    LoadOrCreatePipelineCache();

    int w = ANativeWindow_getWidth(m_window);
    int h = ANativeWindow_getHeight(m_window);
    if (!CreateSwapchainResources(std::max(1, w), std::max(1, h), out_error)) {
        Destroy();
        return false;
    }

    m_ready = true;
    LogManager::Instance().Log(
        LogLevel::Vulkan,
        "Vulkan11",
        "Vulkan 1.1 activo en GPU: " + m_gpu_name +
            (m_validation_active ? " [Khronos Validation ON]" : " [Khronos Validation OFF]")
    );
    return true;
}

bool VulkanContext::CreateInstance(bool enable_validation, std::string& out_error) {
    uint32_t loader_version = VK_API_VERSION_1_0;
    auto enum_inst_ver = reinterpret_cast<PFN_vkEnumerateInstanceVersion>(
        vkGetInstanceProcAddr(nullptr, "vkEnumerateInstanceVersion")
    );
    if (enum_inst_ver && enum_inst_ver(&loader_version) != VK_SUCCESS) {
        loader_version = VK_API_VERSION_1_0;
    }
    if (VK_VERSION_MAJOR(loader_version) < 1 ||
        (VK_VERSION_MAJOR(loader_version) == 1 && VK_VERSION_MINOR(loader_version) < 1)) {
        out_error = "Este dispositivo solo expone Vulkan " +
                    std::to_string(VK_VERSION_MAJOR(loader_version)) + "." +
                    std::to_string(VK_VERSION_MINOR(loader_version)) +
                    " (se requiere Vulkan 1.1). Cambia a OpenGL ES 3.0.";
        return false;
    }

    uint32_t layer_count = 0;
    vkEnumerateInstanceLayerProperties(&layer_count, nullptr);
    std::vector<VkLayerProperties> avail_layers(layer_count);
    if (layer_count > 0) vkEnumerateInstanceLayerProperties(&layer_count, avail_layers.data());

    uint32_t ext_count = 0;
    vkEnumerateInstanceExtensionProperties(nullptr, &ext_count, nullptr);
    std::vector<VkExtensionProperties> avail_exts(ext_count);
    if (ext_count > 0) vkEnumerateInstanceExtensionProperties(nullptr, &ext_count, avail_exts.data());

    std::vector<const char*> layers;
    std::vector<const char*> extensions = {
        VK_KHR_SURFACE_EXTENSION_NAME,
        VK_KHR_ANDROID_SURFACE_EXTENSION_NAME,
    };

    bool can_validate = enable_validation &&
                        android_get_device_api_level() >= 26 &&
                        HasLayer(avail_layers, kValidationLayerName);
    if (can_validate) {
        layers.push_back(kValidationLayerName);
        if (HasInstanceExt(avail_exts, VK_EXT_DEBUG_UTILS_EXTENSION_NAME)) {
            extensions.push_back(VK_EXT_DEBUG_UTILS_EXTENSION_NAME);
        }
        m_validation_active = true;
    } else if (enable_validation) {
        LogManager::Instance().Log(
            LogLevel::Warn,
            "KhronosValidation",
            "Capa VK_LAYER_KHRONOS_validation no disponible en este dispositivo/API; continuando sin validación."
        );
    }

    VkApplicationInfo app_info {};
    app_info.sType = VK_STRUCTURE_TYPE_APPLICATION_INFO;
    app_info.pApplicationName = "Pulso Civico";
    app_info.applicationVersion = VK_MAKE_VERSION(0, 2, 0);
    app_info.pEngineName = "PulsoCustom";
    app_info.engineVersion = VK_MAKE_VERSION(0, 2, 0);
    app_info.apiVersion = VK_API_VERSION_1_1;

    VkInstanceCreateInfo ci {};
    ci.sType = VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO;
    ci.pApplicationInfo = &app_info;
    ci.enabledLayerCount = static_cast<uint32_t>(layers.size());
    ci.ppEnabledLayerNames = layers.empty() ? nullptr : layers.data();
    ci.enabledExtensionCount = static_cast<uint32_t>(extensions.size());
    ci.ppEnabledExtensionNames = extensions.data();

    VkResult res = vkCreateInstance(&ci, nullptr, &m_instance);
    if (res != VK_SUCCESS) {
        out_error = VkErr("vkCreateInstance (Vulkan 1.1)", res);
        return false;
    }

    if (m_validation_active && HasInstanceExt(avail_exts, VK_EXT_DEBUG_UTILS_EXTENSION_NAME)) {
        auto create_fn = reinterpret_cast<PFN_vkCreateDebugUtilsMessengerEXT>(
            vkGetInstanceProcAddr(m_instance, "vkCreateDebugUtilsMessengerEXT")
        );
        if (create_fn) {
            VkDebugUtilsMessengerCreateInfoEXT dci {};
            dci.sType = VK_STRUCTURE_TYPE_DEBUG_UTILS_MESSENGER_CREATE_INFO_EXT;
            dci.messageSeverity =
                VK_DEBUG_UTILS_MESSAGE_SEVERITY_WARNING_BIT_EXT |
                VK_DEBUG_UTILS_MESSAGE_SEVERITY_ERROR_BIT_EXT |
                VK_DEBUG_UTILS_MESSAGE_SEVERITY_INFO_BIT_EXT;
            dci.messageType =
                VK_DEBUG_UTILS_MESSAGE_TYPE_GENERAL_BIT_EXT |
                VK_DEBUG_UTILS_MESSAGE_TYPE_VALIDATION_BIT_EXT |
                VK_DEBUG_UTILS_MESSAGE_TYPE_PERFORMANCE_BIT_EXT;
            dci.pfnUserCallback = KhronosDebugCallback;
            if (create_fn(m_instance, &dci, nullptr, &m_debug_messenger) == VK_SUCCESS) {
                LogManager::Instance().Log(
                    LogLevel::Vulkan,
                    "KhronosValidation",
                    "Khronos Vulkan Validation Layers activas y enlazadas a la consola."
                );
            }
        }
    }

    return true;
}

bool VulkanContext::PickPhysicalDeviceAndCreateDevice(std::string& out_error) {
    uint32_t dev_count = 0;
    vkEnumeratePhysicalDevices(m_instance, &dev_count, nullptr);
    if (dev_count == 0) {
        out_error = "No se encontró ninguna GPU compatible con Vulkan 1.1.";
        return false;
    }
    std::vector<VkPhysicalDevice> devices(dev_count);
    vkEnumeratePhysicalDevices(m_instance, &dev_count, devices.data());

    for (VkPhysicalDevice pd : devices) {
        uint32_t q_count = 0;
        vkGetPhysicalDeviceQueueFamilyProperties(pd, &q_count, nullptr);
        std::vector<VkQueueFamilyProperties> queues(q_count);
        vkGetPhysicalDeviceQueueFamilyProperties(pd, &q_count, queues.data());

        for (uint32_t i = 0; i < q_count; ++i) {
            VkBool32 present_ok = VK_FALSE;
            vkGetPhysicalDeviceSurfaceSupportKHR(pd, i, m_surface, &present_ok);
            if ((queues[i].queueFlags & VK_QUEUE_GRAPHICS_BIT) && present_ok) {
                m_phys_device = pd;
                m_graphics_family = i;
                break;
            }
        }
        if (m_phys_device != VK_NULL_HANDLE) break;
    }

    if (m_phys_device == VK_NULL_HANDLE) {
        out_error = "Ninguna cola GPU soporta gráficos + presentación Android en Vulkan.";
        return false;
    }

    VkPhysicalDeviceProperties props {};
    vkGetPhysicalDeviceProperties(m_phys_device, &props);
    m_gpu_name = props.deviceName;
    m_gpu_vendor_id = props.vendorID;
    m_gpu_device_id = props.deviceID;
    std::memcpy(m_pipeline_cache_uuid, props.pipelineCacheUUID, VK_UUID_SIZE);

    float priority = 1.0f;
    VkDeviceQueueCreateInfo qci {};
    qci.sType = VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO;
    qci.queueFamilyIndex = m_graphics_family;
    qci.queueCount = 1;
    qci.pQueuePriorities = &priority;

    const char* dev_exts[] = { VK_KHR_SWAPCHAIN_EXTENSION_NAME };
    VkPhysicalDeviceFeatures features {};

    VkDeviceCreateInfo dci {};
    dci.sType = VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO;
    dci.queueCreateInfoCount = 1;
    dci.pQueueCreateInfos = &qci;
    dci.enabledExtensionCount = 1;
    dci.ppEnabledExtensionNames = dev_exts;
    dci.pEnabledFeatures = &features;

    VkResult res = vkCreateDevice(m_phys_device, &dci, nullptr, &m_device);
    if (res != VK_SUCCESS) {
        out_error = VkErr("vkCreateDevice (Vulkan 1.1)", res);
        return false;
    }
    vkGetDeviceQueue(m_device, m_graphics_family, 0, &m_graphics_queue);

    VkCommandPoolCreateInfo pool_ci {};
    pool_ci.sType = VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO;
    pool_ci.queueFamilyIndex = m_graphics_family;
    pool_ci.flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT;
    res = vkCreateCommandPool(m_device, &pool_ci, nullptr, &m_cmd_pool);
    if (res != VK_SUCCESS) {
        out_error = VkErr("vkCreateCommandPool", res);
        return false;
    }

    m_cmd_buffers.resize(kMaxFramesInFlight);
    VkCommandBufferAllocateInfo alloc_ci {};
    alloc_ci.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO;
    alloc_ci.commandPool = m_cmd_pool;
    alloc_ci.level = VK_COMMAND_BUFFER_LEVEL_PRIMARY;
    alloc_ci.commandBufferCount = kMaxFramesInFlight;
    res = vkAllocateCommandBuffers(m_device, &alloc_ci, m_cmd_buffers.data());
    if (res != VK_SUCCESS) {
        out_error = VkErr("vkAllocateCommandBuffers", res);
        return false;
    }

    m_image_available.resize(kMaxFramesInFlight, VK_NULL_HANDLE);
    m_render_finished.resize(kMaxFramesInFlight, VK_NULL_HANDLE);
    m_in_flight.resize(kMaxFramesInFlight, VK_NULL_HANDLE);
    VkSemaphoreCreateInfo sem_ci {};
    sem_ci.sType = VK_STRUCTURE_TYPE_SEMAPHORE_CREATE_INFO;
    VkFenceCreateInfo fence_ci {};
    fence_ci.sType = VK_STRUCTURE_TYPE_FENCE_CREATE_INFO;
    fence_ci.flags = VK_FENCE_CREATE_SIGNALED_BIT;
    for (int i = 0; i < kMaxFramesInFlight; ++i) {
        if (vkCreateSemaphore(m_device, &sem_ci, nullptr, &m_image_available[i]) != VK_SUCCESS ||
            vkCreateSemaphore(m_device, &sem_ci, nullptr, &m_render_finished[i]) != VK_SUCCESS ||
            vkCreateFence(m_device, &fence_ci, nullptr, &m_in_flight[i]) != VK_SUCCESS) {
            out_error = "No se pudieron crear objetos de sincronización Vulkan.";
            return false;
        }
    }

    return true;
}

void VulkanContext::LoadOrCreatePipelineCache() {
    if (!m_device) return;
    if (m_pipeline_cache != VK_NULL_HANDLE) {
        vkDestroyPipelineCache(m_device, m_pipeline_cache, nullptr);
        m_pipeline_cache = VK_NULL_HANDLE;
    }
    m_last_saved_cache_hash = 0;
    m_last_saved_cache_size = 0;

    std::vector<uint8_t> initial_blob;
    const std::string dir = m_cache_dir.empty() ? std::string() : (m_cache_dir + "/vulkan");
    const std::string path = dir.empty() ? std::string() : (dir + "/vulkan_pipeline_cache.bin");

    if (!path.empty()) {
        std::ifstream ifs(path, std::ios::binary | std::ios::ate);
        if (ifs.is_open()) {
            const std::streamsize file_sz = ifs.tellg();
            if (file_sz > static_cast<std::streamsize>(sizeof(PipelineCacheHeader)) &&
                static_cast<size_t>(file_sz) <= sizeof(PipelineCacheHeader) + kMaxPipelineCacheBytes) {
                ifs.seekg(0, std::ios::beg);
                PipelineCacheHeader hdr {};
                if (ifs.read(reinterpret_cast<char*>(&hdr), sizeof(hdr))) {
                    const size_t payload_sz = static_cast<size_t>(file_sz) - sizeof(hdr);
                    bool valid_hdr =
                        hdr.magic == kPipelineCacheMagic &&
                        hdr.version == kPipelineCacheVersion &&
                        hdr.vendor_id == m_gpu_vendor_id &&
                        hdr.device_id == m_gpu_device_id &&
                        hdr.data_size == payload_sz &&
                        std::memcmp(hdr.uuid, m_pipeline_cache_uuid, VK_UUID_SIZE) == 0;
                    if (valid_hdr) {
                        initial_blob.resize(payload_sz);
                        if (!ifs.read(reinterpret_cast<char*>(initial_blob.data()), static_cast<std::streamsize>(payload_sz))) {
                            initial_blob.clear();
                        }
                    } else {
                        LogManager::Instance().Log(
                            LogLevel::Vulkan,
                            "VulkanCache",
                            "Caché de pipelines invalidada (driver/GPU distinto); regenerando."
                        );
                        std::remove(path.c_str());
                    }
                }
            }
        }
    }

    VkPipelineCacheCreateInfo ci {};
    ci.sType = VK_STRUCTURE_TYPE_PIPELINE_CACHE_CREATE_INFO;
    ci.initialDataSize = initial_blob.size();
    ci.pInitialData = initial_blob.empty() ? nullptr : initial_blob.data();

    VkResult res = vkCreatePipelineCache(m_device, &ci, nullptr, &m_pipeline_cache);
    if (res != VK_SUCCESS && !initial_blob.empty()) {
        LogManager::Instance().Log(
            LogLevel::Warn,
            "VulkanCache",
            "Caché VkPipelineCache previa rechazada por el driver; creando nueva vacía."
        );
        if (!path.empty()) std::remove(path.c_str());
        initial_blob.clear();
        ci.initialDataSize = 0;
        ci.pInitialData = nullptr;
        res = vkCreatePipelineCache(m_device, &ci, nullptr, &m_pipeline_cache);
    }

    if (res == VK_SUCCESS) {
        if (!initial_blob.empty()) {
            m_last_saved_cache_size = initial_blob.size();
            m_last_saved_cache_hash = HashBytesFnv1a(initial_blob.data(), initial_blob.size());
            LogManager::Instance().Log(
                LogLevel::Vulkan,
                "VulkanCache",
                "VkPipelineCache cargado desde disco (" + std::to_string(initial_blob.size()) + " B)."
            );
        } else {
            LogManager::Instance().Log(LogLevel::Vulkan, "VulkanCache", "VkPipelineCache nuevo creado.");
        }
    } else {
        m_pipeline_cache = VK_NULL_HANDLE;
        LogManager::Instance().Log(LogLevel::Warn, "VulkanCache", VkErr("vkCreatePipelineCache", res));
    }
}

void VulkanContext::SavePipelineCache() {
    if (!m_device || m_pipeline_cache == VK_NULL_HANDLE || m_cache_dir.empty()) return;

    size_t data_size = 0;
    if (vkGetPipelineCacheData(m_device, m_pipeline_cache, &data_size, nullptr) != VK_SUCCESS ||
        data_size == 0 || data_size > kMaxPipelineCacheBytes) {
        return;
    }

    std::vector<uint8_t> blob(data_size);
    if (vkGetPipelineCacheData(m_device, m_pipeline_cache, &data_size, blob.data()) != VK_SUCCESS ||
        data_size == 0) {
        return;
    }
    blob.resize(data_size);

    uint64_t hash = HashBytesFnv1a(blob.data(), blob.size());
    if (blob.size() == m_last_saved_cache_size && hash == m_last_saved_cache_hash) {
        return;
    }

    const std::string dir = m_cache_dir + "/vulkan";
    mkdir(dir.c_str(), 0755);
    const std::string path = dir + "/vulkan_pipeline_cache.bin";
    const std::string tmp_path = path + ".tmp";

    PipelineCacheHeader hdr {};
    hdr.magic = kPipelineCacheMagic;
    hdr.version = kPipelineCacheVersion;
    hdr.vendor_id = m_gpu_vendor_id;
    hdr.device_id = m_gpu_device_id;
    std::memcpy(hdr.uuid, m_pipeline_cache_uuid, VK_UUID_SIZE);
    hdr.data_size = static_cast<uint32_t>(blob.size());

    std::ofstream ofs(tmp_path, std::ios::binary | std::ios::trunc);
    if (!ofs.is_open()) return;
    ofs.write(reinterpret_cast<const char*>(&hdr), sizeof(hdr));
    ofs.write(reinterpret_cast<const char*>(blob.data()), static_cast<std::streamsize>(blob.size()));
    bool ok = ofs.good();
    ofs.close();

    if (ok && std::rename(tmp_path.c_str(), path.c_str()) == 0) {
        m_last_saved_cache_size = blob.size();
        m_last_saved_cache_hash = hash;
        LogManager::Instance().Log(
            LogLevel::Vulkan,
            "VulkanCache",
            "VkPipelineCache guardado en disco (" + std::to_string(blob.size()) + " B)."
        );
    } else {
        std::remove(tmp_path.c_str());
    }
}

VkFormat VulkanContext::ChooseDepthFormat() const {
    const std::array<VkFormat, 3> candidates = {
        VK_FORMAT_D24_UNORM_S8_UINT,
        VK_FORMAT_D32_SFLOAT,
        VK_FORMAT_D16_UNORM
    };
    for (VkFormat fmt : candidates) {
        VkFormatProperties props {};
        vkGetPhysicalDeviceFormatProperties(m_phys_device, fmt, &props);
        if (props.optimalTilingFeatures & VK_FORMAT_FEATURE_DEPTH_STENCIL_ATTACHMENT_BIT) {
            return fmt;
        }
    }
    return VK_FORMAT_D16_UNORM;
}

bool VulkanContext::CreateSwapchainResources(int req_w, int req_h, std::string& out_error) {
    VkSurfaceCapabilitiesKHR caps {};
    vkGetPhysicalDeviceSurfaceCapabilitiesKHR(m_phys_device, m_surface, &caps);

    uint32_t fmt_count = 0;
    vkGetPhysicalDeviceSurfaceFormatsKHR(m_phys_device, m_surface, &fmt_count, nullptr);
    std::vector<VkSurfaceFormatKHR> formats(fmt_count);
    if (fmt_count > 0) vkGetPhysicalDeviceSurfaceFormatsKHR(m_phys_device, m_surface, &fmt_count, formats.data());

    VkSurfaceFormatKHR chosen = formats.empty()
        ? VkSurfaceFormatKHR{ VK_FORMAT_R8G8B8A8_UNORM, VK_COLOR_SPACE_SRGB_NONLINEAR_KHR }
        : formats[0];
    for (const auto& f : formats) {
        if ((f.format == VK_FORMAT_R8G8B8A8_UNORM || f.format == VK_FORMAT_B8G8R8A8_UNORM) &&
            f.colorSpace == VK_COLOR_SPACE_SRGB_NONLINEAR_KHR) {
            chosen = f;
            break;
        }
    }
    m_color_format = chosen.format;
    m_depth_format = ChooseDepthFormat();

    if (caps.currentExtent.width != UINT32_MAX) {
        m_extent = caps.currentExtent;
    } else {
        m_extent.width = std::clamp(static_cast<uint32_t>(req_w), caps.minImageExtent.width, caps.maxImageExtent.width);
        m_extent.height = std::clamp(static_cast<uint32_t>(req_h), caps.minImageExtent.height, caps.maxImageExtent.height);
    }

    uint32_t img_count = caps.minImageCount + 1;
    if (caps.maxImageCount > 0 && img_count > caps.maxImageCount) {
        img_count = caps.maxImageCount;
    }

    VkCompositeAlphaFlagBitsKHR comp_alpha = VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR;
    if (!(caps.supportedCompositeAlpha & VK_COMPOSITE_ALPHA_OPAQUE_BIT_KHR)) {
        comp_alpha = VK_COMPOSITE_ALPHA_INHERIT_BIT_KHR;
    }

    VkSwapchainCreateInfoKHR sci {};
    sci.sType = VK_STRUCTURE_TYPE_SWAPCHAIN_CREATE_INFO_KHR;
    sci.surface = m_surface;
    sci.minImageCount = img_count;
    sci.imageFormat = chosen.format;
    sci.imageColorSpace = chosen.colorSpace;
    sci.imageExtent = m_extent;
    sci.imageArrayLayers = 1;
    sci.imageUsage = VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT;
    sci.imageSharingMode = VK_SHARING_MODE_EXCLUSIVE;
    sci.preTransform = VK_SURFACE_TRANSFORM_IDENTITY_BIT_KHR;
    sci.compositeAlpha = comp_alpha;
    sci.presentMode = VK_PRESENT_MODE_FIFO_KHR; // VSync garantizado en todos los Android
    sci.clipped = VK_TRUE;

    VkResult res = vkCreateSwapchainKHR(m_device, &sci, nullptr, &m_swapchain);
    if (res != VK_SUCCESS) {
        out_error = VkErr("vkCreateSwapchainKHR", res);
        return false;
    }

    uint32_t actual_count = 0;
    vkGetSwapchainImagesKHR(m_device, m_swapchain, &actual_count, nullptr);
    m_swapchain_images.resize(actual_count);
    vkGetSwapchainImagesKHR(m_device, m_swapchain, &actual_count, m_swapchain_images.data());

    m_swapchain_views.resize(actual_count, VK_NULL_HANDLE);
    for (uint32_t i = 0; i < actual_count; ++i) {
        VkImageViewCreateInfo ivci {};
        ivci.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO;
        ivci.image = m_swapchain_images[i];
        ivci.viewType = VK_IMAGE_VIEW_TYPE_2D;
        ivci.format = m_color_format;
        ivci.subresourceRange.aspectMask = VK_IMAGE_ASPECT_COLOR_BIT;
        ivci.subresourceRange.levelCount = 1;
        ivci.subresourceRange.layerCount = 1;
        res = vkCreateImageView(m_device, &ivci, nullptr, &m_swapchain_views[i]);
        if (res != VK_SUCCESS) {
            out_error = VkErr("vkCreateImageView (swapchain)", res);
            return false;
        }
    }

    // Imagen de profundidad
    VkImageCreateInfo ici {};
    ici.sType = VK_STRUCTURE_TYPE_IMAGE_CREATE_INFO;
    ici.imageType = VK_IMAGE_TYPE_2D;
    ici.format = m_depth_format;
    ici.extent = { m_extent.width, m_extent.height, 1 };
    ici.mipLevels = 1;
    ici.arrayLayers = 1;
    ici.samples = VK_SAMPLE_COUNT_1_BIT;
    ici.tiling = VK_IMAGE_TILING_OPTIMAL;
    ici.usage = VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT;
    ici.sharingMode = VK_SHARING_MODE_EXCLUSIVE;
    ici.initialLayout = VK_IMAGE_LAYOUT_UNDEFINED;
    res = vkCreateImage(m_device, &ici, nullptr, &m_depth_image);
    if (res != VK_SUCCESS) {
        out_error = VkErr("vkCreateImage (depth)", res);
        return false;
    }

    VkMemoryRequirements mem_req {};
    vkGetImageMemoryRequirements(m_device, m_depth_image, &mem_req);
    uint32_t mem_idx = FindMemoryType(mem_req.memoryTypeBits, VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT);
    VkMemoryAllocateInfo mai {};
    mai.sType = VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO;
    mai.allocationSize = mem_req.size;
    mai.memoryTypeIndex = mem_idx;
    res = vkAllocateMemory(m_device, &mai, nullptr, &m_depth_memory);
    if (res != VK_SUCCESS) {
        out_error = VkErr("vkAllocateMemory (depth)", res);
        return false;
    }
    vkBindImageMemory(m_device, m_depth_image, m_depth_memory, 0);

    VkImageViewCreateInfo div {};
    div.sType = VK_STRUCTURE_TYPE_IMAGE_VIEW_CREATE_INFO;
    div.image = m_depth_image;
    div.viewType = VK_IMAGE_VIEW_TYPE_2D;
    div.format = m_depth_format;
    div.subresourceRange.aspectMask = VK_IMAGE_ASPECT_DEPTH_BIT;
    div.subresourceRange.levelCount = 1;
    div.subresourceRange.layerCount = 1;
    res = vkCreateImageView(m_device, &div, nullptr, &m_depth_view);
    if (res != VK_SUCCESS) {
        out_error = VkErr("vkCreateImageView (depth)", res);
        return false;
    }

    // Render pass único para mapa 3D (Rust) + interfaz RmlUi 6.2 (C++)
    std::array<VkAttachmentDescription, 2> attachments {};
    attachments[0].format = m_color_format;
    attachments[0].samples = VK_SAMPLE_COUNT_1_BIT;
    attachments[0].loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR;
    attachments[0].storeOp = VK_ATTACHMENT_STORE_OP_STORE;
    attachments[0].stencilLoadOp = VK_ATTACHMENT_LOAD_OP_DONT_CARE;
    attachments[0].stencilStoreOp = VK_ATTACHMENT_STORE_OP_DONT_CARE;
    attachments[0].initialLayout = VK_IMAGE_LAYOUT_UNDEFINED;
    attachments[0].finalLayout = VK_IMAGE_LAYOUT_PRESENT_SRC_KHR;

    attachments[1].format = m_depth_format;
    attachments[1].samples = VK_SAMPLE_COUNT_1_BIT;
    attachments[1].loadOp = VK_ATTACHMENT_LOAD_OP_CLEAR;
    attachments[1].storeOp = VK_ATTACHMENT_STORE_OP_DONT_CARE;
    attachments[1].stencilLoadOp = VK_ATTACHMENT_LOAD_OP_DONT_CARE;
    attachments[1].stencilStoreOp = VK_ATTACHMENT_STORE_OP_DONT_CARE;
    attachments[1].initialLayout = VK_IMAGE_LAYOUT_UNDEFINED;
    attachments[1].finalLayout = VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL;

    VkAttachmentReference color_ref { 0, VK_IMAGE_LAYOUT_COLOR_ATTACHMENT_OPTIMAL };
    VkAttachmentReference depth_ref { 1, VK_IMAGE_LAYOUT_DEPTH_STENCIL_ATTACHMENT_OPTIMAL };

    VkSubpassDescription subpass {};
    subpass.pipelineBindPoint = VK_PIPELINE_BIND_POINT_GRAPHICS;
    subpass.colorAttachmentCount = 1;
    subpass.pColorAttachments = &color_ref;
    subpass.pDepthStencilAttachment = &depth_ref;

    VkSubpassDependency dep {};
    dep.srcSubpass = VK_SUBPASS_EXTERNAL;
    dep.dstSubpass = 0;
    dep.srcStageMask = VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT | VK_PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT;
    dep.dstStageMask = VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT | VK_PIPELINE_STAGE_EARLY_FRAGMENT_TESTS_BIT;
    dep.dstAccessMask = VK_ACCESS_COLOR_ATTACHMENT_WRITE_BIT | VK_ACCESS_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT;

    if (m_render_pass == VK_NULL_HANDLE) {
        VkRenderPassCreateInfo rpci {};
        rpci.sType = VK_STRUCTURE_TYPE_RENDER_PASS_CREATE_INFO;
        rpci.attachmentCount = static_cast<uint32_t>(attachments.size());
        rpci.pAttachments = attachments.data();
        rpci.subpassCount = 1;
        rpci.pSubpasses = &subpass;
        rpci.dependencyCount = 1;
        rpci.pDependencies = &dep;
        res = vkCreateRenderPass(m_device, &rpci, nullptr, &m_render_pass);
        if (res != VK_SUCCESS) {
            out_error = VkErr("vkCreateRenderPass", res);
            return false;
        }
    }

    m_framebuffers.resize(actual_count, VK_NULL_HANDLE);
    for (uint32_t i = 0; i < actual_count; ++i) {
        std::array<VkImageView, 2> views = { m_swapchain_views[i], m_depth_view };
        VkFramebufferCreateInfo fbci {};
        fbci.sType = VK_STRUCTURE_TYPE_FRAMEBUFFER_CREATE_INFO;
        fbci.renderPass = m_render_pass;
        fbci.attachmentCount = static_cast<uint32_t>(views.size());
        fbci.pAttachments = views.data();
        fbci.width = m_extent.width;
        fbci.height = m_extent.height;
        fbci.layers = 1;
        res = vkCreateFramebuffer(m_device, &fbci, nullptr, &m_framebuffers[i]);
        if (res != VK_SUCCESS) {
            out_error = VkErr("vkCreateFramebuffer", res);
            return false;
        }
    }

    return true;
}

bool VulkanContext::RecreateSwapchain(int width, int height, std::string& out_error) {
    if (!m_device) return false;
    vkDeviceWaitIdle(m_device);
    DestroySwapchainResources();
    return CreateSwapchainResources(std::max(1, width), std::max(1, height), out_error);
}

void VulkanContext::DestroySwapchainResources() {
    if (!m_device) return;
    for (VkFramebuffer fb : m_framebuffers) {
        if (fb) vkDestroyFramebuffer(m_device, fb, nullptr);
    }
    m_framebuffers.clear();
    if (m_depth_view) {
        vkDestroyImageView(m_device, m_depth_view, nullptr);
        m_depth_view = VK_NULL_HANDLE;
    }
    if (m_depth_image) {
        vkDestroyImage(m_device, m_depth_image, nullptr);
        m_depth_image = VK_NULL_HANDLE;
    }
    if (m_depth_memory) {
        vkFreeMemory(m_device, m_depth_memory, nullptr);
        m_depth_memory = VK_NULL_HANDLE;
    }
    for (VkImageView iv : m_swapchain_views) {
        if (iv) vkDestroyImageView(m_device, iv, nullptr);
    }
    m_swapchain_views.clear();
    m_swapchain_images.clear();
    if (m_swapchain) {
        vkDestroySwapchainKHR(m_device, m_swapchain, nullptr);
        m_swapchain = VK_NULL_HANDLE;
    }
}

void VulkanContext::WaitIdle() const {
    if (m_device) vkDeviceWaitIdle(m_device);
}

void VulkanContext::Destroy() {
    m_ready = false;
    if (m_device) {
        vkDeviceWaitIdle(m_device);
        SavePipelineCache();
        if (m_pipeline_cache != VK_NULL_HANDLE) {
            vkDestroyPipelineCache(m_device, m_pipeline_cache, nullptr);
            m_pipeline_cache = VK_NULL_HANDLE;
        }
        DestroySwapchainResources();
        if (m_render_pass) {
            vkDestroyRenderPass(m_device, m_render_pass, nullptr);
            m_render_pass = VK_NULL_HANDLE;
        }
        for (int i = 0; i < kMaxFramesInFlight; ++i) {
            if (i < static_cast<int>(m_image_available.size()) && m_image_available[i])
                vkDestroySemaphore(m_device, m_image_available[i], nullptr);
            if (i < static_cast<int>(m_render_finished.size()) && m_render_finished[i])
                vkDestroySemaphore(m_device, m_render_finished[i], nullptr);
            if (i < static_cast<int>(m_in_flight.size()) && m_in_flight[i])
                vkDestroyFence(m_device, m_in_flight[i], nullptr);
        }
        m_image_available.clear();
        m_render_finished.clear();
        m_in_flight.clear();
        if (m_cmd_pool) {
            vkDestroyCommandPool(m_device, m_cmd_pool, nullptr);
            m_cmd_pool = VK_NULL_HANDLE;
        }
        m_cmd_buffers.clear();
        vkDestroyDevice(m_device, nullptr);
        m_device = VK_NULL_HANDLE;
    }
    if (m_surface && m_instance) {
        vkDestroySurfaceKHR(m_instance, m_surface, nullptr);
        m_surface = VK_NULL_HANDLE;
    }
    if (m_debug_messenger && m_instance) {
        auto destroy_fn = reinterpret_cast<PFN_vkDestroyDebugUtilsMessengerEXT>(
            vkGetInstanceProcAddr(m_instance, "vkDestroyDebugUtilsMessengerEXT")
        );
        if (destroy_fn) destroy_fn(m_instance, m_debug_messenger, nullptr);
        m_debug_messenger = VK_NULL_HANDLE;
    }
    if (m_instance) {
        vkDestroyInstance(m_instance, nullptr);
        m_instance = VK_NULL_HANDLE;
    }
    m_window = nullptr;
    m_validation_active = false;
}

bool VulkanContext::BeginFrame(VkCommandBuffer& out_cmd, uint32_t& out_image_index, bool& out_need_resize) {
    out_need_resize = false;
    if (!m_ready) return false;

    vkWaitForFences(m_device, 1, &m_in_flight[m_current_frame], VK_TRUE, UINT64_MAX);

    VkResult res = vkAcquireNextImageKHR(
        m_device,
        m_swapchain,
        UINT64_MAX,
        m_image_available[m_current_frame],
        VK_NULL_HANDLE,
        &out_image_index
    );
    if (res == VK_ERROR_OUT_OF_DATE_KHR) {
        out_need_resize = true;
        return false;
    }
    if (res != VK_SUCCESS && res != VK_SUBOPTIMAL_KHR) {
        LogManager::Instance().Log(LogLevel::Warn, "Vulkan11", VkErr("vkAcquireNextImageKHR", res));
        return false;
    }

    vkResetFences(m_device, 1, &m_in_flight[m_current_frame]);
    out_cmd = m_cmd_buffers[m_current_frame];
    vkResetCommandBuffer(out_cmd, 0);

    VkCommandBufferBeginInfo bi {};
    bi.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO;
    vkBeginCommandBuffer(out_cmd, &bi);

    std::array<VkClearValue, 2> clears {};
    clears[0].color = { { 0.957f, 0.949f, 0.925f, 1.0f } }; // #F4F2EC ThemePalette
    clears[1].depthStencil = { 1.0f, 0 };

    VkRenderPassBeginInfo rpbi {};
    rpbi.sType = VK_STRUCTURE_TYPE_RENDER_PASS_BEGIN_INFO;
    rpbi.renderPass = m_render_pass;
    rpbi.framebuffer = m_framebuffers[out_image_index];
    rpbi.renderArea.offset = { 0, 0 };
    rpbi.renderArea.extent = m_extent;
    rpbi.clearValueCount = static_cast<uint32_t>(clears.size());
    rpbi.pClearValues = clears.data();
    vkCmdBeginRenderPass(out_cmd, &rpbi, VK_SUBPASS_CONTENTS_INLINE);
    return true;
}

bool VulkanContext::EndFrame(uint32_t image_index, bool& out_need_resize) {
    out_need_resize = false;
    VkCommandBuffer cmd = m_cmd_buffers[m_current_frame];
    vkCmdEndRenderPass(cmd);
    vkEndCommandBuffer(cmd);

    VkPipelineStageFlags wait_stages[] = { VK_PIPELINE_STAGE_COLOR_ATTACHMENT_OUTPUT_BIT };
    VkSubmitInfo si {};
    si.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO;
    si.waitSemaphoreCount = 1;
    si.pWaitSemaphores = &m_image_available[m_current_frame];
    si.pWaitDstStageMask = wait_stages;
    si.commandBufferCount = 1;
    si.pCommandBuffers = &cmd;
    si.signalSemaphoreCount = 1;
    si.pSignalSemaphores = &m_render_finished[m_current_frame];

    VkResult res = vkQueueSubmit(m_graphics_queue, 1, &si, m_in_flight[m_current_frame]);
    if (res != VK_SUCCESS) {
        LogManager::Instance().Log(LogLevel::Error, "Vulkan11", VkErr("vkQueueSubmit", res));
        return false;
    }

    VkPresentInfoKHR pi {};
    pi.sType = VK_STRUCTURE_TYPE_PRESENT_INFO_KHR;
    pi.waitSemaphoreCount = 1;
    pi.pWaitSemaphores = &m_render_finished[m_current_frame];
    pi.swapchainCount = 1;
    pi.pSwapchains = &m_swapchain;
    pi.pImageIndices = &image_index;

    res = vkQueuePresentKHR(m_graphics_queue, &pi);
    if (res == VK_ERROR_OUT_OF_DATE_KHR || res == VK_SUBOPTIMAL_KHR) {
        out_need_resize = true;
    } else if (res != VK_SUCCESS) {
        LogManager::Instance().Log(LogLevel::Warn, "Vulkan11", VkErr("vkQueuePresentKHR", res));
    }

    m_current_frame = (m_current_frame + 1) % kMaxFramesInFlight;
    return true;
}

uint32_t VulkanContext::FindMemoryType(uint32_t type_filter, VkMemoryPropertyFlags props) const {
    VkPhysicalDeviceMemoryProperties mp {};
    vkGetPhysicalDeviceMemoryProperties(m_phys_device, &mp);
    for (uint32_t i = 0; i < mp.memoryTypeCount; ++i) {
        if ((type_filter & (1u << i)) && (mp.memoryTypes[i].propertyFlags & props) == props) {
            return i;
        }
    }
    return 0;
}

VkCommandBuffer VulkanContext::BeginSingleTimeCommands() const {
    VkCommandBufferAllocateInfo ai {};
    ai.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO;
    ai.level = VK_COMMAND_BUFFER_LEVEL_PRIMARY;
    ai.commandPool = m_cmd_pool;
    ai.commandBufferCount = 1;
    VkCommandBuffer cmd = VK_NULL_HANDLE;
    vkAllocateCommandBuffers(m_device, &ai, &cmd);
    VkCommandBufferBeginInfo bi {};
    bi.sType = VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO;
    bi.flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT;
    vkBeginCommandBuffer(cmd, &bi);
    return cmd;
}

void VulkanContext::EndSingleTimeCommands(VkCommandBuffer cmd) const {
    vkEndCommandBuffer(cmd);
    VkSubmitInfo si {};
    si.sType = VK_STRUCTURE_TYPE_SUBMIT_INFO;
    si.commandBufferCount = 1;
    si.pCommandBuffers = &cmd;
    vkQueueSubmit(m_graphics_queue, 1, &si, VK_NULL_HANDLE);
    vkQueueWaitIdle(m_graphics_queue);
    vkFreeCommandBuffers(m_device, m_cmd_pool, 1, &cmd);
}
