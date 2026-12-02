/*
 * Linux: a Vulkan layer that the client asks the engine's Vulkan loader to
 * load (VK_ADD_LAYER_PATH names the folder of its manifest, VK_INSTANCE_LAYERS
 * enables it). Every call is passed on, except one request that games make
 * and that ends badly on the way through the engine.
 *
 * Pipelines asked to return early. A game may ask for a pipeline only if it
 * can be made without compiling shaders (the "fail on compile required"
 * creation flag); the driver then answers VK_PIPELINE_COMPILE_REQUIRED and
 * makes no pipeline. Android's Vulkan driver in the system image still hands
 * the game a pipeline handle for that answer, the game finds a handle where
 * it expects none and stops on its own check. This layer removes the flag
 * (and the "early return on failure" flag that goes with it), so the
 * pipeline is always compiled and the game gets a real one at the first
 * request. The Windows client does the same in its loader library
 * (native/windows/vulkan_guard.c).
 *
 * The engine log gets one line, beginning with "vulkan guard:", the first
 * time a pipeline is compiled instead.
 *
 * Only the few structures of the loader's layer interface that are used are
 * declared here, with the layout of vulkan/vk_layer.h, so the build needs no
 * Vulkan headers.
 */
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#define EXPORT __attribute__((visibility("default")))

typedef int32_t VkResult;
typedef uint32_t VkFlags;
typedef struct VkInstance_T *VkInstance;
typedef struct VkPhysicalDevice_T *VkPhysicalDevice;
typedef struct VkDevice_T *VkDevice;
typedef void (*PFN_vkVoidFunction)(void);
typedef PFN_vkVoidFunction (*PFN_vkGetInstanceProcAddr)(VkInstance, const char *);
typedef PFN_vkVoidFunction (*PFN_vkGetDeviceProcAddr)(VkDevice, const char *);
typedef VkResult (*PFN_vkCreateInstance)(const void *, const void *, VkInstance *);
typedef void (*PFN_vkDestroyInstance)(VkInstance, const void *);
typedef VkResult (*PFN_vkCreateDevice)(VkPhysicalDevice, const void *, const void *, VkDevice *);
typedef void (*PFN_vkDestroyDevice)(VkDevice, const void *);
typedef VkResult (*PFN_createPipelines)(VkDevice, uint64_t, uint32_t, const void *, const void *,
                                        uint64_t *);

#define ERROR_INITIALIZATION_FAILED (-3)
/* VK_STRUCTURE_TYPE_LOADER_INSTANCE_CREATE_INFO and ..._DEVICE_CREATE_INFO. */
#define LOADER_INSTANCE_CREATE_INFO 47
#define LOADER_DEVICE_CREATE_INFO 48
/* VK_LAYER_LINK_INFO */
#define LAYER_LINK_INFO 0

typedef struct Chained {
    int32_t sType;
    const struct Chained *pNext;
} Chained;

/* VkLayerInstanceLink and VkLayerDeviceLink. */
typedef struct InstanceLink {
    struct InstanceLink *pNext;
    PFN_vkGetInstanceProcAddr pfnNextGetInstanceProcAddr;
    PFN_vkVoidFunction pfnNextGetPhysicalDeviceProcAddr;
} InstanceLink;

typedef struct DeviceLink {
    struct DeviceLink *pNext;
    PFN_vkGetInstanceProcAddr pfnNextGetInstanceProcAddr;
    PFN_vkGetDeviceProcAddr pfnNextGetDeviceProcAddr;
} DeviceLink;

/* VkLayerInstanceCreateInfo and VkLayerDeviceCreateInfo: only the union's
 * first member, the link, is read and moved on. */
typedef struct {
    int32_t sType;
    const void *pNext;
    int32_t function;
    union {
        InstanceLink *pLayerInfo;
        void *pointers[2];
    } u;
} LayerInstanceCreateInfo;

typedef struct {
    int32_t sType;
    const void *pNext;
    int32_t function;
    union {
        DeviceLink *pLayerInfo;
        void *pointers[2];
    } u;
} LayerDeviceCreateInfo;

/* The loader gives every instance, physical device and device a table
 * pointer as its first word: the same for an instance and its physical
 * devices. */
static void *key(const void *handle) { return handle ? *(void *const *)handle : NULL; }

/* ------------------------------------------------------------------ */
/* What comes next in the chain, per instance and per device           */

#define SLOTS 64

