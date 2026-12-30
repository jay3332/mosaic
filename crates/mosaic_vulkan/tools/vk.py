#!/usr/bin/env python3
"""Writes src/vk/names.rs: the parts of Vulkan that Mosaic uses, from its registry.

    python3 -I tools/vk.py <vk.xml>            the registry is in the SDK, as share/vulkan/registry/vk.xml
    python3 -I tools/vk.py --check <vk.xml>    fails if the file isn't what this would write

To use more of Vulkan, add its names here and run this again. The types that they need come along by themselves.
"""
import re
import sys
import textwrap
import xml.etree.ElementTree as xml
from pathlib import Path

FILE = Path(__file__).resolve().parents[1] / "src/vk/names.rs"

# The functions, in tables of those that are found in the same way and exist together.
TABLES = {
    "Global": """
        vkEnumerateInstanceVersion vkEnumerateInstanceLayerProperties vkCreateInstance
    """,
    "OfInstance": """
        vkEnumeratePhysicalDevices vkGetPhysicalDeviceProperties2 vkGetPhysicalDeviceQueueFamilyProperties vkGetPhysicalDeviceMemoryProperties
        vkEnumerateDeviceExtensionProperties vkCreateDevice vkGetDeviceProcAddr vkDestroyInstance
    """,
    "OfDevice": """
        vkDestroyDevice vkGetDeviceQueue vkQueueSubmit
        vkCreateFence vkDestroyFence vkResetFences vkWaitForFences
        vkCreateCommandPool vkDestroyCommandPool vkResetCommandPool vkAllocateCommandBuffers vkBeginCommandBuffer vkEndCommandBuffer
        vkAllocateMemory vkFreeMemory vkMapMemory vkCreateBuffer vkDestroyBuffer vkGetBufferMemoryRequirements vkBindBufferMemory
        vkCmdPipelineBarrier vkCmdCopyBuffer vkCmdFillBuffer
        vkCreateShaderModule vkDestroyShaderModule vkCreatePipelineLayout vkDestroyPipelineLayout vkCreateComputePipelines vkDestroyPipeline
        vkCreateDescriptorSetLayout vkDestroyDescriptorSetLayout vkCreateDescriptorPool vkDestroyDescriptorPool vkResetDescriptorPool
        vkAllocateDescriptorSets vkUpdateDescriptorSets
        vkCreateQueryPool vkDestroyQueryPool vkCmdResetQueryPool vkCmdWriteTimestamp vkGetQueryPoolResults
        vkCmdBindPipeline vkCmdBindDescriptorSets vkCmdDispatch
    """,
    # Only painting needs these, and a card with 1.3.
    "OfPainting": """
        vkCreateImage vkDestroyImage vkGetImageMemoryRequirements vkBindImageMemory vkCreateImageView vkDestroyImageView
        vkCreateSampler vkDestroySampler vkCreateGraphicsPipelines
        vkCmdPipelineBarrier2 vkCmdBeginRendering vkCmdEndRendering vkCmdSetViewport vkCmdSetScissor
        vkCmdBindVertexBuffers vkCmdBindIndexBuffer vkCmdDraw vkCmdDrawIndexed
        vkCmdCopyImage vkCmdBlitImage vkCmdCopyBufferToImage vkCmdCopyImageToBuffer
    """,
    "OfDebugUtils": "vkCreateDebugUtilsMessengerEXT vkDestroyDebugUtilsMessengerEXT",
}
# Structures that no function names, because they go behind others.
STRUCTURES = """
    VkPhysicalDeviceDriverProperties VkPhysicalDeviceFloatControlsProperties VkPhysicalDeviceMaintenance3Properties VkValidationFeaturesEXT
    VkPhysicalDeviceVulkan13Features VkPipelineRenderingCreateInfo
"""
CONSTANTS = """
    VK_SUCCESS VK_TIMEOUT VK_INCOMPLETE
    VK_ERROR_OUT_OF_HOST_MEMORY VK_ERROR_OUT_OF_DEVICE_MEMORY VK_ERROR_DEVICE_LOST VK_ERROR_TOO_MANY_OBJECTS
    VK_WHOLE_SIZE VK_QUEUE_FAMILY_IGNORED VK_PHYSICAL_DEVICE_TYPE_CPU VK_DRIVER_ID_NVIDIA_PROPRIETARY
    VK_QUEUE_GRAPHICS_BIT VK_QUEUE_COMPUTE_BIT
    VK_MEMORY_PROPERTY_DEVICE_LOCAL_BIT VK_MEMORY_PROPERTY_HOST_VISIBLE_BIT VK_MEMORY_PROPERTY_HOST_COHERENT_BIT
    VK_MEMORY_PROPERTY_HOST_CACHED_BIT
    VK_BUFFER_USAGE_TRANSFER_SRC_BIT VK_BUFFER_USAGE_TRANSFER_DST_BIT VK_BUFFER_USAGE_UNIFORM_BUFFER_BIT VK_BUFFER_USAGE_STORAGE_BUFFER_BIT
    VK_BUFFER_USAGE_INDEX_BUFFER_BIT VK_BUFFER_USAGE_VERTEX_BUFFER_BIT
    VK_COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT
    VK_PIPELINE_STAGE_TOP_OF_PIPE_BIT VK_PIPELINE_STAGE_COMPUTE_SHADER_BIT VK_PIPELINE_STAGE_TRANSFER_BIT VK_PIPELINE_STAGE_HOST_BIT
    VK_PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT
    VK_ACCESS_SHADER_READ_BIT VK_ACCESS_SHADER_WRITE_BIT VK_ACCESS_TRANSFER_READ_BIT VK_ACCESS_TRANSFER_WRITE_BIT VK_ACCESS_HOST_READ_BIT
    VK_SHADER_STAGE_COMPUTE_BIT VK_PIPELINE_BIND_POINT_COMPUTE
    VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER VK_DESCRIPTOR_TYPE_STORAGE_BUFFER
    VK_QUERY_TYPE_TIMESTAMP VK_QUERY_RESULT_64_BIT
    VK_FORMAT_R8_UNORM VK_FORMAT_R8G8B8A8_UNORM VK_FORMAT_R16_SINT VK_FORMAT_R32_UINT VK_FORMAT_R32_SFLOAT VK_FORMAT_R16G16B16A16_SFLOAT
    VK_FORMAT_R32G32B32A32_SFLOAT VK_FORMAT_D32_SFLOAT
    VK_IMAGE_TYPE_2D VK_IMAGE_VIEW_TYPE_2D VK_IMAGE_ASPECT_COLOR_BIT VK_IMAGE_ASPECT_DEPTH_BIT
    VK_IMAGE_USAGE_TRANSFER_SRC_BIT VK_IMAGE_USAGE_TRANSFER_DST_BIT VK_IMAGE_USAGE_SAMPLED_BIT VK_IMAGE_USAGE_COLOR_ATTACHMENT_BIT
    VK_IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT
    VK_IMAGE_LAYOUT_UNDEFINED VK_IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL VK_IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL VK_IMAGE_LAYOUT_READ_ONLY_OPTIMAL
    VK_IMAGE_LAYOUT_ATTACHMENT_OPTIMAL
    VK_PIPELINE_STAGE_2_VERTEX_INPUT_BIT VK_PIPELINE_STAGE_2_VERTEX_SHADER_BIT VK_PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT
    VK_PIPELINE_STAGE_2_EARLY_FRAGMENT_TESTS_BIT VK_PIPELINE_STAGE_2_LATE_FRAGMENT_TESTS_BIT VK_PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT
    VK_PIPELINE_STAGE_2_ALL_TRANSFER_BIT VK_PIPELINE_STAGE_2_HOST_BIT
    VK_ACCESS_2_INDEX_READ_BIT VK_ACCESS_2_VERTEX_ATTRIBUTE_READ_BIT VK_ACCESS_2_SHADER_SAMPLED_READ_BIT VK_ACCESS_2_COLOR_ATTACHMENT_READ_BIT
    VK_ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT VK_ACCESS_2_DEPTH_STENCIL_ATTACHMENT_READ_BIT VK_ACCESS_2_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT
    VK_ACCESS_2_TRANSFER_READ_BIT VK_ACCESS_2_TRANSFER_WRITE_BIT VK_ACCESS_2_HOST_READ_BIT
    VK_ATTACHMENT_LOAD_OP_LOAD VK_ATTACHMENT_LOAD_OP_CLEAR VK_ATTACHMENT_LOAD_OP_DONT_CARE VK_RESOLVE_MODE_AVERAGE_BIT
    VK_FILTER_LINEAR VK_SAMPLER_MIPMAP_MODE_LINEAR
    VK_SAMPLER_ADDRESS_MODE_REPEAT VK_SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT VK_SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE
    VK_SHADER_STAGE_VERTEX_BIT VK_SHADER_STAGE_FRAGMENT_BIT VK_PIPELINE_BIND_POINT_GRAPHICS
    VK_DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER VK_DESCRIPTOR_TYPE_UNIFORM_BUFFER_DYNAMIC
    VK_VERTEX_INPUT_RATE_INSTANCE VK_PRIMITIVE_TOPOLOGY_LINE_LIST VK_PRIMITIVE_TOPOLOGY_TRIANGLE_LIST VK_PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP
    VK_CULL_MODE_FRONT_BIT VK_CULL_MODE_BACK_BIT VK_FRONT_FACE_COUNTER_CLOCKWISE VK_COMPARE_OP_LESS
    VK_BLEND_FACTOR_ZERO VK_BLEND_FACTOR_ONE VK_BLEND_FACTOR_SRC_COLOR VK_BLEND_FACTOR_ONE_MINUS_SRC_COLOR
    VK_BLEND_FACTOR_ONE_MINUS_SRC_ALPHA
    VK_DYNAMIC_STATE_VIEWPORT VK_DYNAMIC_STATE_SCISSOR VK_INDEX_TYPE_UINT16 VK_INDEX_TYPE_UINT32
    VK_DEBUG_UTILS_MESSAGE_SEVERITY_WARNING_BIT_EXT VK_DEBUG_UTILS_MESSAGE_SEVERITY_ERROR_BIT_EXT
    VK_DEBUG_UTILS_MESSAGE_TYPE_VALIDATION_BIT_EXT VK_DEBUG_UTILS_MESSAGE_TYPE_PERFORMANCE_BIT_EXT
    VK_VALIDATION_FEATURE_ENABLE_SYNCHRONIZATION_VALIDATION_EXT
"""

