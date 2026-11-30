/*
 * Windows: a small library the engine loads in place of the Vulkan loader
 * (the client points ANDROID_EMU_VK_LOADER_PATH at it). Everything is passed
 * on to the real loader, except two requests that games make and that end
 * badly on the way through the engine.
 *
 * 1. Compressed textures. Android games use compressed texture formats that
 *    most desktop graphics cards cannot sample. The engine decodes such
 *    textures itself, but when a game asks how much memory an image in such a
 *    format needs (vkGetDeviceImageMemoryRequirements), the engine first
 *    forwards the original description to the driver and only afterwards
 *    replaces the answer with the one for its decoded copy. Some drivers fault
 *    on that description (an integer division by zero inside the driver) and
 *    the whole engine process ends.
 *
 *    This library answers that query for the driver: when the image format is
 *    one the engine decodes and the device cannot sample it, the driver is
 *    asked about an uncompressed image of the same size instead. The engine
 *    discards that answer for these formats and uses its own, so the result
 *    the game sees is unchanged; only the faulting call is avoided.
 *
 * 2. Pipelines asked to return early. A game may ask for a pipeline only if
 *    it can be made without compiling shaders (the "fail on compile required"
 *    creation flag); the driver then answers VK_PIPELINE_COMPILE_REQUIRED and
 *    no pipeline. Android's Vulkan driver in the system image still hands the
 *    game a pipeline handle for that answer, the game finds a handle where it
 *    expects none and stops. This library removes the flag (and the "early
 *    return on failure" flag that goes with it), so the pipeline is always
 *    compiled and the game gets a real one at the first request.
 *
 * 3. The graphics card a game is told about (game profiles, off by default).
 *    When the client names a memory region in RUSTEMUDROID_GPU_IDENTITY, the
 *    answers to the physical device property queries carry the card name,
 *    and the vendor and device IDs when they are not zero, that the client
 *    sets there while a game whose profile asks for it runs. While the
 *    region is empty, or without the variable, the answers are the driver's.
 *
 * Every other call reaches the real loader untouched.
 *
 * The engine takes functions from the loader by name and also calls device
 * functions through those, so this library exports every function the loader
 * exports. The ones it does not answer itself are a two-instruction jump
 * through a pointer that is set from the real loader when it is loaded, which
 * happens in the first global call (no device function can come earlier).
 *
 * The real loader is found the way the engine finds it: next to the engine
 * program, then next to the launcher (ANDROID_EMULATOR_LAUNCHER_DIR), then the
 * one installed in the system.
 */

#define WIN32_LEAN_AND_MEAN
#include <windows.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

/* Only the few Vulkan declarations this file needs (Vulkan API 1.3). */
#define VKAPI_CALL __stdcall
typedef int32_t VkResult;
typedef uint32_t VkFlags;
typedef struct VkInstance_T *VkInstance;
typedef struct VkPhysicalDevice_T *VkPhysicalDevice;
typedef struct VkDevice_T *VkDevice;
typedef void(VKAPI_CALL *PFN_vkVoidFunction)(void);

typedef struct {
    uint32_t width;
    uint32_t height;
    uint32_t depth;
} VkExtent3D;

typedef struct {
    int32_t sType;
    const void *pNext;
    VkFlags flags;
    int32_t imageType;
    int32_t format;
    VkExtent3D extent;
    uint32_t mipLevels;
    uint32_t arrayLayers;
    int32_t samples;
    int32_t tiling;
    VkFlags usage;
    int32_t sharingMode;
    uint32_t queueFamilyIndexCount;
    const uint32_t *pQueueFamilyIndices;
    int32_t initialLayout;
} VkImageCreateInfo;

typedef struct {
    int32_t sType;
    const void *pNext;
    const VkImageCreateInfo *pCreateInfo;
    int32_t planeAspect;
} VkDeviceImageMemoryRequirements;

typedef struct {
    VkFlags linearTilingFeatures;
    VkFlags optimalTilingFeatures;
    VkFlags bufferFeatures;
} VkFormatProperties;

typedef PFN_vkVoidFunction(VKAPI_CALL *PFN_vkGetInstanceProcAddr)(VkInstance, const char *);
typedef PFN_vkVoidFunction(VKAPI_CALL *PFN_vkGetDeviceProcAddr)(VkDevice, const char *);
typedef VkResult(VKAPI_CALL *PFN_vkCreateInstance)(const void *, const void *, VkInstance *);
typedef VkResult(VKAPI_CALL *PFN_vkEnumerateInstanceVersion)(uint32_t *);
typedef VkResult(VKAPI_CALL *PFN_vkEnumerateInstanceExtensionProperties)(const char *, uint32_t *,
                                                                         void *);
typedef VkResult(VKAPI_CALL *PFN_vkEnumerateInstanceLayerProperties)(uint32_t *, void *);
typedef VkResult(VKAPI_CALL *PFN_vkCreateDevice)(VkPhysicalDevice, const void *, const void *,
                                                 VkDevice *);
typedef void(VKAPI_CALL *PFN_vkDestroyDevice)(VkDevice, const void *);
typedef void(VKAPI_CALL *PFN_vkGetPhysicalDeviceFormatProperties)(VkPhysicalDevice, int32_t,
                                                                  VkFormatProperties *);
typedef void(VKAPI_CALL *PFN_vkGetDeviceImageMemoryRequirements)(
    VkDevice, const VkDeviceImageMemoryRequirements *, void *);
typedef void(VKAPI_CALL *PFN_vkGetDeviceImageSparseMemoryRequirements)(
    VkDevice, const VkDeviceImageMemoryRequirements *, uint32_t *, void *);

/* The compressed formats the engine decodes itself: the ETC2 and EAC family
 * (147..156) and the ASTC LDR family (157..184). */