typedef struct {
    void *key;
    VkInstance instance;
    PFN_vkGetInstanceProcAddr gipa;
} InstanceSlot;

typedef struct {
    void *key;
    PFN_vkGetDeviceProcAddr gdpa;
} DeviceSlot;

static pthread_mutex_t g_lock = PTHREAD_MUTEX_INITIALIZER;
static InstanceSlot g_instances[SLOTS];
static DeviceSlot g_devices[SLOTS];
/* The last ones seen, for a handle that is not in the table (more objects
 * than slots): one chain is the same function for every object of a loader. */
static PFN_vkGetInstanceProcAddr g_last_gipa;
static VkInstance g_last_instance;
static PFN_vkGetDeviceProcAddr g_last_gdpa;

static void remember_instance(VkInstance instance, PFN_vkGetInstanceProcAddr gipa) {
    pthread_mutex_lock(&g_lock);
    g_last_gipa = gipa;
    g_last_instance = instance;
    for (int i = 0; i < SLOTS; i++) {
        if (!g_instances[i].key || g_instances[i].key == key(instance)) {
            g_instances[i].key = key(instance);
            g_instances[i].instance = instance;
            g_instances[i].gipa = gipa;
            break;
        }
    }
    pthread_mutex_unlock(&g_lock);
}

static void forget_instance(VkInstance instance) {
    pthread_mutex_lock(&g_lock);
    for (int i = 0; i < SLOTS; i++) {
        if (g_instances[i].key && g_instances[i].key == key(instance)) g_instances[i].key = NULL;
    }
    pthread_mutex_unlock(&g_lock);
}

/* The instance of `handle` (an instance or a physical device) and what comes
 * after this layer for it. */
static PFN_vkGetInstanceProcAddr instance_next(const void *handle, VkInstance *instance) {
    PFN_vkGetInstanceProcAddr gipa = NULL;
    pthread_mutex_lock(&g_lock);
    for (int i = 0; i < SLOTS && handle; i++) {
        if (g_instances[i].key && g_instances[i].key == key(handle)) {
            gipa = g_instances[i].gipa;
            if (instance) *instance = g_instances[i].instance;
            break;
        }
    }
    if (!gipa) {
        gipa = g_last_gipa;
        if (instance) *instance = g_last_instance;
    }
    pthread_mutex_unlock(&g_lock);
    return gipa;
}

static void remember_device(VkDevice device, PFN_vkGetDeviceProcAddr gdpa) {
    pthread_mutex_lock(&g_lock);
    g_last_gdpa = gdpa;
    for (int i = 0; i < SLOTS; i++) {
        if (!g_devices[i].key || g_devices[i].key == key(device)) {
            g_devices[i].key = key(device);
            g_devices[i].gdpa = gdpa;
            break;
        }
    }
    pthread_mutex_unlock(&g_lock);
}

static void forget_device(VkDevice device) {
    pthread_mutex_lock(&g_lock);
    for (int i = 0; i < SLOTS; i++) {
        if (g_devices[i].key && g_devices[i].key == key(device)) g_devices[i].key = NULL;
    }
    pthread_mutex_unlock(&g_lock);
}

static PFN_vkGetDeviceProcAddr device_next(VkDevice device) {
    PFN_vkGetDeviceProcAddr gdpa = NULL;
    pthread_mutex_lock(&g_lock);
    for (int i = 0; i < SLOTS && device; i++) {
        if (g_devices[i].key && g_devices[i].key == key(device)) {
            gdpa = g_devices[i].gdpa;
            break;
        }
    }
    if (!gdpa) gdpa = g_last_gdpa;
    pthread_mutex_unlock(&g_lock);
    return gdpa;
}

