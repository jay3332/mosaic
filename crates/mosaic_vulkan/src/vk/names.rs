//! Written by `tools/vk.py` from the registry of Vulkan 1.4.370. Change the names there, and not this file.
//!
//! The registry is Copyright 2015-2026 The Khronos Group Inc., Apache-2.0 OR MIT.

use std::ffi::{c_char, c_void};

pub const SUCCESS: i32 = 0;
pub const TIMEOUT: i32 = 2;
pub const INCOMPLETE: i32 = 5;
pub const ERROR_OUT_OF_HOST_MEMORY: i32 = -1;
pub const ERROR_OUT_OF_DEVICE_MEMORY: i32 = -2;
pub const ERROR_DEVICE_LOST: i32 = -4;
pub const ERROR_TOO_MANY_OBJECTS: i32 = -10;
pub const WHOLE_SIZE: u64 = 0xffffffffffffffff;
pub const QUEUE_FAMILY_IGNORED: u32 = 0xffffffff;
pub const PHYSICAL_DEVICE_TYPE_CPU: i32 = 4;
pub const DRIVER_ID_NVIDIA_PROPRIETARY: i32 = 4;
pub const QUEUE_GRAPHICS_BIT: u32 = 1;
pub const QUEUE_COMPUTE_BIT: u32 = 2;
pub const MEMORY_PROPERTY_DEVICE_LOCAL_BIT: u32 = 1;
pub const MEMORY_PROPERTY_HOST_VISIBLE_BIT: u32 = 2;
pub const MEMORY_PROPERTY_HOST_COHERENT_BIT: u32 = 4;
pub const MEMORY_PROPERTY_HOST_CACHED_BIT: u32 = 8;
pub const BUFFER_USAGE_TRANSFER_SRC_BIT: u32 = 1;
pub const BUFFER_USAGE_TRANSFER_DST_BIT: u32 = 2;
pub const BUFFER_USAGE_UNIFORM_BUFFER_BIT: u32 = 0x10;
pub const BUFFER_USAGE_STORAGE_BUFFER_BIT: u32 = 0x20;
pub const BUFFER_USAGE_INDEX_BUFFER_BIT: u32 = 0x40;
pub const BUFFER_USAGE_VERTEX_BUFFER_BIT: u32 = 0x80;
pub const COMMAND_BUFFER_USAGE_ONE_TIME_SUBMIT_BIT: u32 = 1;
pub const PIPELINE_STAGE_TOP_OF_PIPE_BIT: u32 = 1;
pub const PIPELINE_STAGE_COMPUTE_SHADER_BIT: u32 = 0x800;
pub const PIPELINE_STAGE_TRANSFER_BIT: u32 = 0x1000;
pub const PIPELINE_STAGE_HOST_BIT: u32 = 0x4000;
pub const PIPELINE_STAGE_BOTTOM_OF_PIPE_BIT: u32 = 0x2000;
pub const ACCESS_SHADER_READ_BIT: u32 = 0x20;
pub const ACCESS_SHADER_WRITE_BIT: u32 = 0x40;
pub const ACCESS_TRANSFER_READ_BIT: u32 = 0x800;
pub const ACCESS_TRANSFER_WRITE_BIT: u32 = 0x1000;
pub const ACCESS_HOST_READ_BIT: u32 = 0x2000;
pub const SHADER_STAGE_COMPUTE_BIT: u32 = 0x20;
pub const PIPELINE_BIND_POINT_COMPUTE: i32 = 1;
pub const DESCRIPTOR_TYPE_UNIFORM_BUFFER: i32 = 6;
pub const DESCRIPTOR_TYPE_STORAGE_BUFFER: i32 = 7;
pub const QUERY_TYPE_TIMESTAMP: i32 = 2;
pub const QUERY_RESULT_64_BIT: u32 = 1;
pub const FORMAT_R8_UNORM: i32 = 9;
pub const FORMAT_R8G8B8A8_UNORM: i32 = 37;
pub const FORMAT_R16_SINT: i32 = 75;
pub const FORMAT_R32_UINT: i32 = 98;
pub const FORMAT_R32_SFLOAT: i32 = 100;
pub const FORMAT_R16G16B16A16_SFLOAT: i32 = 97;
pub const FORMAT_R32G32B32A32_SFLOAT: i32 = 109;
pub const FORMAT_D32_SFLOAT: i32 = 126;
pub const IMAGE_TYPE_2D: i32 = 1;
pub const IMAGE_VIEW_TYPE_2D: i32 = 1;
pub const IMAGE_ASPECT_COLOR_BIT: u32 = 1;
pub const IMAGE_ASPECT_DEPTH_BIT: u32 = 2;
pub const IMAGE_USAGE_TRANSFER_SRC_BIT: u32 = 1;
pub const IMAGE_USAGE_TRANSFER_DST_BIT: u32 = 2;
pub const IMAGE_USAGE_SAMPLED_BIT: u32 = 4;
pub const IMAGE_USAGE_COLOR_ATTACHMENT_BIT: u32 = 0x10;
pub const IMAGE_USAGE_DEPTH_STENCIL_ATTACHMENT_BIT: u32 = 0x20;
pub const IMAGE_LAYOUT_UNDEFINED: i32 = 0;
pub const IMAGE_LAYOUT_TRANSFER_SRC_OPTIMAL: i32 = 6;
pub const IMAGE_LAYOUT_TRANSFER_DST_OPTIMAL: i32 = 7;
pub const IMAGE_LAYOUT_READ_ONLY_OPTIMAL: i32 = 1000314000;
pub const IMAGE_LAYOUT_ATTACHMENT_OPTIMAL: i32 = 1000314001;
pub const PIPELINE_STAGE_2_VERTEX_INPUT_BIT: u64 = 4;
pub const PIPELINE_STAGE_2_VERTEX_SHADER_BIT: u64 = 8;
pub const PIPELINE_STAGE_2_FRAGMENT_SHADER_BIT: u64 = 0x80;
pub const PIPELINE_STAGE_2_EARLY_FRAGMENT_TESTS_BIT: u64 = 0x100;
pub const PIPELINE_STAGE_2_LATE_FRAGMENT_TESTS_BIT: u64 = 0x200;
pub const PIPELINE_STAGE_2_COLOR_ATTACHMENT_OUTPUT_BIT: u64 = 0x400;
pub const PIPELINE_STAGE_2_ALL_TRANSFER_BIT: u64 = 0x1000;
pub const PIPELINE_STAGE_2_HOST_BIT: u64 = 0x4000;
pub const ACCESS_2_INDEX_READ_BIT: u64 = 2;
pub const ACCESS_2_VERTEX_ATTRIBUTE_READ_BIT: u64 = 4;
pub const ACCESS_2_SHADER_SAMPLED_READ_BIT: u64 = 0x100000000;
pub const ACCESS_2_COLOR_ATTACHMENT_READ_BIT: u64 = 0x80;
pub const ACCESS_2_COLOR_ATTACHMENT_WRITE_BIT: u64 = 0x100;
pub const ACCESS_2_DEPTH_STENCIL_ATTACHMENT_READ_BIT: u64 = 0x200;
pub const ACCESS_2_DEPTH_STENCIL_ATTACHMENT_WRITE_BIT: u64 = 0x400;
pub const ACCESS_2_TRANSFER_READ_BIT: u64 = 0x800;
pub const ACCESS_2_TRANSFER_WRITE_BIT: u64 = 0x1000;
pub const ACCESS_2_HOST_READ_BIT: u64 = 0x2000;
pub const ATTACHMENT_LOAD_OP_LOAD: i32 = 0;
pub const ATTACHMENT_LOAD_OP_CLEAR: i32 = 1;
pub const ATTACHMENT_LOAD_OP_DONT_CARE: i32 = 2;
pub const RESOLVE_MODE_AVERAGE_BIT: u32 = 2;
pub const FILTER_LINEAR: i32 = 1;
pub const SAMPLER_MIPMAP_MODE_LINEAR: i32 = 1;
pub const SAMPLER_ADDRESS_MODE_REPEAT: i32 = 0;
pub const SAMPLER_ADDRESS_MODE_MIRRORED_REPEAT: i32 = 1;
pub const SAMPLER_ADDRESS_MODE_CLAMP_TO_EDGE: i32 = 2;
pub const SHADER_STAGE_VERTEX_BIT: u32 = 1;
pub const SHADER_STAGE_FRAGMENT_BIT: u32 = 0x10;
pub const PIPELINE_BIND_POINT_GRAPHICS: i32 = 0;
pub const DESCRIPTOR_TYPE_COMBINED_IMAGE_SAMPLER: i32 = 1;
pub const DESCRIPTOR_TYPE_UNIFORM_BUFFER_DYNAMIC: i32 = 8;
pub const VERTEX_INPUT_RATE_INSTANCE: i32 = 1;
pub const PRIMITIVE_TOPOLOGY_LINE_LIST: i32 = 1;
pub const PRIMITIVE_TOPOLOGY_TRIANGLE_LIST: i32 = 3;
pub const PRIMITIVE_TOPOLOGY_TRIANGLE_STRIP: i32 = 4;
pub const CULL_MODE_FRONT_BIT: u32 = 1;
pub const CULL_MODE_BACK_BIT: u32 = 2;
pub const FRONT_FACE_COUNTER_CLOCKWISE: i32 = 0;
pub const COMPARE_OP_LESS: i32 = 1;
pub const BLEND_FACTOR_ZERO: i32 = 0;
pub const BLEND_FACTOR_ONE: i32 = 1;
pub const BLEND_FACTOR_SRC_COLOR: i32 = 2;
pub const BLEND_FACTOR_ONE_MINUS_SRC_COLOR: i32 = 3;
pub const BLEND_FACTOR_ONE_MINUS_SRC_ALPHA: i32 = 7;
pub const DYNAMIC_STATE_VIEWPORT: i32 = 0;
pub const DYNAMIC_STATE_SCISSOR: i32 = 1;
pub const INDEX_TYPE_UINT16: i32 = 0;
pub const INDEX_TYPE_UINT32: i32 = 1;
pub const DEBUG_UTILS_MESSAGE_SEVERITY_WARNING_BIT_EXT: u32 = 0x100;
pub const DEBUG_UTILS_MESSAGE_SEVERITY_ERROR_BIT_EXT: u32 = 0x1000;
pub const DEBUG_UTILS_MESSAGE_TYPE_VALIDATION_BIT_EXT: u32 = 2;
pub const DEBUG_UTILS_MESSAGE_TYPE_PERFORMANCE_BIT_EXT: u32 = 4;
pub const VALIDATION_FEATURE_ENABLE_SYNCHRONIZATION_VALIDATION_EXT: i32 = 4;