#define FIRST_DECODED_FORMAT 147
#define LAST_DECODED_FORMAT 184
#define DECODED_FORMATS (LAST_DECODED_FORMAT - FIRST_DECODED_FORMAT + 1)
#define FORMAT_R8G8B8A8_UNORM 37
#define FORMAT_FEATURE_SAMPLED_IMAGE 0x1u
#define IMAGE_CREATE_CUBE_COMPATIBLE 0x10u
#define IMAGE_USAGE_COPY_AND_SAMPLE 0x7u
#define IMAGE_USAGE_SAMPLED 0x4u

/* ------------------------------------------------------------------ */
/* Functions passed on as they are                                     */

/* Every function the loader exports, except the ones defined further down. */
#define FORWARDED_FUNCTIONS(X) \
    X(vkAcquireNextImage2KHR) \
    X(vkAcquireNextImageKHR) \
    X(vkAllocateCommandBuffers) \
    X(vkAllocateDescriptorSets) \
    X(vkAllocateMemory) \
    X(vkBeginCommandBuffer) \
    X(vkBindBufferMemory) \
    X(vkBindBufferMemory2) \
    X(vkBindImageMemory) \
    X(vkBindImageMemory2) \
    X(vkCmdBeginQuery) \
    X(vkCmdBeginRenderPass) \
    X(vkCmdBeginRenderPass2) \
    X(vkCmdBeginRendering) \
    X(vkCmdBindDescriptorSets) \
    X(vkCmdBindDescriptorSets2) \
    X(vkCmdBindIndexBuffer) \
    X(vkCmdBindIndexBuffer2) \
    X(vkCmdBindPipeline) \
    X(vkCmdBindVertexBuffers) \
    X(vkCmdBindVertexBuffers2) \
    X(vkCmdBlitImage) \
    X(vkCmdBlitImage2) \
    X(vkCmdClearAttachments) \
    X(vkCmdClearColorImage) \
    X(vkCmdClearDepthStencilImage) \
    X(vkCmdCopyBuffer) \
    X(vkCmdCopyBuffer2) \
    X(vkCmdCopyBufferToImage) \
    X(vkCmdCopyBufferToImage2) \
    X(vkCmdCopyImage) \
    X(vkCmdCopyImage2) \
    X(vkCmdCopyImageToBuffer) \
    X(vkCmdCopyImageToBuffer2) \
    X(vkCmdCopyQueryPoolResults) \
    X(vkCmdDispatch) \
    X(vkCmdDispatchBase) \
    X(vkCmdDispatchIndirect) \
    X(vkCmdDraw) \
    X(vkCmdDrawIndexed) \
    X(vkCmdDrawIndexedIndirect) \
    X(vkCmdDrawIndexedIndirectCount) \
    X(vkCmdDrawIndirect) \
    X(vkCmdDrawIndirectCount) \
    X(vkCmdEndQuery) \
    X(vkCmdEndRenderPass) \
    X(vkCmdEndRenderPass2) \
    X(vkCmdEndRendering) \
    X(vkCmdExecuteCommands) \
    X(vkCmdFillBuffer) \
    X(vkCmdNextSubpass) \
    X(vkCmdNextSubpass2) \
    X(vkCmdPipelineBarrier) \
    X(vkCmdPipelineBarrier2) \
    X(vkCmdPushConstants) \
    X(vkCmdPushConstants2) \
    X(vkCmdPushDescriptorSet) \
    X(vkCmdPushDescriptorSet2) \
    X(vkCmdPushDescriptorSetWithTemplate) \
    X(vkCmdPushDescriptorSetWithTemplate2) \
    X(vkCmdResetEvent) \
    X(vkCmdResetEvent2) \
    X(vkCmdResetQueryPool) \
    X(vkCmdResolveImage) \
    X(vkCmdResolveImage2) \
    X(vkCmdSetBlendConstants) \
    X(vkCmdSetCullMode) \
    X(vkCmdSetDepthBias) \
    X(vkCmdSetDepthBiasEnable) \
    X(vkCmdSetDepthBounds) \
    X(vkCmdSetDepthBoundsTestEnable) \
    X(vkCmdSetDepthCompareOp) \
    X(vkCmdSetDepthTestEnable) \
    X(vkCmdSetDepthWriteEnable) \
    X(vkCmdSetDeviceMask) \
    X(vkCmdSetEvent) \
    X(vkCmdSetEvent2) \
    X(vkCmdSetFrontFace) \
    X(vkCmdSetLineStipple) \
    X(vkCmdSetLineWidth) \
    X(vkCmdSetPrimitiveRestartEnable) \
    X(vkCmdSetPrimitiveTopology) \
    X(vkCmdSetRasterizerDiscardEnable) \
    X(vkCmdSetRenderingAttachmentLocations) \
    X(vkCmdSetRenderingInputAttachmentIndices) \
    X(vkCmdSetScissor) \
    X(vkCmdSetScissorWithCount) \
    X(vkCmdSetStencilCompareMask) \
    X(vkCmdSetStencilOp) \
    X(vkCmdSetStencilReference) \
    X(vkCmdSetStencilTestEnable) \
    X(vkCmdSetStencilWriteMask) \
    X(vkCmdSetViewport) \
    X(vkCmdSetViewportWithCount) \
    X(vkCmdUpdateBuffer) \
    X(vkCmdWaitEvents) \
    X(vkCmdWaitEvents2) \
    X(vkCmdWriteTimestamp) \
    X(vkCmdWriteTimestamp2) \
    X(vkCopyImageToImage) \
    X(vkCopyImageToMemory) \
    X(vkCopyMemoryToImage) \
    X(vkCreateBuffer) \
    X(vkCreateBufferView) \
    X(vkCreateCommandPool) \
    X(vkCreateDescriptorPool) \
    X(vkCreateDescriptorSetLayout) \
    X(vkCreateDescriptorUpdateTemplate) \
    X(vkCreateDisplayModeKHR) \
    X(vkCreateDisplayPlaneSurfaceKHR) \
    X(vkCreateEvent) \
    X(vkCreateFence) \
    X(vkCreateFramebuffer) \
    X(vkCreateHeadlessSurfaceEXT) \
    X(vkCreateImage) \
    X(vkCreateImageView) \
    X(vkCreatePipelineCache) \
    X(vkCreatePipelineLayout) \
    X(vkCreatePrivateDataSlot) \
    X(vkCreateQueryPool) \
    X(vkCreateRenderPass) \
    X(vkCreateRenderPass2) \
    X(vkCreateSampler) \
    X(vkCreateSamplerYcbcrConversion) \
    X(vkCreateSemaphore) \
    X(vkCreateShaderModule) \
    X(vkCreateSharedSwapchainsKHR) \
    X(vkCreateSwapchainKHR) \
    X(vkCreateWin32SurfaceKHR) \
    X(vkDestroyBuffer) \
    X(vkDestroyBufferView) \
    X(vkDestroyCommandPool) \
    X(vkDestroyDescriptorPool) \
    X(vkDestroyDescriptorSetLayout) \
    X(vkDestroyDescriptorUpdateTemplate) \
    X(vkDestroyEvent) \
    X(vkDestroyFence) \
    X(vkDestroyFramebuffer) \
    X(vkDestroyImage) \
    X(vkDestroyImageView) \
    X(vkDestroyInstance) \
    X(vkDestroyPipeline) \
    X(vkDestroyPipelineCache) \
    X(vkDestroyPipelineLayout) \
    X(vkDestroyPrivateDataSlot) \
    X(vkDestroyQueryPool) \
    X(vkDestroyRenderPass) \
    X(vkDestroySampler) \
    X(vkDestroySamplerYcbcrConversion) \
    X(vkDestroySemaphore) \
    X(vkDestroyShaderModule) \
    X(vkDestroySurfaceKHR) \
    X(vkDestroySwapchainKHR) \
    X(vkDeviceWaitIdle) \
    X(vkEndCommandBuffer) \
    X(vkEnumerateDeviceExtensionProperties) \
    X(vkEnumerateDeviceLayerProperties) \
    X(vkEnumeratePhysicalDeviceGroups) \
    X(vkEnumeratePhysicalDevices) \
    X(vkFlushMappedMemoryRanges) \
    X(vkFreeCommandBuffers) \
    X(vkFreeDescriptorSets) \
    X(vkFreeMemory) \
    X(vkGetBufferDeviceAddress) \
    X(vkGetBufferMemoryRequirements) \
    X(vkGetBufferMemoryRequirements2) \
    X(vkGetBufferOpaqueCaptureAddress) \
    X(vkGetDescriptorSetLayoutSupport) \
    X(vkGetDeviceBufferMemoryRequirements) \
    X(vkGetDeviceGroupPeerMemoryFeatures) \
    X(vkGetDeviceGroupPresentCapabilitiesKHR) \
    X(vkGetDeviceGroupSurfacePresentModesKHR) \
    X(vkGetDeviceImageSubresourceLayout) \
    X(vkGetDeviceMemoryCommitment) \
    X(vkGetDeviceMemoryOpaqueCaptureAddress) \
    X(vkGetDeviceQueue) \
    X(vkGetDeviceQueue2) \
    X(vkGetDisplayModeProperties2KHR) \
    X(vkGetDisplayModePropertiesKHR) \
    X(vkGetDisplayPlaneCapabilities2KHR) \
    X(vkGetDisplayPlaneCapabilitiesKHR) \
    X(vkGetDisplayPlaneSupportedDisplaysKHR) \
    X(vkGetEventStatus) \
    X(vkGetFenceStatus) \
    X(vkGetImageMemoryRequirements) \
    X(vkGetImageMemoryRequirements2) \
    X(vkGetImageSparseMemoryRequirements) \
    X(vkGetImageSparseMemoryRequirements2) \
    X(vkGetImageSubresourceLayout) \
    X(vkGetImageSubresourceLayout2) \
    X(vkGetPhysicalDeviceDisplayPlaneProperties2KHR) \
    X(vkGetPhysicalDeviceDisplayPlanePropertiesKHR) \
    X(vkGetPhysicalDeviceDisplayProperties2KHR) \
    X(vkGetPhysicalDeviceDisplayPropertiesKHR) \
    X(vkGetPhysicalDeviceExternalBufferProperties) \
    X(vkGetPhysicalDeviceExternalFenceProperties) \
    X(vkGetPhysicalDeviceExternalSemaphoreProperties) \
    X(vkGetPhysicalDeviceFeatures) \
    X(vkGetPhysicalDeviceFeatures2) \
    X(vkGetPhysicalDeviceFormatProperties) \
    X(vkGetPhysicalDeviceFormatProperties2) \
    X(vkGetPhysicalDeviceImageFormatProperties) \
    X(vkGetPhysicalDeviceImageFormatProperties2) \
    X(vkGetPhysicalDeviceMemoryProperties) \
    X(vkGetPhysicalDeviceMemoryProperties2) \
    X(vkGetPhysicalDevicePresentRectanglesKHR) \
    X(vkGetPhysicalDeviceProperties) \
    X(vkGetPhysicalDeviceProperties2) \
    X(vkGetPhysicalDeviceQueueFamilyProperties) \
    X(vkGetPhysicalDeviceQueueFamilyProperties2) \
    X(vkGetPhysicalDeviceSparseImageFormatProperties) \
    X(vkGetPhysicalDeviceSparseImageFormatProperties2) \
    X(vkGetPhysicalDeviceSurfaceCapabilities2KHR) \
    X(vkGetPhysicalDeviceSurfaceCapabilitiesKHR) \
    X(vkGetPhysicalDeviceSurfaceFormats2KHR) \
    X(vkGetPhysicalDeviceSurfaceFormatsKHR) \
    X(vkGetPhysicalDeviceSurfacePresentModesKHR) \
    X(vkGetPhysicalDeviceSurfaceSupportKHR) \
    X(vkGetPhysicalDeviceToolProperties) \
    X(vkGetPhysicalDeviceWin32PresentationSupportKHR) \
    X(vkGetPipelineCacheData) \
    X(vkGetPrivateData) \
    X(vkGetQueryPoolResults) \
    X(vkGetRenderAreaGranularity) \
    X(vkGetRenderingAreaGranularity) \
    X(vkGetSemaphoreCounterValue) \
    X(vkGetSwapchainImagesKHR) \
    X(vkInvalidateMappedMemoryRanges) \
    X(vkMapMemory) \
    X(vkMapMemory2) \
    X(vkMergePipelineCaches) \
    X(vkQueueBindSparse) \
    X(vkQueuePresentKHR) \
    X(vkQueueSubmit) \
    X(vkQueueSubmit2) \
    X(vkQueueWaitIdle) \
    X(vkResetCommandBuffer) \
    X(vkResetCommandPool) \
    X(vkResetDescriptorPool) \
    X(vkResetEvent) \
    X(vkResetFences) \
    X(vkResetQueryPool) \
    X(vkSetEvent) \
    X(vkSetPrivateData) \
    X(vkSignalSemaphore) \
    X(vkTransitionImageLayout) \
    X(vkTrimCommandPool) \
    X(vkUnmapMemory) \
    X(vkUnmapMemory2) \
    X(vkUpdateDescriptorSetWithTemplate) \
    X(vkUpdateDescriptorSets) \
    X(vkWaitForFences) \
    X(vkWaitSemaphores)