RUST = {
    "char": "c_char", "float": "f32", "double": "f64", "int32_t": "i32", "uint8_t": "u8", "uint16_t": "u16", "uint32_t": "u32",
    "int64_t": "i64", "uint64_t": "u64", "size_t": "usize", "void": "c_void",
    "VkBool32": "u32", "VkDeviceSize": "u64", "VkFlags": "u32", "VkFlags64": "u64", "VkSampleMask": "u32",
    "PFN_vkVoidFunction": "*const c_void",
    # Nobody looks into these.
    "VkAllocationCallbacks": "c_void", "VkDebugUtilsLabelEXT": "c_void", "VkDebugUtilsObjectNameInfoEXT": "c_void",
}
WIDTH = 150


def ours(element):
    """Whether this is Vulkan, and not only its sister for things where safety is critical."""
    return "vulkan" in element.get("api", "vulkan").split(",")


def snake(name):
    name = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", name)
    name = re.sub(r"([A-Z]+)([A-Z][a-z])", r"\1_\2", name).lower()
    return "ty" if name == "type" else name


class Registry:
    def __init__(self, path):
        root = xml.parse(path).getroot()
        self.types, self.commands, self.numbers = {}, {}, {}
        for element in filter(ours, root.iterfind("types/type")):
            self.types[element.get("name") or element.findtext("name") or element.findtext("proto/name")] = element
        for element in filter(ours, root.iterfind("commands/command")):
            self.commands[element.get("name") or element.findtext("proto/name")] = element
        for group in root.iterfind("enums"):
            for element in filter(ours, group.iterfind("enum")):
                self.note(element, group.get("name"), 0)
        blocks = [(block, 0) for block in root.iterfind("feature")]
        blocks += [(block, int(block.get("number"))) for block in root.iterfind("extensions/extension")]
        for block, number in blocks:
            for element in filter(ours, block.iterfind("require/enum[@extends]")):
                self.note(element, element.get("extends"), number)
        self.version = "1.4." + "".join(self.types["VK_HEADER_VERSION"].itertext()).split()[-1]

    def note(self, element, group, extension):
        """Notes the type and the number of a constant."""
        name, value = element.get("name"), element.get("value")
        if element.get("bitpos"):
            value = 1 << int(element.get("bitpos"))
        elif element.get("offset"):
            extension = int(element.get("extnumber", extension))
            value = 1_000_000_000 + (extension - 1) * 1000 + int(element.get("offset"))
            value *= -1 if element.get("dir") == "-" else 1
        elif value in ("(~0U)", "(~0ULL)"):
            value = 2 ** (32 if value == "(~0U)" else 64) - 1
        elif value is not None and re.fullmatch(r"-?\w+", value):
            value = int(value, 0)
        else:
            return  # Another name, a text, or a number that nobody has needed yet.
        self.numbers.setdefault(name, (element.get("type") or group, value))

    def of_group(self, group):
        """The type of the constants of a group."""
        if group in RUST:
            return RUST[group]
        return "u64" if "FlagBits2" in group else "u32" if "FlagBits" in group else "i32"