handles! {
    Instance(usize);
    PhysicalDevice(usize);
    Device(usize);
    Queue(usize);
    Semaphore(u64);
    CommandBuffer(usize);
    Fence(u64);
    CommandPool(u64);
    RenderPass(u64);
    Framebuffer(u64);
    DeviceMemory(u64);
    Buffer(u64);
    Image(u64);
    ShaderModule(u64);
    DescriptorSetLayout(u64);
    PipelineLayout(u64);
    PipelineCache(u64);
    Pipeline(u64);
    Sampler(u64);
    DescriptorPool(u64);
    DescriptorSet(u64);
    ImageView(u64);
    BufferView(u64);
    QueryPool(u64);
    DebugUtilsMessengerEXT(u64);
}

structures! {
    struct LayerProperties { layer_name: [c_char; 256], spec_version: u32, implementation_version: u32, description: [c_char; 256] }
    struct ApplicationInfo = 0 {
        s_type: i32, p_next: *const c_void, p_application_name: *const c_char, application_version: u32, p_engine_name: *const c_char,
        engine_version: u32, api_version: u32,
    }
    struct InstanceCreateInfo = 1 {
        s_type: i32, p_next: *const c_void, flags: u32, p_application_info: *const ApplicationInfo, enabled_layer_count: u32,
        pp_enabled_layer_names: *const *const c_char, enabled_extension_count: u32, pp_enabled_extension_names: *const *const c_char,
    }
    struct PhysicalDeviceLimits {
        max_image_dimension1_d: u32, max_image_dimension2_d: u32, max_image_dimension3_d: u32, max_image_dimension_cube: u32,
        max_image_array_layers: u32, max_texel_buffer_elements: u32, max_uniform_buffer_range: u32, max_storage_buffer_range: u32,
        max_push_constants_size: u32, max_memory_allocation_count: u32, max_sampler_allocation_count: u32, buffer_image_granularity: u64,
        sparse_address_space_size: u64, max_bound_descriptor_sets: u32, max_per_stage_descriptor_samplers: u32,
        max_per_stage_descriptor_uniform_buffers: u32, max_per_stage_descriptor_storage_buffers: u32, max_per_stage_descriptor_sampled_images: u32,
        max_per_stage_descriptor_storage_images: u32, max_per_stage_descriptor_input_attachments: u32, max_per_stage_resources: u32,
        max_descriptor_set_samplers: u32, max_descriptor_set_uniform_buffers: u32, max_descriptor_set_uniform_buffers_dynamic: u32,
        max_descriptor_set_storage_buffers: u32, max_descriptor_set_storage_buffers_dynamic: u32, max_descriptor_set_sampled_images: u32,
        max_descriptor_set_storage_images: u32, max_descriptor_set_input_attachments: u32, max_vertex_input_attributes: u32,
        max_vertex_input_bindings: u32, max_vertex_input_attribute_offset: u32, max_vertex_input_binding_stride: u32,
        max_vertex_output_components: u32, max_tessellation_generation_level: u32, max_tessellation_patch_size: u32,
        max_tessellation_control_per_vertex_input_components: u32, max_tessellation_control_per_vertex_output_components: u32,
        max_tessellation_control_per_patch_output_components: u32, max_tessellation_control_total_output_components: u32,
        max_tessellation_evaluation_input_components: u32, max_tessellation_evaluation_output_components: u32, max_geometry_shader_invocations: u32,
        max_geometry_input_components: u32, max_geometry_output_components: u32, max_geometry_output_vertices: u32,
        max_geometry_total_output_components: u32, max_fragment_input_components: u32, max_fragment_output_attachments: u32,
        max_fragment_dual_src_attachments: u32, max_fragment_combined_output_resources: u32, max_compute_shared_memory_size: u32,
        max_compute_work_group_count: [u32; 3], max_compute_work_group_invocations: u32, max_compute_work_group_size: [u32; 3],
        sub_pixel_precision_bits: u32, sub_texel_precision_bits: u32, mipmap_precision_bits: u32, max_draw_indexed_index_value: u32,
        max_draw_indirect_count: u32, max_sampler_lod_bias: f32, max_sampler_anisotropy: f32, max_viewports: u32, max_viewport_dimensions: [u32; 2],
        viewport_bounds_range: [f32; 2], viewport_sub_pixel_bits: u32, min_memory_map_alignment: usize, min_texel_buffer_offset_alignment: u64,
        min_uniform_buffer_offset_alignment: u64, min_storage_buffer_offset_alignment: u64, min_texel_offset: i32, max_texel_offset: u32,
        min_texel_gather_offset: i32, max_texel_gather_offset: u32, min_interpolation_offset: f32, max_interpolation_offset: f32,
        sub_pixel_interpolation_offset_bits: u32, max_framebuffer_width: u32, max_framebuffer_height: u32, max_framebuffer_layers: u32,
        framebuffer_color_sample_counts: u32, framebuffer_depth_sample_counts: u32, framebuffer_stencil_sample_counts: u32,
        framebuffer_no_attachments_sample_counts: u32, max_color_attachments: u32, sampled_image_color_sample_counts: u32,
        sampled_image_integer_sample_counts: u32, sampled_image_depth_sample_counts: u32, sampled_image_stencil_sample_counts: u32,
        storage_image_sample_counts: u32, max_sample_mask_words: u32, timestamp_compute_and_graphics: u32, timestamp_period: f32,
        max_clip_distances: u32, max_cull_distances: u32, max_combined_clip_and_cull_distances: u32, discrete_queue_priorities: u32,
        point_size_range: [f32; 2], line_width_range: [f32; 2], point_size_granularity: f32, line_width_granularity: f32, strict_lines: u32,
        standard_sample_locations: u32, optimal_buffer_copy_offset_alignment: u64, optimal_buffer_copy_row_pitch_alignment: u64,
        non_coherent_atom_size: u64,
    }
    struct PhysicalDeviceSparseProperties {
        residency_standard2_d_block_shape: u32, residency_standard2_d_multisample_block_shape: u32, residency_standard3_d_block_shape: u32,
        residency_aligned_mip_size: u32, residency_non_resident_strict: u32,
    }
    struct PhysicalDeviceProperties {
        api_version: u32, driver_version: u32, vendor_id: u32, device_id: u32, device_type: i32, device_name: [c_char; 256],
        pipeline_cache_uuid: [u8; 16], limits: PhysicalDeviceLimits, sparse_properties: PhysicalDeviceSparseProperties,
    }
    struct PhysicalDeviceProperties2 = 1000059001 { s_type: i32, p_next: *mut c_void, properties: PhysicalDeviceProperties }
    struct Extent3D { width: u32, height: u32, depth: u32 }
    struct QueueFamilyProperties { queue_flags: u32, queue_count: u32, timestamp_valid_bits: u32, min_image_transfer_granularity: Extent3D }
    struct MemoryType { property_flags: u32, heap_index: u32 }
    struct MemoryHeap { size: u64, flags: u32 }
    struct PhysicalDeviceMemoryProperties {
        memory_type_count: u32, memory_types: [MemoryType; 32], memory_heap_count: u32, memory_heaps: [MemoryHeap; 16],
    }
    struct ExtensionProperties { extension_name: [c_char; 256], spec_version: u32 }
    struct DeviceQueueCreateInfo = 2 {
        s_type: i32, p_next: *const c_void, flags: u32, queue_family_index: u32, queue_count: u32, p_queue_priorities: *const f32,
    }
    struct PhysicalDeviceFeatures {
        robust_buffer_access: u32, full_draw_index_uint32: u32, image_cube_array: u32, independent_blend: u32, geometry_shader: u32,
        tessellation_shader: u32, sample_rate_shading: u32, dual_src_blend: u32, logic_op: u32, multi_draw_indirect: u32,
        draw_indirect_first_instance: u32, depth_clamp: u32, depth_bias_clamp: u32, fill_mode_non_solid: u32, depth_bounds: u32, wide_lines: u32,
        large_points: u32, alpha_to_one: u32, multi_viewport: u32, sampler_anisotropy: u32, texture_compression_etc2: u32,
        texture_compression_astc_ldr: u32, texture_compression_bc: u32, occlusion_query_precise: u32, pipeline_statistics_query: u32,
        vertex_pipeline_stores_and_atomics: u32, fragment_stores_and_atomics: u32, shader_tessellation_and_geometry_point_size: u32,
        shader_image_gather_extended: u32, shader_storage_image_extended_formats: u32, shader_storage_image_multisample: u32,
        shader_storage_image_read_without_format: u32, shader_storage_image_write_without_format: u32,
        shader_uniform_buffer_array_dynamic_indexing: u32, shader_sampled_image_array_dynamic_indexing: u32,
        shader_storage_buffer_array_dynamic_indexing: u32, shader_storage_image_array_dynamic_indexing: u32, shader_clip_distance: u32,
        shader_cull_distance: u32, shader_float64: u32, shader_int64: u32, shader_int16: u32, shader_resource_residency: u32,
        shader_resource_min_lod: u32, sparse_binding: u32, sparse_residency_buffer: u32, sparse_residency_image2_d: u32,
        sparse_residency_image3_d: u32, sparse_residency2_samples: u32, sparse_residency4_samples: u32, sparse_residency8_samples: u32,
        sparse_residency16_samples: u32, sparse_residency_aliased: u32, variable_multisample_rate: u32, inherited_queries: u32,
    }
    struct DeviceCreateInfo = 3 {
        s_type: i32, p_next: *const c_void, flags: u32, queue_create_info_count: u32, p_queue_create_infos: *const DeviceQueueCreateInfo,
        enabled_layer_count: u32, pp_enabled_layer_names: *const *const c_char, enabled_extension_count: u32,
        pp_enabled_extension_names: *const *const c_char, p_enabled_features: *const PhysicalDeviceFeatures,
    }
    struct SubmitInfo = 4 {
        s_type: i32, p_next: *const c_void, wait_semaphore_count: u32, p_wait_semaphores: *const Semaphore, p_wait_dst_stage_mask: *const u32,
        command_buffer_count: u32, p_command_buffers: *const CommandBuffer, signal_semaphore_count: u32, p_signal_semaphores: *const Semaphore,
    }
    struct FenceCreateInfo = 8 { s_type: i32, p_next: *const c_void, flags: u32 }
    struct CommandPoolCreateInfo = 39 { s_type: i32, p_next: *const c_void, flags: u32, queue_family_index: u32 }
    struct CommandBufferAllocateInfo = 40 { s_type: i32, p_next: *const c_void, command_pool: CommandPool, level: i32, command_buffer_count: u32 }
    struct CommandBufferInheritanceInfo = 41 {
        s_type: i32, p_next: *const c_void, render_pass: RenderPass, subpass: u32, framebuffer: Framebuffer, occlusion_query_enable: u32,
        query_flags: u32, pipeline_statistics: u32,
    }
    struct CommandBufferBeginInfo = 42 { s_type: i32, p_next: *const c_void, flags: u32, p_inheritance_info: *const CommandBufferInheritanceInfo }
    struct MemoryAllocateInfo = 5 { s_type: i32, p_next: *const c_void, allocation_size: u64, memory_type_index: u32 }
    struct BufferCreateInfo = 12 {
        s_type: i32, p_next: *const c_void, flags: u32, size: u64, usage: u32, sharing_mode: i32, queue_family_index_count: u32,
        p_queue_family_indices: *const u32,
    }
    struct MemoryRequirements { size: u64, alignment: u64, memory_type_bits: u32 }
    struct MemoryBarrier = 46 { s_type: i32, p_next: *const c_void, src_access_mask: u32, dst_access_mask: u32 }
    struct BufferMemoryBarrier = 44 {
        s_type: i32, p_next: *const c_void, src_access_mask: u32, dst_access_mask: u32, src_queue_family_index: u32, dst_queue_family_index: u32,
        buffer: Buffer, offset: u64, size: u64,
    }
    struct ImageSubresourceRange { aspect_mask: u32, base_mip_level: u32, level_count: u32, base_array_layer: u32, layer_count: u32 }
    struct ImageMemoryBarrier = 45 {
        s_type: i32, p_next: *const c_void, src_access_mask: u32, dst_access_mask: u32, old_layout: i32, new_layout: i32, src_queue_family_index: u32,
        dst_queue_family_index: u32, image: Image, subresource_range: ImageSubresourceRange,
    }
    struct BufferCopy { src_offset: u64, dst_offset: u64, size: u64 }
    struct ShaderModuleCreateInfo = 16 { s_type: i32, p_next: *const c_void, flags: u32, code_size: usize, p_code: *const u32 }
    struct PushConstantRange { stage_flags: u32, offset: u32, size: u32 }
    struct PipelineLayoutCreateInfo = 30 {
        s_type: i32, p_next: *const c_void, flags: u32, set_layout_count: u32, p_set_layouts: *const DescriptorSetLayout,
        push_constant_range_count: u32, p_push_constant_ranges: *const PushConstantRange,
    }
    struct SpecializationMapEntry { constant_id: u32, offset: u32, size: usize }
    struct SpecializationInfo { map_entry_count: u32, p_map_entries: *const SpecializationMapEntry, data_size: usize, p_data: *const c_void }
    struct PipelineShaderStageCreateInfo = 18 {
        s_type: i32, p_next: *const c_void, flags: u32, stage: u32, module: ShaderModule, p_name: *const c_char,
        p_specialization_info: *const SpecializationInfo,
    }
    struct ComputePipelineCreateInfo = 29 {
        s_type: i32, p_next: *const c_void, flags: u32, stage: PipelineShaderStageCreateInfo, layout: PipelineLayout, base_pipeline_handle: Pipeline,
        base_pipeline_index: i32,
    }
    struct DescriptorSetLayoutBinding {
        binding: u32, descriptor_type: i32, descriptor_count: u32, stage_flags: u32, p_immutable_samplers: *const Sampler,
    }
    struct DescriptorSetLayoutCreateInfo = 32 {
        s_type: i32, p_next: *const c_void, flags: u32, binding_count: u32, p_bindings: *const DescriptorSetLayoutBinding,
    }
    struct DescriptorPoolSize { ty: i32, descriptor_count: u32 }
    struct DescriptorPoolCreateInfo = 33 {
        s_type: i32, p_next: *const c_void, flags: u32, max_sets: u32, pool_size_count: u32, p_pool_sizes: *const DescriptorPoolSize,
    }
    struct DescriptorSetAllocateInfo = 34 {
        s_type: i32, p_next: *const c_void, descriptor_pool: DescriptorPool, descriptor_set_count: u32, p_set_layouts: *const DescriptorSetLayout,
    }
    struct DescriptorImageInfo { sampler: Sampler, image_view: ImageView, image_layout: i32 }
    struct DescriptorBufferInfo { buffer: Buffer, offset: u64, range: u64 }
    struct WriteDescriptorSet = 35 {
        s_type: i32, p_next: *const c_void, dst_set: DescriptorSet, dst_binding: u32, dst_array_element: u32, descriptor_count: u32,
        descriptor_type: i32, p_image_info: *const DescriptorImageInfo, p_buffer_info: *const DescriptorBufferInfo,
        p_texel_buffer_view: *const BufferView,
    }
    struct CopyDescriptorSet = 36 {
        s_type: i32, p_next: *const c_void, src_set: DescriptorSet, src_binding: u32, src_array_element: u32, dst_set: DescriptorSet,
        dst_binding: u32, dst_array_element: u32, descriptor_count: u32,
    }
    struct QueryPoolCreateInfo = 11 { s_type: i32, p_next: *const c_void, flags: u32, query_type: i32, query_count: u32, pipeline_statistics: u32 }
    struct ImageCreateInfo = 14 {
        s_type: i32, p_next: *const c_void, flags: u32, image_type: i32, format: i32, extent: Extent3D, mip_levels: u32, array_layers: u32,
        samples: u32, tiling: i32, usage: u32, sharing_mode: i32, queue_family_index_count: u32, p_queue_family_indices: *const u32,
        initial_layout: i32,
    }
    struct ComponentMapping { r: i32, g: i32, b: i32, a: i32 }
    struct ImageViewCreateInfo = 15 {
        s_type: i32, p_next: *const c_void, flags: u32, image: Image, view_type: i32, format: i32, components: ComponentMapping,
        subresource_range: ImageSubresourceRange,
    }
    struct SamplerCreateInfo = 31 {
        s_type: i32, p_next: *const c_void, flags: u32, mag_filter: i32, min_filter: i32, mipmap_mode: i32, address_mode_u: i32, address_mode_v: i32,
        address_mode_w: i32, mip_lod_bias: f32, anisotropy_enable: u32, max_anisotropy: f32, compare_enable: u32, compare_op: i32, min_lod: f32,
        max_lod: f32, border_color: i32, unnormalized_coordinates: u32,
    }
    struct VertexInputBindingDescription { binding: u32, stride: u32, input_rate: i32 }
    struct VertexInputAttributeDescription { location: u32, binding: u32, format: i32, offset: u32 }
    struct PipelineVertexInputStateCreateInfo = 19 {
        s_type: i32, p_next: *const c_void, flags: u32, vertex_binding_description_count: u32,
        p_vertex_binding_descriptions: *const VertexInputBindingDescription, vertex_attribute_description_count: u32,
        p_vertex_attribute_descriptions: *const VertexInputAttributeDescription,
    }
    struct PipelineInputAssemblyStateCreateInfo = 20 { s_type: i32, p_next: *const c_void, flags: u32, topology: i32, primitive_restart_enable: u32 }
    struct PipelineTessellationStateCreateInfo = 21 { s_type: i32, p_next: *const c_void, flags: u32, patch_control_points: u32 }
    struct Viewport { x: f32, y: f32, width: f32, height: f32, min_depth: f32, max_depth: f32 }
    struct Offset2D { x: i32, y: i32 }
    struct Extent2D { width: u32, height: u32 }
    struct Rect2D { offset: Offset2D, extent: Extent2D }
    struct PipelineViewportStateCreateInfo = 22 {
        s_type: i32, p_next: *const c_void, flags: u32, viewport_count: u32, p_viewports: *const Viewport, scissor_count: u32,
        p_scissors: *const Rect2D,
    }
    struct PipelineRasterizationStateCreateInfo = 23 {
        s_type: i32, p_next: *const c_void, flags: u32, depth_clamp_enable: u32, rasterizer_discard_enable: u32, polygon_mode: i32, cull_mode: u32,
        front_face: i32, depth_bias_enable: u32, depth_bias_constant_factor: f32, depth_bias_clamp: f32, depth_bias_slope_factor: f32,
        line_width: f32,
    }
    struct PipelineMultisampleStateCreateInfo = 24 {
        s_type: i32, p_next: *const c_void, flags: u32, rasterization_samples: u32, sample_shading_enable: u32, min_sample_shading: f32,
        p_sample_mask: *const u32, alpha_to_coverage_enable: u32, alpha_to_one_enable: u32,
    }
    struct StencilOpState { fail_op: i32, pass_op: i32, depth_fail_op: i32, compare_op: i32, compare_mask: u32, write_mask: u32, reference: u32 }
    struct PipelineDepthStencilStateCreateInfo = 25 {
        s_type: i32, p_next: *const c_void, flags: u32, depth_test_enable: u32, depth_write_enable: u32, depth_compare_op: i32,
        depth_bounds_test_enable: u32, stencil_test_enable: u32, front: StencilOpState, back: StencilOpState, min_depth_bounds: f32,
        max_depth_bounds: f32,
    }
    struct PipelineColorBlendAttachmentState {
        blend_enable: u32, src_color_blend_factor: i32, dst_color_blend_factor: i32, color_blend_op: i32, src_alpha_blend_factor: i32,
        dst_alpha_blend_factor: i32, alpha_blend_op: i32, color_write_mask: u32,
    }
    struct PipelineColorBlendStateCreateInfo = 26 {
        s_type: i32, p_next: *const c_void, flags: u32, logic_op_enable: u32, logic_op: i32, attachment_count: u32,
        p_attachments: *const PipelineColorBlendAttachmentState, blend_constants: [f32; 4],
    }
    struct PipelineDynamicStateCreateInfo = 27 {
        s_type: i32, p_next: *const c_void, flags: u32, dynamic_state_count: u32, p_dynamic_states: *const i32,
    }
    struct GraphicsPipelineCreateInfo = 28 {
        s_type: i32, p_next: *const c_void, flags: u32, stage_count: u32, p_stages: *const PipelineShaderStageCreateInfo,
        p_vertex_input_state: *const PipelineVertexInputStateCreateInfo, p_input_assembly_state: *const PipelineInputAssemblyStateCreateInfo,
        p_tessellation_state: *const PipelineTessellationStateCreateInfo, p_viewport_state: *const PipelineViewportStateCreateInfo,
        p_rasterization_state: *const PipelineRasterizationStateCreateInfo, p_multisample_state: *const PipelineMultisampleStateCreateInfo,
        p_depth_stencil_state: *const PipelineDepthStencilStateCreateInfo, p_color_blend_state: *const PipelineColorBlendStateCreateInfo,
        p_dynamic_state: *const PipelineDynamicStateCreateInfo, layout: PipelineLayout, render_pass: RenderPass, subpass: u32,
        base_pipeline_handle: Pipeline, base_pipeline_index: i32,
    }
    struct MemoryBarrier2 = 1000314000 {
        s_type: i32, p_next: *const c_void, src_stage_mask: u64, src_access_mask: u64, dst_stage_mask: u64, dst_access_mask: u64,
    }
    struct BufferMemoryBarrier2 = 1000314001 {
        s_type: i32, p_next: *const c_void, src_stage_mask: u64, src_access_mask: u64, dst_stage_mask: u64, dst_access_mask: u64,
        src_queue_family_index: u32, dst_queue_family_index: u32, buffer: Buffer, offset: u64, size: u64,
    }
    struct ImageMemoryBarrier2 = 1000314002 {
        s_type: i32, p_next: *const c_void, src_stage_mask: u64, src_access_mask: u64, dst_stage_mask: u64, dst_access_mask: u64, old_layout: i32,
        new_layout: i32, src_queue_family_index: u32, dst_queue_family_index: u32, image: Image, subresource_range: ImageSubresourceRange,
    }
    struct DependencyInfo = 1000314003 {
        s_type: i32, p_next: *const c_void, dependency_flags: u32, memory_barrier_count: u32, p_memory_barriers: *const MemoryBarrier2,
        buffer_memory_barrier_count: u32, p_buffer_memory_barriers: *const BufferMemoryBarrier2, image_memory_barrier_count: u32,
        p_image_memory_barriers: *const ImageMemoryBarrier2,
    }
    union ClearColorValue { float32: [f32; 4], int32: [i32; 4], uint32: [u32; 4] }
    struct ClearDepthStencilValue { depth: f32, stencil: u32 }
    union ClearValue { color: ClearColorValue, depth_stencil: ClearDepthStencilValue }
    struct RenderingAttachmentInfo = 1000044001 {
        s_type: i32, p_next: *const c_void, image_view: ImageView, image_layout: i32, resolve_mode: u32, resolve_image_view: ImageView,
        resolve_image_layout: i32, load_op: i32, store_op: i32, clear_value: ClearValue,
    }
    struct RenderingInfo = 1000044000 {
        s_type: i32, p_next: *const c_void, flags: u32, render_area: Rect2D, layer_count: u32, view_mask: u32, color_attachment_count: u32,
        p_color_attachments: *const RenderingAttachmentInfo, p_depth_attachment: *const RenderingAttachmentInfo,
        p_stencil_attachment: *const RenderingAttachmentInfo,
    }
    struct ImageSubresourceLayers { aspect_mask: u32, mip_level: u32, base_array_layer: u32, layer_count: u32 }
    struct Offset3D { x: i32, y: i32, z: i32 }
    struct ImageCopy {
        src_subresource: ImageSubresourceLayers, src_offset: Offset3D, dst_subresource: ImageSubresourceLayers, dst_offset: Offset3D,
        extent: Extent3D,
    }
    struct ImageBlit {
        src_subresource: ImageSubresourceLayers, src_offsets: [Offset3D; 2], dst_subresource: ImageSubresourceLayers, dst_offsets: [Offset3D; 2],
    }
    struct BufferImageCopy {
        buffer_offset: u64, buffer_row_length: u32, buffer_image_height: u32, image_subresource: ImageSubresourceLayers, image_offset: Offset3D,
        image_extent: Extent3D,
    }
    struct DebugUtilsMessengerCallbackDataEXT = 1000128003 {
        s_type: i32, p_next: *const c_void, flags: u32, p_message_id_name: *const c_char, message_id_number: i32, p_message: *const c_char,
        queue_label_count: u32, p_queue_labels: *const c_void, cmd_buf_label_count: u32, p_cmd_buf_labels: *const c_void, object_count: u32,
        p_objects: *const c_void,
    }
    struct DebugUtilsMessengerCreateInfoEXT = 1000128004 {
        s_type: i32, p_next: *const c_void, flags: u32, message_severity: u32, message_type: u32,
        pfn_user_callback: Option<unsafe extern "system" fn(u32, u32, *const DebugUtilsMessengerCallbackDataEXT, *mut c_void) -> u32>,
        p_user_data: *mut c_void,
    }
    struct ConformanceVersion { major: u8, minor: u8, subminor: u8, patch: u8 }
    struct PhysicalDeviceDriverProperties = 1000196000 {
        s_type: i32, p_next: *mut c_void, driver_id: i32, driver_name: [c_char; 256], driver_info: [c_char; 256],
        conformance_version: ConformanceVersion,
    }
    struct PhysicalDeviceFloatControlsProperties = 1000197000 {
        s_type: i32, p_next: *mut c_void, denorm_behavior_independence: i32, rounding_mode_independence: i32,
        shader_signed_zero_inf_nan_preserve_float16: u32, shader_signed_zero_inf_nan_preserve_float32: u32,
        shader_signed_zero_inf_nan_preserve_float64: u32, shader_denorm_preserve_float16: u32, shader_denorm_preserve_float32: u32,
        shader_denorm_preserve_float64: u32, shader_denorm_flush_to_zero_float16: u32, shader_denorm_flush_to_zero_float32: u32,
        shader_denorm_flush_to_zero_float64: u32, shader_rounding_mode_rte_float16: u32, shader_rounding_mode_rte_float32: u32,
        shader_rounding_mode_rte_float64: u32, shader_rounding_mode_rtz_float16: u32, shader_rounding_mode_rtz_float32: u32,
        shader_rounding_mode_rtz_float64: u32,
    }
    struct PhysicalDeviceMaintenance3Properties = 1000168000 {
        s_type: i32, p_next: *mut c_void, max_per_set_descriptors: u32, max_memory_allocation_size: u64,
    }
    struct ValidationFeaturesEXT = 1000247000 {
        s_type: i32, p_next: *const c_void, enabled_validation_feature_count: u32, p_enabled_validation_features: *const i32,
        disabled_validation_feature_count: u32, p_disabled_validation_features: *const i32,
    }
    struct PhysicalDeviceVulkan13Features = 53 {
        s_type: i32, p_next: *mut c_void, robust_image_access: u32, inline_uniform_block: u32,
        descriptor_binding_inline_uniform_block_update_after_bind: u32, pipeline_creation_cache_control: u32, private_data: u32,
        shader_demote_to_helper_invocation: u32, shader_terminate_invocation: u32, subgroup_size_control: u32, compute_full_subgroups: u32,
        synchronization2: u32, texture_compression_astc_hdr: u32, shader_zero_initialize_workgroup_memory: u32, dynamic_rendering: u32,
        shader_integer_dot_product: u32, maintenance4: u32,
    }
    struct PipelineRenderingCreateInfo = 1000044002 {
        s_type: i32, p_next: *const c_void, view_mask: u32, color_attachment_count: u32, p_color_attachment_formats: *const i32,
        depth_attachment_format: i32, stencil_attachment_format: i32,
    }
}