/* mov rax, [slot] ; jmp rax. RAX carries no argument in the x64 calling
 * convention, so the arguments reach the real function untouched, whatever
 * their types. */
#pragma pack(push, 1)
typedef struct {
    uint8_t load[2];
    PFN_vkVoidFunction *slot;
    uint8_t jump[2];
} Forward;
#pragma pack(pop)

/* Until the real loader is loaded: an error instead of a jump to nowhere. */
static int64_t VKAPI_CALL not_available(void) { return -3; /* VK_ERROR_INITIALIZATION_FAILED */ }

#pragma section(".fwdtext", read, execute)
#define DEFINE_FORWARD(name)                                                                    \
    static PFN_vkVoidFunction slot_##name = (PFN_vkVoidFunction)(void *)not_available;          \
    __declspec(allocate(".fwdtext")) const Forward forward_##name = {                           \
        {0x48, 0xA1}, &slot_##name, {0xFF, 0xE0}};                                              \
    __pragma(comment(linker, "/EXPORT:" #name "=forward_" #name))
FORWARDED_FUNCTIONS(DEFINE_FORWARD)

/* ------------------------------------------------------------------ */
/* The real loader                                                     */

static INIT_ONCE g_load_once = INIT_ONCE_STATIC_INIT;
static HMODULE g_loader;
static PFN_vkGetInstanceProcAddr g_gipa;
static PFN_vkGetDeviceProcAddr g_gdpa;
static PFN_vkCreateDevice g_create_device;
static PFN_vkGetPhysicalDeviceFormatProperties g_format_properties;

static HMODULE load_from_folder(const wchar_t *folder) {
    wchar_t path[MAX_PATH * 2];
    if (!folder[0]) return NULL;
    if (_snwprintf_s(path, MAX_PATH * 2, _TRUNCATE, L"%ls\\lib64\\vulkan\\vulkan-1.dll", folder) < 0)
        return NULL;
    if (GetFileAttributesW(path) == INVALID_FILE_ATTRIBUTES) return NULL;
    return LoadLibraryExW(path, NULL, LOAD_WITH_ALTERED_SEARCH_PATH);
}

static BOOL CALLBACK load_real_loader(PINIT_ONCE once, PVOID parameter, PVOID *context) {
    wchar_t folder[MAX_PATH * 2];
    (void)once;
    (void)parameter;
    (void)context;

    DWORD length = GetModuleFileNameW(NULL, folder, MAX_PATH * 2);
    if (length > 0 && length < MAX_PATH * 2) {
        wchar_t *slash = wcsrchr(folder, L'\\');
        if (slash) *slash = 0;
        g_loader = load_from_folder(folder);
    }
    if (!g_loader) {
        length = GetEnvironmentVariableW(L"ANDROID_EMULATOR_LAUNCHER_DIR", folder, MAX_PATH * 2);
        if (length > 0 && length < MAX_PATH * 2) g_loader = load_from_folder(folder);
    }
    if (!g_loader) g_loader = LoadLibraryW(L"vulkan-1.dll");
    if (!g_loader) {
        fprintf(stderr, "vulkan guard: the Vulkan loader could not be found\n");
        return TRUE;
    }
    g_gipa = (PFN_vkGetInstanceProcAddr)(void *)GetProcAddress(g_loader, "vkGetInstanceProcAddr");
    g_gdpa = (PFN_vkGetDeviceProcAddr)(void *)GetProcAddress(g_loader, "vkGetDeviceProcAddr");
    g_create_device = (PFN_vkCreateDevice)(void *)GetProcAddress(g_loader, "vkCreateDevice");
    g_format_properties = (PFN_vkGetPhysicalDeviceFormatProperties)(void *)GetProcAddress(
        g_loader, "vkGetPhysicalDeviceFormatProperties");
#define FILL_FORWARD(name)                                          \
    {                                                               \
        FARPROC real = GetProcAddress(g_loader, #name);             \
        if (real) slot_##name = (PFN_vkVoidFunction)(void *)real;   \
    }
    FORWARDED_FUNCTIONS(FILL_FORWARD)
    return TRUE;
}

static int real_loader(void) {
    InitOnceExecuteOnce(&g_load_once, load_real_loader, NULL, NULL);
    return g_gipa != NULL;
}

static PFN_vkVoidFunction loader_export(const char *name) {
    if (!real_loader()) return NULL;
    return (PFN_vkVoidFunction)(void *)GetProcAddress(g_loader, name);
}

/* ------------------------------------------------------------------ */
/* Devices: which physical device each one was made from               */

#define DEVICE_SLOTS 32

typedef struct {
    VkDevice device;
    VkPhysicalDevice physical;
    /* Per decoded format: 0 = not checked yet, 1 = the device samples it, 2 = it does not. */
    uint8_t support[DECODED_FORMATS];
} DeviceSlot;

static SRWLOCK g_devices_lock = SRWLOCK_INIT;
static DeviceSlot g_devices[DEVICE_SLOTS];
static unsigned g_next_slot;
static volatile LONG g_reported[DECODED_FORMATS];

static void remember_device(VkDevice device, VkPhysicalDevice physical) {
    AcquireSRWLockExclusive(&g_devices_lock);
    DeviceSlot *slot = NULL;
    /* The same handle again (a device made after one that was destroyed), a
     * free slot, or else the oldest one. */
    for (unsigned i = 0; i < DEVICE_SLOTS && !slot; i++) {
        if (g_devices[i].device == device) slot = &g_devices[i];
    }
    for (unsigned i = 0; i < DEVICE_SLOTS && !slot; i++) {
        if (!g_devices[i].device) slot = &g_devices[i];
    }
    if (!slot) slot = &g_devices[g_next_slot++ % DEVICE_SLOTS];
    memset(slot, 0, sizeof *slot);
    slot->device = device;
    slot->physical = physical;
    ReleaseSRWLockExclusive(&g_devices_lock);
}

static void forget_device(VkDevice device) {
    AcquireSRWLockExclusive(&g_devices_lock);
    for (unsigned i = 0; i < DEVICE_SLOTS; i++) {
        if (g_devices[i].device == device) memset(&g_devices[i], 0, sizeof g_devices[i]);
    }
    ReleaseSRWLockExclusive(&g_devices_lock);
}

/* True when the format is one the engine decodes and this device cannot sample it. */
static int device_cannot_sample(VkDevice device, int32_t format) {
    if (format < FIRST_DECODED_FORMAT || format > LAST_DECODED_FORMAT) return 0;
    if (!g_format_properties) return 0;
    const int index = format - FIRST_DECODED_FORMAT;
    VkPhysicalDevice physical = NULL;
    uint8_t known = 0;
    AcquireSRWLockShared(&g_devices_lock);
    for (unsigned i = 0; i < DEVICE_SLOTS; i++) {
        if (g_devices[i].device == device) {
            physical = g_devices[i].physical;
            known = g_devices[i].support[index];
            break;
        }
    }
    ReleaseSRWLockShared(&g_devices_lock);
    if (!physical) return 0;
    if (!known) {
        VkFormatProperties properties = {0};
        g_format_properties(physical, format, &properties);
        known = (properties.optimalTilingFeatures & FORMAT_FEATURE_SAMPLED_IMAGE) ? 1 : 2;
        AcquireSRWLockExclusive(&g_devices_lock);
        for (unsigned i = 0; i < DEVICE_SLOTS; i++) {
            if (g_devices[i].device == device) g_devices[i].support[index] = known;
        }
        ReleaseSRWLockExclusive(&g_devices_lock);
    }
    if (known == 2 && InterlockedExchange(&g_reported[index], 1) == 0) {
        fprintf(stderr,
                "vulkan guard: memory query for compressed format %d answered without asking "
                "the driver (the device cannot sample it; the engine decodes it)\n",
                (int)format);
        fflush(stderr);
    }
    return known == 2;
}

/* An uncompressed image of the same size: always a valid question for the driver. */
static void stand_in(const VkDeviceImageMemoryRequirements *original,
                     VkDeviceImageMemoryRequirements *info, VkImageCreateInfo *image) {
    *image = *original->pCreateInfo;
    image->pNext = NULL;
    image->flags &= IMAGE_CREATE_CUBE_COMPATIBLE;
    image->format = FORMAT_R8G8B8A8_UNORM;
    image->samples = 1;
    image->tiling = 0;
    image->usage &= IMAGE_USAGE_COPY_AND_SAMPLE;
    if (!image->usage) image->usage = IMAGE_USAGE_SAMPLED;
    image->sharingMode = 0;
    image->queueFamilyIndexCount = 0;
    image->pQueueFamilyIndices = NULL;
    image->initialLayout = 0;
    *info = *original;
    info->pNext = NULL;
    info->pCreateInfo = image;
    info->planeAspect = 0;
}

/* ------------------------------------------------------------------ */
/* The calls this library answers                                      */

static void VKAPI_CALL guard_image_memory_requirements(VkDevice device,
                                                       const VkDeviceImageMemoryRequirements *info,
                                                       void *requirements, const char *name) {
    PFN_vkGetDeviceImageMemoryRequirements next =
        g_gdpa ? (PFN_vkGetDeviceImageMemoryRequirements)(void *)g_gdpa(device, name) : NULL;
    if (!next) return;
    if (info && info->pCreateInfo && device_cannot_sample(device, info->pCreateInfo->format)) {
        VkDeviceImageMemoryRequirements safe_info;
        VkImageCreateInfo safe_image;
        stand_in(info, &safe_info, &safe_image);
        next(device, &safe_info, requirements);
        return;
    }
    next(device, info, requirements);
}

static void VKAPI_CALL hook_vkGetDeviceImageMemoryRequirements(
    VkDevice device, const VkDeviceImageMemoryRequirements *info, void *requirements) {
    guard_image_memory_requirements(device, info, requirements,
                                    "vkGetDeviceImageMemoryRequirements");
}

static void VKAPI_CALL hook_vkGetDeviceImageMemoryRequirementsKHR(
    VkDevice device, const VkDeviceImageMemoryRequirements *info, void *requirements) {
    guard_image_memory_requirements(device, info, requirements,
                                    "vkGetDeviceImageMemoryRequirementsKHR");
}

static void guard_sparse_requirements(VkDevice device, const VkDeviceImageMemoryRequirements *info,
                                      uint32_t *count, void *requirements, const char *name) {
    PFN_vkGetDeviceImageSparseMemoryRequirements next =
        g_gdpa ? (PFN_vkGetDeviceImageSparseMemoryRequirements)(void *)g_gdpa(device, name) : NULL;
    if (!next) return;
    if (info && info->pCreateInfo && device_cannot_sample(device, info->pCreateInfo->format)) {
        /* The engine keeps such images in its decoded copy, never as sparse images. */
        if (count) *count = 0;
        return;
    }
    next(device, info, count, requirements);
}

static void VKAPI_CALL hook_vkGetDeviceImageSparseMemoryRequirements(
    VkDevice device, const VkDeviceImageMemoryRequirements *info, uint32_t *count,
    void *requirements) {
    guard_sparse_requirements(device, info, count, requirements,
                              "vkGetDeviceImageSparseMemoryRequirements");
}

static void VKAPI_CALL hook_vkGetDeviceImageSparseMemoryRequirementsKHR(
    VkDevice device, const VkDeviceImageMemoryRequirements *info, uint32_t *count,
    void *requirements) {
    guard_sparse_requirements(device, info, count, requirements,
                              "vkGetDeviceImageSparseMemoryRequirementsKHR");
}

/* ------------------------------------------------------------------ */
/* The graphics card reported to Android (game profiles)               */

/* Written by the client (src/android/gpu_identity.rs): the sequence is odd
 * while it writes; vendor and device ID 0 keep the driver's. */
typedef struct {
    uint32_t magic;
    uint32_t sequence;
    uint32_t armed;
    uint32_t vendor_id;
    uint32_t device_id;
    char name[256];
} IdentityRegion;

#define IDENTITY_MAGIC 0x44494752u
/* VkPhysicalDeviceProperties: vendorID at 8, deviceID at 12, deviceName at
 * 20; VkPhysicalDeviceProperties2 holds it at 16. */
#define PROPERTIES_VENDOR 8
#define PROPERTIES_DEVICE 12
#define PROPERTIES_NAME 20
#define PROPERTIES2_PROPERTIES 16

typedef void(VKAPI_CALL *PFN_properties)(VkPhysicalDevice, void *);
static INIT_ONCE g_identity_once = INIT_ONCE_STATIC_INIT;
static const volatile IdentityRegion *g_identity;
static volatile LONG g_identity_reported;
static PFN_properties volatile g_properties_next[3];

static BOOL CALLBACK open_identity(PINIT_ONCE once, PVOID parameter, PVOID *context) {
    wchar_t name[256];
    (void)once;
    (void)parameter;
    (void)context;
    DWORD length = GetEnvironmentVariableW(L"RUSTEMUDROID_GPU_IDENTITY", name, 256);
    if (length == 0 || length >= 256) return TRUE;
    HANDLE mapping = OpenFileMappingW(FILE_MAP_READ, FALSE, name);
    if (!mapping) {
        fprintf(stderr, "vulkan guard: the graphics card identity region could not be opened\n");
        fflush(stderr);
        return TRUE;
    }
    /* The view keeps the region alive; the handle is not needed. */
    const IdentityRegion *view =
        (const IdentityRegion *)MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, sizeof(IdentityRegion));
    CloseHandle(mapping);
    if (view && view->magic == IDENTITY_MAGIC) g_identity = view;
    return TRUE;
}

static void report_identity(char *properties) {
    InitOnceExecuteOnce(&g_identity_once, open_identity, NULL, NULL);
    const volatile IdentityRegion *region = g_identity;
    if (!region || !properties) return;
    for (int attempt = 0; attempt < 64; attempt++) {
        const uint32_t before = region->sequence;
        if (before & 1u) {
            YieldProcessor();
            continue;
        }
        MemoryBarrier();
        if (!region->armed) return;
        char name[256];
        for (int i = 0; i < 256; i++) name[i] = region->name[i];
        const uint32_t vendor = region->vendor_id;
        const uint32_t device = region->device_id;
        MemoryBarrier();
        if (region->sequence != before) continue;
        name[255] = 0;
        if (!name[0]) return;
        memcpy(properties + PROPERTIES_NAME, name, 256);
        if (vendor) memcpy(properties + PROPERTIES_VENDOR, &vendor, sizeof vendor);
        if (device) memcpy(properties + PROPERTIES_DEVICE, &device, sizeof device);
        if (InterlockedExchange(&g_identity_reported, (LONG)before) != (LONG)before) {
            fprintf(stderr, "vulkan guard: graphics card reported to Android as \"%s\"\n", name);
            fflush(stderr);
        }
        return;
    }
}

static const char *const g_properties_names[3] = {
    "vkGetPhysicalDeviceProperties", "vkGetPhysicalDeviceProperties2",
    "vkGetPhysicalDeviceProperties2KHR"};

static void remember_properties_function(const char *name, PFN_vkVoidFunction next) {
    for (int i = 0; i < 3; i++) {
        if (strcmp(name, g_properties_names[i]) == 0 && !g_properties_next[i])
            g_properties_next[i] = (PFN_properties)(void *)next;
    }
}

static void VKAPI_CALL hook_vkGetPhysicalDeviceProperties(VkPhysicalDevice physical,
                                                          void *properties) {
    PFN_properties next = g_properties_next[0];
    if (!next) return;
    next(physical, properties);
    report_identity((char *)properties);
}

static void VKAPI_CALL hook_vkGetPhysicalDeviceProperties2(VkPhysicalDevice physical,
                                                           void *properties) {
    PFN_properties next = g_properties_next[1];
    if (!next) return;
    next(physical, properties);
    if (properties) report_identity((char *)properties + PROPERTIES2_PROPERTIES);
}

static void VKAPI_CALL hook_vkGetPhysicalDeviceProperties2KHR(VkPhysicalDevice physical,
                                                              void *properties) {
    PFN_properties next = g_properties_next[2];
    if (!next) return;
    next(physical, properties);
    if (properties) report_identity((char *)properties + PROPERTIES2_PROPERTIES);
}

static PFN_vkVoidFunction guarded(const char *name);

/* ------------------------------------------------------------------ */
/* Exports: what the engine takes from the loader by name              */

__declspec(dllexport) PFN_vkVoidFunction VKAPI_CALL vkGetInstanceProcAddr(VkInstance instance,
                                                                          const char *name) {
    if (!name || !real_loader()) return NULL;
    PFN_vkVoidFunction next = g_gipa(instance, name);
    PFN_vkVoidFunction own = guarded(name);
    if (own && next) remember_properties_function(name, next);
    /* Offer a replacement only where the real loader offers the function. */
    return own && next ? own : next;
}

__declspec(dllexport) PFN_vkVoidFunction VKAPI_CALL vkGetDeviceProcAddr(VkDevice device,
                                                                        const char *name) {
    if (!name || !real_loader() || !g_gdpa) return NULL;
    PFN_vkVoidFunction next = g_gdpa(device, name);
    PFN_vkVoidFunction own = guarded(name);
    return own && next ? own : next;
}

__declspec(dllexport) VkResult VKAPI_CALL vkCreateDevice(VkPhysicalDevice physical,
                                                         const void *info, const void *allocator,
                                                         VkDevice *device) {
    if (!real_loader() || !g_create_device) return -3; /* VK_ERROR_INITIALIZATION_FAILED */
    VkResult result = g_create_device(physical, info, allocator, device);
    if (result == 0 && device && *device) remember_device(*device, physical);
    return result;
}

__declspec(dllexport) void VKAPI_CALL vkDestroyDevice(VkDevice device, const void *allocator) {
    PFN_vkDestroyDevice next = (PFN_vkDestroyDevice)(void *)loader_export("vkDestroyDevice");
    if (device) forget_device(device);
    if (next) next(device, allocator);
}

static void VKAPI_CALL hook_vkDestroyDevice(VkDevice device, const void *allocator) {
    PFN_vkDestroyDevice next =
        g_gdpa ? (PFN_vkDestroyDevice)(void *)g_gdpa(device, "vkDestroyDevice") : NULL;
    if (device) forget_device(device);
    if (next) next(device, allocator);
}

__declspec(dllexport) VkResult VKAPI_CALL vkCreateInstance(const void *info, const void *allocator,
                                                           VkInstance *instance) {
    PFN_vkCreateInstance next = (PFN_vkCreateInstance)(void *)loader_export("vkCreateInstance");
    return next ? next(info, allocator, instance) : -3;
}

__declspec(dllexport) VkResult VKAPI_CALL vkEnumerateInstanceVersion(uint32_t *version) {
    PFN_vkEnumerateInstanceVersion next =
        (PFN_vkEnumerateInstanceVersion)(void *)loader_export("vkEnumerateInstanceVersion");
    if (!next) {
        if (version) *version = (1u << 22); /* Vulkan 1.0 */
        return 0;
    }
    return next(version);
}

__declspec(dllexport) VkResult VKAPI_CALL vkEnumerateInstanceExtensionProperties(const char *layer,
                                                                                 uint32_t *count,
                                                                                 void *properties) {
    PFN_vkEnumerateInstanceExtensionProperties next =
        (PFN_vkEnumerateInstanceExtensionProperties)(void *)loader_export(
            "vkEnumerateInstanceExtensionProperties");
    return next ? next(layer, count, properties) : -3;
}

__declspec(dllexport) VkResult VKAPI_CALL vkEnumerateInstanceLayerProperties(uint32_t *count,
                                                                             void *properties) {
    PFN_vkEnumerateInstanceLayerProperties next =
        (PFN_vkEnumerateInstanceLayerProperties)(void *)loader_export(
            "vkEnumerateInstanceLayerProperties");
    return next ? next(count, properties) : -3;
}

__declspec(dllexport) void VKAPI_CALL vkGetDeviceImageMemoryRequirements(
    VkDevice device, const VkDeviceImageMemoryRequirements *info, void *requirements) {
    if (!real_loader()) return;
    hook_vkGetDeviceImageMemoryRequirements(device, info, requirements);
}

__declspec(dllexport) void VKAPI_CALL vkGetDeviceImageSparseMemoryRequirements(
    VkDevice device, const VkDeviceImageMemoryRequirements *info, uint32_t *count,
    void *requirements) {
    if (!real_loader()) return;
    hook_vkGetDeviceImageSparseMemoryRequirements(device, info, count, requirements);
}

/* ------------------------------------------------------------------ */
/* Pipelines: always compiled                                         */

/* FAIL_ON_PIPELINE_COMPILE_REQUIRED (0x100) and EARLY_RETURN_ON_FAILURE (0x200). */
#define PIPELINE_CREATE_RETURN_FLAGS 0x300u

/* The two creation structures, for their sizes; `flags` is at offset 16 in both. */
typedef struct {
    int32_t sType;
    const void *pNext;
    VkFlags flags;
    uint32_t stageCount;
    const void *pStages;
    const void *states[9];
    uint64_t layout;
    uint64_t renderPass;
    uint32_t subpass;
    uint64_t basePipelineHandle;
    int32_t basePipelineIndex;
} GraphicsPipelineCreateInfo;

typedef struct {
    int32_t sType;
    const void *pNext;
    VkFlags flags;
    struct {
        int32_t sType;
        const void *pNext;
        VkFlags flags;
        int32_t stage;
        uint64_t module;
        const char *pName;
        const void *pSpecializationInfo;
    } stage;
    uint64_t layout;
    uint64_t basePipelineHandle;
    int32_t basePipelineIndex;
} ComputePipelineCreateInfo;

typedef VkResult(VKAPI_CALL *PFN_createPipelines)(VkDevice, uint64_t, uint32_t, const void *,
                                                  const void *, uint64_t *);
static volatile LONG g_pipeline_reported;

static VkResult create_pipelines(VkDevice device, uint64_t cache, uint32_t count,
                                 const void *infos, const void *allocator, uint64_t *pipelines,
                                 size_t size, const char *name) {
    PFN_createPipelines next = g_gdpa ? (PFN_createPipelines)(void *)g_gdpa(device, name) : NULL;
    if (!next) return -3;
    int any = 0;
    if (!infos) return next(device, cache, count, infos, allocator, pipelines);
    for (uint32_t i = 0; i < count && !any; i++) {
        const VkFlags flags = *(const VkFlags *)((const char *)infos + i * size + 16);
        any = (flags & PIPELINE_CREATE_RETURN_FLAGS) != 0;
    }
    if (!any) return next(device, cache, count, infos, allocator, pipelines);
    char *copy = (char *)malloc((size_t)count * size);
    if (!copy) return next(device, cache, count, infos, allocator, pipelines);
    memcpy(copy, infos, (size_t)count * size);
    for (uint32_t i = 0; i < count; i++) {
        VkFlags *flags = (VkFlags *)(copy + i * size + 16);
        *flags &= ~PIPELINE_CREATE_RETURN_FLAGS;
    }
    if (InterlockedExchange(&g_pipeline_reported, 1) == 0) {
        fprintf(stderr, "vulkan guard: pipelines asked to return early are compiled instead\n");
        fflush(stderr);
    }
    VkResult result = next(device, cache, count, copy, allocator, pipelines);
    free(copy);
    return result;
}

static VkResult VKAPI_CALL hook_vkCreateGraphicsPipelines(VkDevice device, uint64_t cache,
                                                          uint32_t count, const void *infos,
                                                          const void *allocator,
                                                          uint64_t *pipelines) {
    return create_pipelines(device, cache, count, infos, allocator, pipelines,
                            sizeof(GraphicsPipelineCreateInfo), "vkCreateGraphicsPipelines");
}

static VkResult VKAPI_CALL hook_vkCreateComputePipelines(VkDevice device, uint64_t cache,
                                                         uint32_t count, const void *infos,
                                                         const void *allocator,
                                                         uint64_t *pipelines) {
    return create_pipelines(device, cache, count, infos, allocator, pipelines,
                            sizeof(ComputePipelineCreateInfo), "vkCreateComputePipelines");
}

__declspec(dllexport) VkResult VKAPI_CALL vkCreateGraphicsPipelines(VkDevice device,
                                                                    uint64_t cache,
                                                                    uint32_t count,
                                                                    const void *infos,
                                                                    const void *allocator,
                                                                    uint64_t *pipelines) {
    if (!real_loader()) return -3;
    return hook_vkCreateGraphicsPipelines(device, cache, count, infos, allocator, pipelines);
}

__declspec(dllexport) VkResult VKAPI_CALL vkCreateComputePipelines(VkDevice device,
                                                                   uint64_t cache,
                                                                   uint32_t count,
                                                                   const void *infos,
                                                                   const void *allocator,
                                                                   uint64_t *pipelines) {
    if (!real_loader()) return -3;
    return hook_vkCreateComputePipelines(device, cache, count, infos, allocator, pipelines);
}

static PFN_vkVoidFunction guarded(const char *name) {
    static const struct {
        const char *name;
        PFN_vkVoidFunction function;
    } table[] = {
        {"vkGetInstanceProcAddr", (PFN_vkVoidFunction)(void *)vkGetInstanceProcAddr},
        {"vkGetDeviceProcAddr", (PFN_vkVoidFunction)(void *)vkGetDeviceProcAddr},
        {"vkCreateDevice", (PFN_vkVoidFunction)(void *)vkCreateDevice},
        {"vkDestroyDevice", (PFN_vkVoidFunction)(void *)hook_vkDestroyDevice},
        {"vkCreateGraphicsPipelines", (PFN_vkVoidFunction)(void *)hook_vkCreateGraphicsPipelines},
        {"vkCreateComputePipelines", (PFN_vkVoidFunction)(void *)hook_vkCreateComputePipelines},
        {"vkGetDeviceImageMemoryRequirements",
         (PFN_vkVoidFunction)(void *)hook_vkGetDeviceImageMemoryRequirements},
        {"vkGetDeviceImageMemoryRequirementsKHR",
         (PFN_vkVoidFunction)(void *)hook_vkGetDeviceImageMemoryRequirementsKHR},
        {"vkGetDeviceImageSparseMemoryRequirements",
         (PFN_vkVoidFunction)(void *)hook_vkGetDeviceImageSparseMemoryRequirements},
        {"vkGetDeviceImageSparseMemoryRequirementsKHR",
         (PFN_vkVoidFunction)(void *)hook_vkGetDeviceImageSparseMemoryRequirementsKHR},
        {"vkGetPhysicalDeviceProperties",
         (PFN_vkVoidFunction)(void *)hook_vkGetPhysicalDeviceProperties},
        {"vkGetPhysicalDeviceProperties2",
         (PFN_vkVoidFunction)(void *)hook_vkGetPhysicalDeviceProperties2},
        {"vkGetPhysicalDeviceProperties2KHR",
         (PFN_vkVoidFunction)(void *)hook_vkGetPhysicalDeviceProperties2KHR},
    };
    for (size_t i = 0; i < sizeof table / sizeof table[0]; i++) {
        if (strcmp(name, table[i].name) == 0) return table[i].function;
    }
    return NULL;
}
