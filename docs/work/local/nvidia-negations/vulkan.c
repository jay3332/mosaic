// Runs shaders of vulkan.py with a driver for Vulkan, or prints what the driver says about them:
// cc -O2 -o vulkan vulkan.c -lvulkan
// vulkan ROWS IN.bin OUT.bin x.spv…  binding 0 has the words of IN, and every shader writes ROWS words to binding 1, which OUT gets in the order of the files
// vulkan stats x.spv…                instructions and time as the driver counts them. RADV does that for a card that isn't there: RADV_FORCE_FAMILY=navi21
// CARD is a part of the name of the device.
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <vulkan/vulkan.h>
#define OK(x) do { VkResult r = (x); if (r) { fprintf(stderr, "%s: %d\n", #x, r); exit(1); } } while (0)

static VkPhysicalDevice physical;
static VkDevice device;

static void *read_all(const char *path, size_t *size) {
  FILE *f = fopen(path, "rb");
  if (!f) { perror(path); exit(1); }
  fseek(f, 0, SEEK_END); *size = ftell(f); rewind(f);
  void *data = malloc(*size + 4);
  if (fread(data, 1, *size, f) != *size) exit(1);
  fclose(f);
  return data;
}

static VkBuffer buffer(size_t size, void **at) {
  VkBuffer b;
  OK(vkCreateBuffer(device, &(VkBufferCreateInfo){VK_STRUCTURE_TYPE_BUFFER_CREATE_INFO, .size = size, .usage = VK_BUFFER_USAGE_STORAGE_BUFFER_BIT}, 0, &b));
  VkMemoryRequirements need; vkGetBufferMemoryRequirements(device, b, &need);
  VkPhysicalDeviceMemoryProperties all; vkGetPhysicalDeviceMemoryProperties(physical, &all);
  uint32_t want = VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT | VK_MEMORY_PROPERTY_HOST_COHERENT_BIT, kind = 0;
  while (!((need.memoryTypeBits >> kind & 1) && (all.memoryTypes[kind].propertyFlags & want) == want)) kind++;
  VkDeviceMemory m;
  OK(vkAllocateMemory(device, &(VkMemoryAllocateInfo){VK_STRUCTURE_TYPE_MEMORY_ALLOCATE_INFO, .allocationSize = need.size, .memoryTypeIndex = kind}, 0, &m));
  OK(vkBindBufferMemory(device, b, m, 0));
  OK(vkMapMemory(device, m, 0, VK_WHOLE_SIZE, 0, at));
  return b;
}

static VkPipeline pipeline_of(const char *path, VkPipelineLayout layout, int flags) {
  size_t length; uint32_t *spirv = read_all(path, &length);
  VkShaderModule module;
  OK(vkCreateShaderModule(device, &(VkShaderModuleCreateInfo){VK_STRUCTURE_TYPE_SHADER_MODULE_CREATE_INFO, .codeSize = length, .pCode = spirv}, 0, &module));
  VkPipelineShaderStageCreateInfo stage = {VK_STRUCTURE_TYPE_PIPELINE_SHADER_STAGE_CREATE_INFO, .stage = VK_SHADER_STAGE_COMPUTE_BIT, .module = module, .pName = "main"};
  VkPipeline pipeline;
  OK(vkCreateComputePipelines(device, 0, 1, &(VkComputePipelineCreateInfo){VK_STRUCTURE_TYPE_COMPUTE_PIPELINE_CREATE_INFO, .flags = flags, .stage = stage, .layout = layout}, 0, &pipeline));
  vkDestroyShaderModule(device, module, 0);
  free(spirv);
  return pipeline;
}