tables! {
    Global {
        vkEnumerateInstanceVersion(*mut u32) -> i32;
        vkEnumerateInstanceLayerProperties(*mut u32, *mut LayerProperties) -> i32;
        vkCreateInstance(*const InstanceCreateInfo, *const c_void, *mut Instance) -> i32;
    }
    OfInstance {
        vkEnumeratePhysicalDevices(Instance, *mut u32, *mut PhysicalDevice) -> i32;
        vkGetPhysicalDeviceProperties2(PhysicalDevice, *mut PhysicalDeviceProperties2);
        vkGetPhysicalDeviceQueueFamilyProperties(PhysicalDevice, *mut u32, *mut QueueFamilyProperties);
        vkGetPhysicalDeviceMemoryProperties(PhysicalDevice, *mut PhysicalDeviceMemoryProperties);
        vkEnumerateDeviceExtensionProperties(PhysicalDevice, *const c_char, *mut u32, *mut ExtensionProperties) -> i32;
        vkCreateDevice(PhysicalDevice, *const DeviceCreateInfo, *const c_void, *mut Device) -> i32;
        vkGetDeviceProcAddr(Device, *const c_char) -> *const c_void;
        vkDestroyInstance(Instance, *const c_void);
    }
    OfDevice {
        vkDestroyDevice(Device, *const c_void);
        vkGetDeviceQueue(Device, u32, u32, *mut Queue);
        vkQueueSubmit(Queue, u32, *const SubmitInfo, Fence) -> i32;
        vkCreateFence(Device, *const FenceCreateInfo, *const c_void, *mut Fence) -> i32;
        vkDestroyFence(Device, Fence, *const c_void);
        vkResetFences(Device, u32, *const Fence) -> i32;
        vkWaitForFences(Device, u32, *const Fence, u32, u64) -> i32;
        vkCreateCommandPool(Device, *const CommandPoolCreateInfo, *const c_void, *mut CommandPool) -> i32;
        vkDestroyCommandPool(Device, CommandPool, *const c_void);
        vkResetCommandPool(Device, CommandPool, u32) -> i32;
        vkAllocateCommandBuffers(Device, *const CommandBufferAllocateInfo, *mut CommandBuffer) -> i32;
        vkBeginCommandBuffer(CommandBuffer, *const CommandBufferBeginInfo) -> i32;
        vkEndCommandBuffer(CommandBuffer) -> i32;
        vkAllocateMemory(Device, *const MemoryAllocateInfo, *const c_void, *mut DeviceMemory) -> i32;
        vkFreeMemory(Device, DeviceMemory, *const c_void);
        vkMapMemory(Device, DeviceMemory, u64, u64, u32, *mut *mut c_void) -> i32;
        vkCreateBuffer(Device, *const BufferCreateInfo, *const c_void, *mut Buffer) -> i32;
        vkDestroyBuffer(Device, Buffer, *const c_void);
        vkGetBufferMemoryRequirements(Device, Buffer, *mut MemoryRequirements);
        vkBindBufferMemory(Device, Buffer, DeviceMemory, u64) -> i32;
        vkCmdPipelineBarrier(CommandBuffer, u32, u32, u32, u32, *const MemoryBarrier, u32, *const BufferMemoryBarrier, u32, *const ImageMemoryBarrier);
        vkCmdCopyBuffer(CommandBuffer, Buffer, Buffer, u32, *const BufferCopy);
        vkCmdFillBuffer(CommandBuffer, Buffer, u64, u64, u32);
        vkCreateShaderModule(Device, *const ShaderModuleCreateInfo, *const c_void, *mut ShaderModule) -> i32;
        vkDestroyShaderModule(Device, ShaderModule, *const c_void);
        vkCreatePipelineLayout(Device, *const PipelineLayoutCreateInfo, *const c_void, *mut PipelineLayout) -> i32;
        vkDestroyPipelineLayout(Device, PipelineLayout, *const c_void);
        vkCreateComputePipelines(Device, PipelineCache, u32, *const ComputePipelineCreateInfo, *const c_void, *mut Pipeline) -> i32;
        vkDestroyPipeline(Device, Pipeline, *const c_void);
        vkCreateDescriptorSetLayout(Device, *const DescriptorSetLayoutCreateInfo, *const c_void, *mut DescriptorSetLayout) -> i32;
        vkDestroyDescriptorSetLayout(Device, DescriptorSetLayout, *const c_void);
        vkCreateDescriptorPool(Device, *const DescriptorPoolCreateInfo, *const c_void, *mut DescriptorPool) -> i32;
        vkDestroyDescriptorPool(Device, DescriptorPool, *const c_void);
        vkResetDescriptorPool(Device, DescriptorPool, u32) -> i32;
        vkAllocateDescriptorSets(Device, *const DescriptorSetAllocateInfo, *mut DescriptorSet) -> i32;
        vkUpdateDescriptorSets(Device, u32, *const WriteDescriptorSet, u32, *const CopyDescriptorSet);
        vkCreateQueryPool(Device, *const QueryPoolCreateInfo, *const c_void, *mut QueryPool) -> i32;
        vkDestroyQueryPool(Device, QueryPool, *const c_void);
        vkCmdResetQueryPool(CommandBuffer, QueryPool, u32, u32);
        vkCmdWriteTimestamp(CommandBuffer, u32, QueryPool, u32);
        vkGetQueryPoolResults(Device, QueryPool, u32, u32, usize, *mut c_void, u64, u32) -> i32;
        vkCmdBindPipeline(CommandBuffer, i32, Pipeline);
        vkCmdBindDescriptorSets(CommandBuffer, i32, PipelineLayout, u32, u32, *const DescriptorSet, u32, *const u32);
        vkCmdDispatch(CommandBuffer, u32, u32, u32);
    }
    OfPainting {
        vkCreateImage(Device, *const ImageCreateInfo, *const c_void, *mut Image) -> i32;
        vkDestroyImage(Device, Image, *const c_void);
        vkGetImageMemoryRequirements(Device, Image, *mut MemoryRequirements);
        vkBindImageMemory(Device, Image, DeviceMemory, u64) -> i32;
        vkCreateImageView(Device, *const ImageViewCreateInfo, *const c_void, *mut ImageView) -> i32;
        vkDestroyImageView(Device, ImageView, *const c_void);
        vkCreateSampler(Device, *const SamplerCreateInfo, *const c_void, *mut Sampler) -> i32;
        vkDestroySampler(Device, Sampler, *const c_void);
        vkCreateGraphicsPipelines(Device, PipelineCache, u32, *const GraphicsPipelineCreateInfo, *const c_void, *mut Pipeline) -> i32;
        vkCmdPipelineBarrier2(CommandBuffer, *const DependencyInfo);
        vkCmdBeginRendering(CommandBuffer, *const RenderingInfo);
        vkCmdEndRendering(CommandBuffer);
        vkCmdSetViewport(CommandBuffer, u32, u32, *const Viewport);
        vkCmdSetScissor(CommandBuffer, u32, u32, *const Rect2D);
        vkCmdBindVertexBuffers(CommandBuffer, u32, u32, *const Buffer, *const u64);
        vkCmdBindIndexBuffer(CommandBuffer, Buffer, u64, i32);
        vkCmdDraw(CommandBuffer, u32, u32, u32, u32);
        vkCmdDrawIndexed(CommandBuffer, u32, u32, u32, i32, u32);
        vkCmdCopyImage(CommandBuffer, Image, i32, Image, i32, u32, *const ImageCopy);
        vkCmdBlitImage(CommandBuffer, Image, i32, Image, i32, u32, *const ImageBlit, i32);
        vkCmdCopyBufferToImage(CommandBuffer, Buffer, Image, i32, u32, *const BufferImageCopy);
        vkCmdCopyImageToBuffer(CommandBuffer, Image, i32, Buffer, u32, *const BufferImageCopy);
    }
    OfDebugUtils {
        vkCreateDebugUtilsMessengerEXT(Instance, *const DebugUtilsMessengerCreateInfoEXT, *const c_void, *mut DebugUtilsMessengerEXT) -> i32;
        vkDestroyDebugUtilsMessengerEXT(Instance, DebugUtilsMessengerEXT, *const c_void);
    }
}