class Writer:
    def __init__(self, registry):
        self.registry = registry
        self.handles, self.structures, self.done = [], [], set()

    def named(self, name):
        """The type with this name, which is written too if that isn't done yet."""
        if name in RUST:
            return RUST[name]
        element = self.registry.types[name]
        if element.get("alias"):
            return self.named(element.get("alias"))
        category, short = element.get("category"), name.removeprefix("Vk")
        if category == "bitmask":
            return RUST[element.findtext("type")]
        if category == "enum":
            return self.registry.of_group(name)
        if category == "funcpointer":
            return self.function(element)
        if name not in self.done:
            self.done.add(name)
            if category == "handle":
                self.handles.append(f"    {short}({'usize' if element.findtext('type') == 'VK_DEFINE_HANDLE' else 'u64'});")
            else:
                self.structures.append(self.structure(element, f"{category} {short}"))
        return short

    def function(self, element):
        """A function that Vulkan calls."""
        params = ", ".join(self.typed(param) for param in element.iterfind("param"))
        return f'Option<unsafe extern "system" fn({params}){self.result(element)}>'

    def result(self, element):
        ty = self.typed(element.find("proto"))
        return "" if ty == "c_void" else f" -> {ty}"

    def typed(self, element):
        """The type of a parameter, a member or a result."""
        ty = self.named(element.findtext("type"))
        # `const char* const*` has a `const` in front of the type, and stars with another behind it.
        behind = element.find("type").tail or ""
        constant = "const" in (element.text or "")
        for star in re.findall(r"(?:const\s*)?\*", behind):
            ty = f"{'*const' if constant or 'const' in star else '*mut'} {ty}"
            constant = False
        name = element.find("name")
        sizes = "".join([name.tail or "", *(e.text + (e.tail or "") for e in element.iterfind("enum"))])
        if ":" in sizes:
            sys.exit(f"{name.text} shares a number with others, which this doesn't know yet")
        for size in reversed(re.findall(r"\[(\w+)\]", sizes)):
            size = size if size.isdigit() else self.registry.numbers[size][1]
            ty = f"[{ty}; {size}]" if element.tag == "member" else f"*const {ty}"
        return ty

    def structure(self, element, head):
        """A structure or a union, with the number for its first member if it has one."""
        members = list(filter(ours, element.iterfind("member")))
        text = [f"{snake(member.findtext('name'))}: {self.typed(member)}," for member in members]
        if members[0].findtext("name") == "sType":
            head += f" = {self.registry.numbers[members[0].get('values')][1]}"
        line = f"    {head} {{ {' '.join(text)[:-1]} }}"
        if len(line) <= WIDTH:
            return line
        # No type is broken.
        text = " ".join(member.replace(" ", "\0") for member in text)
        text = textwrap.fill(text, WIDTH, initial_indent=" " * 8, subsequent_indent=" " * 8, break_long_words=False, break_on_hyphens=False)
        return f"    {head} {{\n{text}\n    }}".replace("\0", " ")

    def text(self):
        constants, tables = [], []
        for name in CONSTANTS.split():
            group, value = self.registry.numbers[name]
            ty = self.registry.of_group(group)
            constants.append(f"pub const {name.removeprefix('VK_')}: {ty} = {value if ty == 'i32' or value < 10 else hex(value)};")
        for table, names in TABLES.items():
            tables.append(f"    {table} {{")
            for name in names.split():
                command = self.registry.commands[name]
                params = ", ".join(self.typed(param) for param in filter(ours, command.iterfind("param")))
                tables.append(f"        {name}({params}){self.result(command)};")
            tables.append("    }")
        for name in STRUCTURES.split():
            self.named(name)
        return "\n".join([
            f"//! Written by `tools/vk.py` from the registry of Vulkan {self.registry.version}. Change the names there, and not this file.",
            "//!",
            "//! The registry is Copyright 2015-2026 The Khronos Group Inc., Apache-2.0 OR MIT.",
            "",
            "use std::ffi::{c_char, c_void};",
            "",
            *constants,
            "",
            "handles! {", *self.handles, "}",
            "",
            "structures! {", *self.structures, "}",
            "",
            "tables! {", *tables, "}",
            "",
        ])


def main():
    paths = [argument for argument in sys.argv[1:] if argument != "--check"]
    if len(paths) != 1:
        sys.exit(__doc__)
    text = Writer(Registry(paths[0])).text()
    if len(paths) == len(sys.argv) - 1:
        FILE.write_text(text)
    elif text != FILE.read_text():
        sys.exit(f"{FILE} isn't what the registry of this version gives")


main()
