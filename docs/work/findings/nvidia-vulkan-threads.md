# NVIDIA's driver for Vulkan loses the card when one thread makes a pipeline and another one submits

Driver 580.159.04 on Linux, with an RTX PRO 6000 Blackwell. Other versions and cards weren't tried.

If a thread is in `vkCreateComputePipelines` while another one is in `vkQueueSubmit` for the same `VkDevice`, work that was submitted sometimes never ends. After about five seconds, `vkWaitForFences` gives `VK_ERROR_DEVICE_LOST`. Vulkan wants a lock for the queue, which there is, and none for making pipelines. The validation layer 1.4.370 with its checks of synchronization says nothing. Three of the kernels that were being made or run when it happened have no loop in their machine code.

Two threads, each of which makes 120 pipelines and submits twice after each of them, all on two processors:

| | Runs that were well |
| --- | --- |
| Nothing but the lock of the queue around `vkQueueSubmit` | 9, and the tenth lost the card |
| A lock of its own around everything that makes a pipeline | 13, and the 14th lost the card |
| The lock of the queue also around everything that makes a pipeline | 120 of 120 |
| The lock of the queue also around `vkCreateComputePipelines` alone | 60 of 60, and 60 of 60 if pipelines are destroyed at once |
| A device for each thread, without any lock in common | 60 of 60 |

It came up in the tests of `mosaic_compute`, where two of them run at once and share a device: 4 of 34 runs lost the card. After one of these four, a second device in the same process never seemed to be ready: a thread of the driver kept a processor busy for five minutes, until the program was ended.

`mosaic_compute` holds the queue while it makes a pipeline: see `Shared::queue` in `mosaic_vulkan`. With a newer driver, somebody could look whether that is still needed.

## The program

The numbers above are from a program with switches for all of these ways. This is the same without them, and has only run with `-DLOCK`, 21 times, all well. Nobody wanted to lose the card once more for it, because that keeps it busy for five seconds. The modules were 120 random functions as kernels.