/* The loader's link structure of this call in `chain`. */
static void *find_link(const void *chain, int32_t type) {
    for (const Chained *item = chain; item; item = item->pNext) {
        if (item->sType == type && ((const LayerInstanceCreateInfo *)item)->function == LAYER_LINK_INFO)
            return (void *)item;
    }
    return NULL;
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

_Static_assert(sizeof(GraphicsPipelineCreateInfo) == 144, "VkGraphicsPipelineCreateInfo");
_Static_assert(sizeof(ComputePipelineCreateInfo) == 96, "VkComputePipelineCreateInfo");

static int g_pipeline_reported;

static VkResult create_pipelines(VkDevice device, uint64_t cache, uint32_t count,
                                 const void *infos, const void *allocator, uint64_t *pipelines,
                                 size_t size, const char *name) {
    PFN_vkGetDeviceProcAddr gdpa = device_next(device);
    PFN_createPipelines next = gdpa ? (PFN_createPipelines)gdpa(device, name) : NULL;
    if (!next) return ERROR_INITIALIZATION_FAILED;
    int any = 0;
    if (!infos) return next(device, cache, count, infos, allocator, pipelines);
    for (uint32_t i = 0; i < count && !any; i++) {
        const VkFlags flags = *(const VkFlags *)((const char *)infos + i * size + 16);
        any = (flags & PIPELINE_CREATE_RETURN_FLAGS) != 0;
    }
    if (!any) return next(device, cache, count, infos, allocator, pipelines);
    char *copy = malloc((size_t)count * size);
    if (!copy) return next(device, cache, count, infos, allocator, pipelines);
    memcpy(copy, infos, (size_t)count * size);
    for (uint32_t i = 0; i < count; i++) {
        VkFlags *flags = (VkFlags *)(copy + i * size + 16);
        *flags &= ~PIPELINE_CREATE_RETURN_FLAGS;
    }
    if (!__atomic_exchange_n(&g_pipeline_reported, 1, __ATOMIC_RELAXED)) {
        fprintf(stderr, "vulkan guard: pipelines asked to return early are compiled instead\n");
        fflush(stderr);
    }
    VkResult result = next(device, cache, count, copy, allocator, pipelines);
    free(copy);
    return result;
}

static VkResult layer_CreateGraphicsPipelines(VkDevice device, uint64_t cache, uint32_t count,
                                              const void *infos, const void *allocator,
                                              uint64_t *pipelines) {
    return create_pipelines(device, cache, count, infos, allocator, pipelines,
                            sizeof(GraphicsPipelineCreateInfo), "vkCreateGraphicsPipelines");
}

static VkResult layer_CreateComputePipelines(VkDevice device, uint64_t cache, uint32_t count,
                                             const void *infos, const void *allocator,
                                             uint64_t *pipelines) {
    return create_pipelines(device, cache, count, infos, allocator, pipelines,
                            sizeof(ComputePipelineCreateInfo), "vkCreateComputePipelines");
}

/* ------------------------------------------------------------------ */
/* Instances and devices                                               */

static VkResult layer_CreateInstance(const void *info, const void *allocator,
                                     VkInstance *instance) {
    LayerInstanceCreateInfo *link =
        info ? find_link(((const Chained *)info)->pNext, LOADER_INSTANCE_CREATE_INFO) : NULL;
    if (!link || !link->u.pLayerInfo) return ERROR_INITIALIZATION_FAILED;
    PFN_vkGetInstanceProcAddr gipa = link->u.pLayerInfo->pfnNextGetInstanceProcAddr;
    PFN_vkCreateInstance create = (PFN_vkCreateInstance)gipa(NULL, "vkCreateInstance");
    if (!create) return ERROR_INITIALIZATION_FAILED;
    link->u.pLayerInfo = link->u.pLayerInfo->pNext;
    VkResult result = create(info, allocator, instance);
    if (result == 0 && instance && *instance) remember_instance(*instance, gipa);
    return result;
}

static void layer_DestroyInstance(VkInstance instance, const void *allocator) {
    PFN_vkGetInstanceProcAddr gipa = instance_next(instance, NULL);
    PFN_vkDestroyInstance next =
        gipa ? (PFN_vkDestroyInstance)gipa(instance, "vkDestroyInstance") : NULL;
    if (instance) forget_instance(instance);
    if (next) next(instance, allocator);
}

static VkResult layer_CreateDevice(VkPhysicalDevice physical, const void *info,
                                   const void *allocator, VkDevice *device) {
    LayerDeviceCreateInfo *link =
        info ? find_link(((const Chained *)info)->pNext, LOADER_DEVICE_CREATE_INFO) : NULL;
    if (!link || !link->u.pLayerInfo) return ERROR_INITIALIZATION_FAILED;
    PFN_vkGetInstanceProcAddr gipa = link->u.pLayerInfo->pfnNextGetInstanceProcAddr;
    PFN_vkGetDeviceProcAddr gdpa = link->u.pLayerInfo->pfnNextGetDeviceProcAddr;
    VkInstance instance = NULL;
    instance_next(physical, &instance);
    PFN_vkCreateDevice create = (PFN_vkCreateDevice)gipa(instance, "vkCreateDevice");
    if (!create) return ERROR_INITIALIZATION_FAILED;
    link->u.pLayerInfo = link->u.pLayerInfo->pNext;
    VkResult result = create(physical, info, allocator, device);
    if (result == 0 && device && *device) remember_device(*device, gdpa);
    return result;
}

static void layer_DestroyDevice(VkDevice device, const void *allocator) {
    PFN_vkGetDeviceProcAddr gdpa = device_next(device);
    PFN_vkDestroyDevice next = gdpa ? (PFN_vkDestroyDevice)gdpa(device, "vkDestroyDevice") : NULL;
    if (device) forget_device(device);
    if (next) next(device, allocator);
}

EXPORT PFN_vkVoidFunction vkGetDeviceProcAddr(VkDevice device, const char *name);
EXPORT PFN_vkVoidFunction vkGetInstanceProcAddr(VkInstance instance, const char *name);

/* The functions of this layer that apply to a device. */
static PFN_vkVoidFunction own_device_function(const char *name) {
    if (!strcmp(name, "vkGetDeviceProcAddr")) return (PFN_vkVoidFunction)vkGetDeviceProcAddr;
    if (!strcmp(name, "vkDestroyDevice")) return (PFN_vkVoidFunction)layer_DestroyDevice;
    if (!strcmp(name, "vkCreateGraphicsPipelines"))
        return (PFN_vkVoidFunction)layer_CreateGraphicsPipelines;
    if (!strcmp(name, "vkCreateComputePipelines"))
        return (PFN_vkVoidFunction)layer_CreateComputePipelines;
    return NULL;
}

EXPORT PFN_vkVoidFunction vkGetDeviceProcAddr(VkDevice device, const char *name) {
    if (!name) return NULL;
    PFN_vkGetDeviceProcAddr gdpa = device_next(device);
    PFN_vkVoidFunction next = gdpa ? gdpa(device, name) : NULL;
    PFN_vkVoidFunction own = own_device_function(name);
    /* Offer a replacement only where the next one offers the function. */
    return own && next ? own : next;
}

/* VkNegotiateLayerInterface: how loaders since interface version 2 find the
 * two functions; older ones use the exports. */
typedef struct {
    int32_t sType; /* LAYER_NEGOTIATE_INTERFACE_STRUCT */
    void *pNext;
    uint32_t loaderLayerInterfaceVersion;
    PFN_vkGetInstanceProcAddr pfnGetInstanceProcAddr;
    PFN_vkGetDeviceProcAddr pfnGetDeviceProcAddr;
    PFN_vkVoidFunction pfnGetPhysicalDeviceProcAddr;
} NegotiateLayerInterface;

#define LAYER_NEGOTIATE_INTERFACE_STRUCT 1

EXPORT VkResult vkNegotiateLoaderLayerInterfaceVersion(NegotiateLayerInterface *version) {
    if (!version || version->sType != LAYER_NEGOTIATE_INTERFACE_STRUCT)
        return ERROR_INITIALIZATION_FAILED;
    if (version->loaderLayerInterfaceVersion >= 2) {
        version->pfnGetInstanceProcAddr = vkGetInstanceProcAddr;
        version->pfnGetDeviceProcAddr = vkGetDeviceProcAddr;
        version->pfnGetPhysicalDeviceProcAddr = NULL;
    }
    if (version->loaderLayerInterfaceVersion > 2) version->loaderLayerInterfaceVersion = 2;
    return 0;
}

EXPORT PFN_vkVoidFunction vkGetInstanceProcAddr(VkInstance instance, const char *name) {
    if (!name) return NULL;
    if (!strcmp(name, "vkGetInstanceProcAddr")) return (PFN_vkVoidFunction)vkGetInstanceProcAddr;
    if (!strcmp(name, "vkCreateInstance")) return (PFN_vkVoidFunction)layer_CreateInstance;
    if (!instance) return NULL;
    if (!strcmp(name, "vkDestroyInstance")) return (PFN_vkVoidFunction)layer_DestroyInstance;
    if (!strcmp(name, "vkCreateDevice")) return (PFN_vkVoidFunction)layer_CreateDevice;
    PFN_vkGetInstanceProcAddr gipa = instance_next(instance, NULL);
    PFN_vkVoidFunction next = gipa ? gipa(instance, name) : NULL;
    PFN_vkVoidFunction own = own_device_function(name);
    return own && next ? own : next;
}