int main(int count, char **args) {
  int stats = count > 1 && !strcmp(args[1], "stats");
  if (count < (stats ? 3 : 5)) { fprintf(stderr, "vulkan ROWS IN.bin OUT.bin x.spv… | vulkan stats x.spv…\n"); return 2; }
  VkInstance instance;
  VkApplicationInfo app = {VK_STRUCTURE_TYPE_APPLICATION_INFO, .apiVersion = VK_API_VERSION_1_3};
  OK(vkCreateInstance(&(VkInstanceCreateInfo){VK_STRUCTURE_TYPE_INSTANCE_CREATE_INFO, .pApplicationInfo = &app}, 0, &instance));
  uint32_t n = 16; VkPhysicalDevice found[16];
  vkEnumeratePhysicalDevices(instance, &n, found);
  const char *wanted = getenv("CARD") ? getenv("CARD") : "";
  for (uint32_t i = 0; i < n && !physical; i++) {
    VkPhysicalDeviceProperties p; vkGetPhysicalDeviceProperties(found[i], &p);
    if (strstr(p.deviceName, wanted)) { physical = found[i]; fprintf(stderr, "%s, driver %x\n", p.deviceName, p.driverVersion); }
  }
  if (!physical) { fprintf(stderr, "no such card\n"); return 1; }
  uint32_t families = 16; VkQueueFamilyProperties queues[16]; vkGetPhysicalDeviceQueueFamilyProperties(physical, &families, queues);
  uint32_t family = 0; while (!(queues[family].queueFlags & VK_QUEUE_COMPUTE_BIT)) family++;
  float one = 1; const char *names[] = {"VK_KHR_pipeline_executable_properties"};
  VkPhysicalDevicePipelineExecutablePropertiesFeaturesKHR counts = {VK_STRUCTURE_TYPE_PHYSICAL_DEVICE_PIPELINE_EXECUTABLE_PROPERTIES_FEATURES_KHR, .pipelineExecutableInfo = 1};
  VkDeviceQueueCreateInfo queue_info = {VK_STRUCTURE_TYPE_DEVICE_QUEUE_CREATE_INFO, .queueFamilyIndex = family, .queueCount = 1, .pQueuePriorities = &one};
  OK(vkCreateDevice(physical, &(VkDeviceCreateInfo){VK_STRUCTURE_TYPE_DEVICE_CREATE_INFO, .pNext = stats ? &counts : 0, .queueCreateInfoCount = 1, .pQueueCreateInfos = &queue_info,
                                                    .enabledExtensionCount = stats, .ppEnabledExtensionNames = names}, 0, &device));
  VkDescriptorSetLayoutBinding bindings[2];
  for (int i = 0; i < 2; i++) bindings[i] = (VkDescriptorSetLayoutBinding){i, VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 1, VK_SHADER_STAGE_COMPUTE_BIT};
  VkDescriptorSetLayout set_layout; VkPipelineLayout layout;
  OK(vkCreateDescriptorSetLayout(device, &(VkDescriptorSetLayoutCreateInfo){VK_STRUCTURE_TYPE_DESCRIPTOR_SET_LAYOUT_CREATE_INFO, .bindingCount = 2, .pBindings = bindings}, 0, &set_layout));
  OK(vkCreatePipelineLayout(device, &(VkPipelineLayoutCreateInfo){VK_STRUCTURE_TYPE_PIPELINE_LAYOUT_CREATE_INFO, .setLayoutCount = 1, .pSetLayouts = &set_layout}, 0, &layout));
  if (stats) {
    PFN_vkGetPipelineExecutableStatisticsKHR statistics = (void *)vkGetDeviceProcAddr(device, "vkGetPipelineExecutableStatisticsKHR");
    for (int i = 2; i < count; i++) {
      VkPipelineExecutableStatisticKHR all[64]; uint32_t many = 64;
      for (int k = 0; k < 64; k++) all[k] = (VkPipelineExecutableStatisticKHR){VK_STRUCTURE_TYPE_PIPELINE_EXECUTABLE_STATISTIC_KHR};
      VkPipeline pipeline = pipeline_of(args[i], layout, VK_PIPELINE_CREATE_CAPTURE_STATISTICS_BIT_KHR);
      OK(statistics(device, &(VkPipelineExecutableInfoKHR){VK_STRUCTURE_TYPE_PIPELINE_EXECUTABLE_INFO_KHR, .pipeline = pipeline}, &many, all));
      printf("%s", strrchr(args[i], '/') ? strrchr(args[i], '/') + 1 : args[i]);
      for (uint32_t k = 0; k < many; k++)
        if (!strcmp(all[k].name, "Instructions") || !strcmp(all[k].name, "Latency") || !strcmp(all[k].name, "Inverse Throughput")) printf("  %s %llu", all[k].name, (unsigned long long)all[k].value.u64);
      printf("\n");
      vkDestroyPipeline(device, pipeline, 0);
    }
    return 0;
  }
  uint32_t rows = atoi(args[1]);
  VkQueue queue; vkGetDeviceQueue(device, family, 0, &queue);
  size_t size; uint32_t *words = read_all(args[2], &size), *in, *out;
  VkBuffer both[2] = {buffer(size, (void **)&in), buffer(4 * rows, (void **)&out)};
  memcpy(in, words, size);
  VkDescriptorPool pool; VkDescriptorPoolSize room = {VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, 2};
  OK(vkCreateDescriptorPool(device, &(VkDescriptorPoolCreateInfo){VK_STRUCTURE_TYPE_DESCRIPTOR_POOL_CREATE_INFO, .maxSets = 1, .poolSizeCount = 1, .pPoolSizes = &room}, 0, &pool));
  VkDescriptorSet set;
  OK(vkAllocateDescriptorSets(device, &(VkDescriptorSetAllocateInfo){VK_STRUCTURE_TYPE_DESCRIPTOR_SET_ALLOCATE_INFO, .descriptorPool = pool, .descriptorSetCount = 1, .pSetLayouts = &set_layout}, &set));
  VkWriteDescriptorSet writes[2]; VkDescriptorBufferInfo infos[2];
  for (int i = 0; i < 2; i++) {
    infos[i] = (VkDescriptorBufferInfo){both[i], 0, VK_WHOLE_SIZE};
    writes[i] = (VkWriteDescriptorSet){VK_STRUCTURE_TYPE_WRITE_DESCRIPTOR_SET, .dstSet = set, .dstBinding = i, .descriptorCount = 1, .descriptorType = VK_DESCRIPTOR_TYPE_STORAGE_BUFFER, .pBufferInfo = &infos[i]};
  }
  vkUpdateDescriptorSets(device, 2, writes, 0, 0);
  VkCommandPool commands;
  OK(vkCreateCommandPool(device, &(VkCommandPoolCreateInfo){VK_STRUCTURE_TYPE_COMMAND_POOL_CREATE_INFO, .flags = VK_COMMAND_POOL_CREATE_RESET_COMMAND_BUFFER_BIT, .queueFamilyIndex = family}, 0, &commands));
  VkCommandBuffer c;
  OK(vkAllocateCommandBuffers(device, &(VkCommandBufferAllocateInfo){VK_STRUCTURE_TYPE_COMMAND_BUFFER_ALLOCATE_INFO, .commandPool = commands, .commandBufferCount = 1}, &c));
  FILE *to = fopen(args[3], "wb");
  if (!to) { perror(args[3]); return 1; }
  for (int i = 4; i < count; i++) {
    VkPipeline pipeline = pipeline_of(args[i], layout, 0);
    memset(out, 0xee, 4 * rows);
    OK(vkBeginCommandBuffer(c, &(VkCommandBufferBeginInfo){VK_STRUCTURE_TYPE_COMMAND_BUFFER_BEGIN_INFO}));
    vkCmdBindPipeline(c, VK_PIPELINE_BIND_POINT_COMPUTE, pipeline);
    vkCmdBindDescriptorSets(c, VK_PIPELINE_BIND_POINT_COMPUTE, layout, 0, 1, &set, 0, 0);
    vkCmdDispatch(c, rows, 1, 1);
    OK(vkEndCommandBuffer(c));
    OK(vkQueueSubmit(queue, 1, &(VkSubmitInfo){VK_STRUCTURE_TYPE_SUBMIT_INFO, .commandBufferCount = 1, .pCommandBuffers = &c}, 0));
    OK(vkQueueWaitIdle(queue));
    vkDestroyPipeline(device, pipeline, 0);
    fwrite(out, 4, rows, to);
  }
  return fclose(to) != 0;
}