```c
// Two threads with one VkDevice. Each one makes a pipeline, submits it, copies the results in a second submission, and waits, 120 times.
// vkQueueSubmit has a lock, as Vulkan wants it. With -DLOCK, vkCreateComputePipelines takes the same one, and nothing hangs.
//
//     cc -O2 threads.c -lvulkan -lpthread && ./a.out <module.spv>...
//
// Modules have an entry `mo_main` for 64 items, a uniform buffer of 32 bytes at binding 0, and storage buffers at 1 to 3.
#include <pthread.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <time.h>
#include <unistd.h>
#include <vulkan/vulkan.h>

enum { ROUNDS = 120, ITEMS = 6400, BYTES = ITEMS * 4 };

static VkPhysicalDevice card;
static VkPhysicalDeviceMemoryProperties kinds;
static VkDevice device;
static VkQueue queue;
static uint32_t family;
static pthread_mutex_t lock = PTHREAD_MUTEX_INITIALIZER;
static struct { size_t size; uint32_t *code; } modules[512];
static int module_count;
static double start;

static double now(void) {
  struct timespec t;
  clock_gettime(CLOCK_MONOTONIC, &t);
  return t.tv_sec + t.tv_nsec / 1e9;
}

static void check(VkResult result, const char *what) {
  if (result == VK_SUCCESS) return;
  printf("after %.2f s: %s gives %d\n", now() - start, what, result);
  fflush(stdout);
  _exit(1);
}
#define CHECK(call) check(call, #call)

typedef struct { VkBuffer buffer; VkDeviceMemory memory; uint32_t *words; } Buffer;

static Buffer make(VkDeviceSize size, uint32_t wish) {
  Buffer made = {0};
  VkBufferCreateInfo info = {VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = size,
    .usage = VK_BUFFER_USAGE_TRANSFER_SRC_BIT | VK_BUFFER_USAGE_TRANSFER_DST_BIT | VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT | VK_BUFFER_USAGE_STORAGE_BUFFER_BIT};
  CHECK(vkCreateBuffer(device, &info, 0, &made.buffer));
  VkMemoryRequirements needs;
  vkGetBufferMemoryRequirements(device, made.buffer, &needs);
  uint32_t kind = 0;
  while (!(needs.memoryTypeBits >> kind & 1) || (kinds.memoryTypes[kind].propertyFlags & wish) != wish) kind++;
  VkMemoryAllocateInfo memory = {VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, 0, needs.size < 1 << 20 ? 1 << 20 : needs.size, kind};
  CHECK(vkAllocateMemory(device, &memory, 0, &made.memory));
  CHECK(vkBindBufferMemory(device, made.buffer, made.memory, 0));
  CHECK(vkMapMemory(device, made.memory, 0, VK_WHOLE_SIZE, 0, (void **)&made.words));
  return made;
}

static void drop(Buffer it) {
  vkDestroyBuffer(device, it.buffer, 0);
  vkFreeMemory(device, it.memory, 0);
}

typedef struct { VkCommandPool pool; VkCommandBuffer commands; VkFence fence; } Batch;

static Batch batch(void) {
  Batch made;
  VkCommandPoolCreateInfo pool = {VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .queueFamilyIndex = family};
  CHECK(vkCreateCommandPool(device, &pool, 0, &made.pool));
  VkCommandBufferAllocateInfo commands = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = made.pool, .commandBufferCount = 1};
  CHECK(vkAllocateCommandBuffers(device, &commands, &made.commands));
  VkFenceCreateInfo fence = {VK_STRUCTURE_TYPE_FENCE_CREATE_INFO};
  CHECK(vkCreateFence(device, &fence, 0, &made.fence));
  return made;
}

static void begin(Batch *it) {
  CHECK(vkResetCommandPool(device, it->pool, 0));
  VkCommandBufferBeginInfo info = {VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO, .flags = VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT};
  CHECK(vkBeginCommandBuffer(it->commands, &info));
}

static void after_writes(VkCommandBuffer commands, uint32_t stage, uint32_t access) {
  VkMemoryBarrier barrier = {VK_STRUCTURE_TYPE_MEMORY_BARRIER, 0, VK_ACCESS_SHADER_WRITE_BIT | VK_ACCESS_TRANSFER_WRITE_BIT, access};
  vkCmdPipelineBarrier(commands, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT | VK_PIPELINE_STAGE_TRANSFER_BIT, stage, 0, 1, &barrier, 0, 0, 0, 0);
}

static void submit(Batch *it) {
  CHECK(vkEndCommandBuffer(it->commands));
  CHECK(vkResetFences(device, 1, &it->fence));
  VkSubmitInfo info = {VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &it->commands};
  pthread_mutex_lock(&lock);
  CHECK(vkQueueSubmit(queue, 1, &info, it->fence));
  pthread_mutex_unlock(&lock);
}

static void finish(Batch *it) {
  // First without sleeping.
  double before = now();
  VkResult result;
  do result = vkWaitForFences(device, 1, &it->fence, 1, now() - before < 1e-4 ? 0 : 1000000000);
  while (result == VK_TIMEOUT && now() - before < 20);
  check(result, "vkWaitForFences");
}

static void *work(void *argument) {
  int me = (int)(intptr_t)argument;
  const uint32_t near = VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT | VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT;
  const uint32_t here = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT | VK_MEMORY_PROPERTY_HOST_CACHED_BIT;
  Buffer numbers = make(512, near), back = make(BYTES, here);
  VkDescriptorPoolSize sizes[] = {{VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER, 1}, {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 3}};
  VkDescriptorPoolCreateInfo pool = {VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 1, .poolSizeCount = 2, .pPoolSizes = sizes};
  VkDescriptorPool sets;
  CHECK(vkCreateDescriptorPool(device, &pool, 0, &sets));
  VkQueryPoolCreateInfo query = {VK_STRUCTURE_TYPE_QUERY_POOL_CREATE_INFO, .queryType = VK_QUERY_TYPE_TIMESTAMP, .queryCount = 2};
  VkQueryPool times;
  CHECK(vkCreateQueryPool(device, &query, 0, &times));
  Batch compute = batch(), copy = batch();
  for (int round = 0; round < ROUNDS; round++) {
    int k = (round + me * 37) % module_count;
    VkShaderModuleCreateInfo code = {VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = modules[k].size, .pCode = modules[k].code};
    VkShaderModule module;
    CHECK(vkCreateShaderModule(device, &code, 0, &module));
    VkDescriptorSetLayoutBinding bindings[4];
    for (int i = 0; i < 4; i++)
      bindings[i] = (VkDescriptorSetLayoutBinding){i, i ? VK_DESCRIPTOR_TYPE_STORAGE_BUFFER : VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT};
    VkDescriptorSetLayoutCreateInfo of_set = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = 4, .pBindings = bindings};
    VkDescriptorSetLayout set_layout;
    CHECK(vkCreateDescriptorSetLayout(device, &of_set, 0, &set_layout));
    VkPipelineLayoutCreateInfo of_all = {VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &set_layout};
    VkPipelineLayout layout;
    CHECK(vkCreatePipelineLayout(device, &of_all, 0, &layout));
    VkComputePipelineCreateInfo info = {VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, .layout = layout,
      .stage = {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_COMPUTE_BIT, .module = module, .pName = "mo_main"}};
    VkPipeline pipeline;
#ifdef LOCK
    pthread_mutex_lock(&lock);
#endif
    CHECK(vkCreateComputePipelines(device, 0, 1, &info, 0, &pipeline));
#ifdef LOCK
    pthread_mutex_unlock(&lock);
#endif
    vkDestroyShaderModule(device, module, 0);

    Buffer out = make(BYTES, near), list = make(BYTES, near);
    for (uint32_t i = 0, x = 12345 + round; i < ITEMS; i++) {
      x = x * 1664525 + 1013904223;
      list.words[i] = x ^ x >> 15;
    }
    uint32_t values[8] = {0, ITEMS, 0, 0, round & 1};
    for (int i = 0; i < 8; i++) numbers.words[i] = values[i];
    numbers.words[64] = UINT32_MAX;

    begin(&compute);
    CHECK(vkResetDescriptorPool(device, sets, 0));
    VkDescriptorSetAllocateInfo wanted = {VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, .descriptorPool = sets, .descriptorSetCount = 1, .pSetLayouts = &set_layout};
    VkDescriptorSet set;
    CHECK(vkAllocateDescriptorSets(device, &wanted, &set));
    VkDescriptorBufferInfo parts[4] = {{numbers.buffer, 0, 32}, {numbers.buffer, 256, 4}, {out.buffer, 0, BYTES}, {list.buffer, 0, BYTES}};
    VkWriteDescriptorSet writes[4];
    for (int i = 0; i < 4; i++)
      writes[i] = (VkWriteDescriptorSet){VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = i, .descriptorCount = 1,
        .descriptorType = bindings[i].descriptorType, .pBufferInfo = &parts[i]};
    vkUpdateDescriptorSets(device, 4, writes, 0, 0);
    VkCommandBuffer commands = compute.commands;
    after_writes(commands, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, VK_ACCESS_SHADER_READ_BIT | VK_ACCESS_SHADER_WRITE_BIT);
    vkCmdBindPipeline(commands, VK_PIPELINE_BIND_POINT_COMPUTE, pipeline);
    vkCmdBindDescriptorSets(commands, VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, 1, &set, 0, 0);
    vkCmdResetQueryPool(commands, times, 0, 2);
    vkCmdWriteTimestamp(commands, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, times, 0);
    vkCmdDispatch(commands, ITEMS / 64, 1, 1);
    vkCmdWriteTimestamp(commands, VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT, times, 1);
    after_writes(commands, VK_PIPELINE_STAGE_HOST_BIT, VK_ACCESS_HOST_READ_BIT);
    submit(&compute);

    begin(&copy);
    after_writes(copy.commands, VK_PIPELINE_STAGE_TRANSFER_BIT, VK_ACCESS_TRANSFER_READ_BIT);
    VkBufferCopy all = {0, 0, BYTES};
    vkCmdCopyBuffer(copy.commands, out.buffer, back.buffer, 1, &all);
    after_writes(copy.commands, VK_PIPELINE_STAGE_HOST_BIT, VK_ACCESS_HOST_READ_BIT);
    submit(&copy);

    finish(&compute);
    finish(&copy);
    uint64_t ticks[2];
    CHECK(vkGetQueryPoolResults(device, times, 0, 2, sizeof ticks, ticks, 8, VK_QUERY_RESULT_64_BIT));
    drop(out);
    drop(list);
  }
  return 0;
}

int main(int count, char **names) {
  start = now();
  for (int i = 1; i < count && module_count < 512; i++) {
    FILE *file = fopen(names[i], "rb");
    if (!file) continue;
    modules[module_count].code = malloc(1 << 18);
    modules[module_count].size = fread(modules[module_count].code, 1, 1 << 18, file);
    module_count++;
    fclose(file);
  }
  if (!module_count) return 2;
  VkApplicationInfo program = {VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_2};
  VkInstanceCreateInfo of_instance = {VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &program};
  VkInstance instance;
  CHECK(vkCreateInstance(&of_instance, 0, &instance));
  uint32_t one = 1, some = 8;
  vkEnumeratePhysicalDevices(instance, &one, &card);
  vkGetPhysicalDeviceMemoryProperties(card, &kinds);
  VkQueueFamilyProperties families[8];
  vkGetPhysicalDeviceQueueFamilyProperties(card, &some, families);
  // One that only computes, if there is one.
  for (uint32_t i = 0; i < some; i++) {
    if (!(families[i].queueFlags & VK_QUEUE_COMPUTE_BIT)) continue;
    family = i;
    if (!(families[i].queueFlags & VK_QUEUE_GRAPHICS_BIT)) break;
  }
  float priority = 1;
  VkDeviceQueueCreateInfo of_queue = {VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueFamilyIndex = family, .queueCount = 1, .pQueuePriorities = &priority};
  VkPhysicalDeviceFeatures features = {.robustBufferAccess = 1};
  VkDeviceCreateInfo of_device = {VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .queueCreateInfoCount = 1, .pQueueCreateInfos = &of_queue, .pEnabledFeatures = &features};
  CHECK(vkCreateDevice(card, &of_device, 0, &device));
  vkGetDeviceQueue(device, family, 0, &queue);
  pthread_t threads[2];
  for (intptr_t i = 0; i < 2; i++) pthread_create(&threads[i], 0, work, (void *)i);
  for (int i = 0; i < 2; i++) pthread_join(threads[i], 0);
  printf("well, %.2f s\n", now() - start);
  fflush(stdout);
  _exit(0);
}
```
