//! Renderizador 3D del mapa político mundial `.glb` en Rust puro sobre **Vulkan 1.1** (`ash 0.38`).
//!
//! Propósito y lógica:
//! - Reutiliza la carga `.glb`, clasificación de mallas y cálculo de overlay desde `map_common.rs`.
//! - Recibe los handles Vulkan 1.1 creados por C++ (`VkInstance`, `VkPhysicalDevice`, `VkDevice`,
//!   `VkRenderPass`) junto con los shaders SPIR-V compilados en build-time por `glslc` (NDK).
//! - Graba `vkCmdBindPipeline` / `vkCmdDrawIndexed` dentro del mismo `VkRenderPass` y
//!   `VkCommandBuffer` donde dibuja RmlUi 6.2, evitando doble swapchain.
//! - Usa push constants de **96 bytes** (<= 128 B mínimo garantizado por Vulkan 1.1).

#[cfg(feature = "vulkan_renderer")]
pub mod vk_backend {
    use crate::map_cache::load_glb_meshes_cached;
    use crate::map_common::{
        compute_mesh_overlay, country_prefix, MapCamera, MapLogicState, MeshKind,
        CAMERA_FAR, CAMERA_FOV_DEG, CAMERA_NEAR,
    };
    use ash::vk::{self, Handle};
    use glam::{Mat4, Vec3};
    use std::collections::HashMap;
    use std::ffi::{c_void, CStr};
    use std::mem::size_of;
    use std::path::Path;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct VkPushConstants {
        mvp: [f32; 16],      // 64 bytes
        color: [f32; 4],     // 16 bytes
        light_dir: [f32; 4], // 16 bytes (xyz normalizado + w ambiente)
    }

    struct VkMesh {
        kind: MeshKind,
        id: String,
        vertex_buf: vk::Buffer,
        vertex_mem: vk::DeviceMemory,
        index_buf: vk::Buffer,
        index_mem: vk::DeviceMemory,
        index_count: u32,
        base_model: Mat4,
        base_color: [f32; 3],
        color: [f32; 3],
        y_offset: f32,
    }

    pub struct GlbMapVulkanRenderer {
        _instance: ash::Instance,
        device: ash::Device,
        mem_props: vk::PhysicalDeviceMemoryProperties,
        pipeline_layout: vk::PipelineLayout,
        pipeline: vk::Pipeline,
        meshes: Vec<VkMesh>,
        country_count: usize,
        state_count: usize,
        destroyed: bool,
    }

    impl GlbMapVulkanRenderer {
        /// Inicializa el pipeline Vulkan 1.1 reutilizando la instancia, dispositivo y render pass de C++.
        ///
        /// # Safety
        /// Los handles raw y el puntero `get_instance_proc_addr` deben ser válidos y del mismo contexto.
        pub unsafe fn new_borrowed(
            get_instance_proc_addr: *const c_void,
            instance_raw: u64,
            phys_raw: u64,
            device_raw: u64,
            render_pass_raw: u64,
            pipeline_cache_raw: u64,
            vert_spv: &[u8],
            frag_spv: &[u8],
        ) -> Result<Self, String> {
            if get_instance_proc_addr.is_null()
                || instance_raw == 0
                || phys_raw == 0
                || device_raw == 0
                || render_pass_raw == 0
            {
                return Err("Handles Vulkan 1.1 nulos al iniciar renderizador Rust.".to_string());
            }
            if vert_spv.len() < 16 || frag_spv.len() < 16 {
                return Err("SPIR-V vacío o inválido para el mapa 3D Vulkan.".to_string());
            }

            let vk_get_inst: vk::PFN_vkGetInstanceProcAddr =
                unsafe { std::mem::transmute(get_instance_proc_addr) };
            let static_fn = ash::StaticFn {
                get_instance_proc_addr: vk_get_inst,
            };

            let vk_instance = vk::Instance::from_raw(instance_raw as _);
            let vk_phys = vk::PhysicalDevice::from_raw(phys_raw as _);
            let vk_device = vk::Device::from_raw(device_raw as _);
            let render_pass = vk::RenderPass::from_raw(render_pass_raw);
            let pipeline_cache = vk::PipelineCache::from_raw(pipeline_cache_raw);

            let instance = unsafe { ash::Instance::load(&static_fn, vk_instance) };
            let device = unsafe { ash::Device::load(instance.fp_v1_0(), vk_device) };
            let mem_props = unsafe { instance.get_physical_device_memory_properties(vk_phys) };

            let vert_words = bytes_to_u32_vec(vert_spv)?;
            let frag_words = bytes_to_u32_vec(frag_spv)?;

            let vert_module = unsafe {
                device
                    .create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&vert_words), None)
                    .map_err(|e| format!("create_shader_module (vert): {e:?}"))?
            };
            let frag_module = match unsafe {
                device.create_shader_module(&vk::ShaderModuleCreateInfo::default().code(&frag_words), None)
            } {
                Ok(m) => m,
                Err(e) => {
                    unsafe { device.destroy_shader_module(vert_module, None) };
                    return Err(format!("create_shader_module (frag): {e:?}"));
                }
            };

            let entry_main = CStr::from_bytes_with_nul(b"main\0").unwrap();
            let stages = [
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::VERTEX)
                    .module(vert_module)
                    .name(entry_main),
                vk::PipelineShaderStageCreateInfo::default()
                    .stage(vk::ShaderStageFlags::FRAGMENT)
                    .module(frag_module)
                    .name(entry_main),
            ];

            let stride = (6 * size_of::<f32>()) as u32;
            let binding_desc = [vk::VertexInputBindingDescription::default()
                .binding(0)
                .stride(stride)
                .input_rate(vk::VertexInputRate::VERTEX)];

            let attrib_desc = [
                vk::VertexInputAttributeDescription::default()
                    .binding(0)
                    .location(0)
                    .format(vk::Format::R32G32B32_SFLOAT)
                    .offset(0),
                vk::VertexInputAttributeDescription::default()
                    .binding(0)
                    .location(1)
                    .format(vk::Format::R32G32B32_SFLOAT)
                    .offset((3 * size_of::<f32>()) as u32),
            ];

            let vertex_input = vk::PipelineVertexInputStateCreateInfo::default()
                .vertex_binding_descriptions(&binding_desc)
                .vertex_attribute_descriptions(&attrib_desc);

            let input_assembly = vk::PipelineInputAssemblyStateCreateInfo::default()
                .topology(vk::PrimitiveTopology::TRIANGLE_LIST);

            let viewport_state = vk::PipelineViewportStateCreateInfo::default()
                .viewport_count(1)
                .scissor_count(1);

            let rasterizer = vk::PipelineRasterizationStateCreateInfo::default()
                .polygon_mode(vk::PolygonMode::FILL)
                .cull_mode(vk::CullModeFlags::NONE)
                .front_face(vk::FrontFace::COUNTER_CLOCKWISE)
                .line_width(1.0);

            let multisample = vk::PipelineMultisampleStateCreateInfo::default()
                .rasterization_samples(vk::SampleCountFlags::TYPE_1);

            let depth_stencil = vk::PipelineDepthStencilStateCreateInfo::default()
                .depth_test_enable(true)
                .depth_write_enable(true)
                .depth_compare_op(vk::CompareOp::LESS_OR_EQUAL);

            let color_blend_attachments = [vk::PipelineColorBlendAttachmentState::default()
                .blend_enable(false)
                .color_write_mask(vk::ColorComponentFlags::RGBA)];
            let color_blending = vk::PipelineColorBlendStateCreateInfo::default()
                .attachments(&color_blend_attachments);

            let dyn_states = [vk::DynamicState::VIEWPORT, vk::DynamicState::SCISSOR];
            let dynamic_state =
                vk::PipelineDynamicStateCreateInfo::default().dynamic_states(&dyn_states);

            let push_ranges = [vk::PushConstantRange::default()
                .stage_flags(vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT)
                .offset(0)
                .size(size_of::<VkPushConstants>() as u32)];

            let layout_info =
                vk::PipelineLayoutCreateInfo::default().push_constant_ranges(&push_ranges);

            let pipeline_layout = unsafe {
                device
                    .create_pipeline_layout(&layout_info, None)
                    .map_err(|e| {
                        device.destroy_shader_module(vert_module, None);
                        device.destroy_shader_module(frag_module, None);
                        format!("create_pipeline_layout: {e:?}")
                    })?
            };

            let pipeline_info = [vk::GraphicsPipelineCreateInfo::default()
                .stages(&stages)
                .vertex_input_state(&vertex_input)
                .input_assembly_state(&input_assembly)
                .viewport_state(&viewport_state)
                .rasterization_state(&rasterizer)
                .multisample_state(&multisample)
                .depth_stencil_state(&depth_stencil)
                .color_blend_state(&color_blending)
                .dynamic_state(&dynamic_state)
                .layout(pipeline_layout)
                .render_pass(render_pass)
                .subpass(0)];

            let pipeline_res = unsafe {
                device.create_graphics_pipelines(pipeline_cache, &pipeline_info, None)
            };

            unsafe {
                device.destroy_shader_module(vert_module, None);
                device.destroy_shader_module(frag_module, None);
            }

            let pipeline = match pipeline_res {
                Ok(list) => list[0],
                Err((_, e)) => {
                    unsafe { device.destroy_pipeline_layout(pipeline_layout, None) };
                    return Err(format!("create_graphics_pipelines (Vulkan 1.1): {e:?}"));
                }
            };

            Ok(Self {
                _instance: instance,
                device,
                mem_props,
                pipeline_layout,
                pipeline,
                meshes: Vec::new(),
                country_count: 0,
                state_count: 0,
                destroyed: false,
            })
        }

        pub fn clear_meshes(&mut self) {
            unsafe {
                let _ = self.device.device_wait_idle();
                for m in self.meshes.drain(..) {
                    self.device.destroy_buffer(m.vertex_buf, None);
                    self.device.free_memory(m.vertex_mem, None);
                    self.device.destroy_buffer(m.index_buf, None);
                    self.device.free_memory(m.index_mem, None);
                }
            }
            self.country_count = 0;
            self.state_count = 0;
        }

        pub fn destroy(&mut self) {
            if self.destroyed {
                return;
            }
            self.clear_meshes();
            unsafe {
                self.device.destroy_pipeline(self.pipeline, None);
                self.device.destroy_pipeline_layout(self.pipeline_layout, None);
            }
            self.destroyed = true;
        }

        pub fn load_glb_bytes(
            &mut self,
            bytes: &[u8],
            cache_dir: Option<&Path>,
        ) -> Result<(usize, usize, bool), String> {
            self.clear_meshes();
            let (parsed, country_count, state_count, from_cache) =
                load_glb_meshes_cached(bytes, cache_dir)?;

            for pm in parsed {
                let v_bytes = unsafe {
                    std::slice::from_raw_parts(
                        pm.interleaved.as_ptr() as *const u8,
                        pm.interleaved.len() * size_of::<f32>(),
                    )
                };
                let i_bytes = unsafe {
                    std::slice::from_raw_parts(
                        pm.indices.as_ptr() as *const u8,
                        pm.indices.len() * size_of::<u32>(),
                    )
                };

                let (vertex_buf, vertex_mem) =
                    self.create_host_buffer(v_bytes, vk::BufferUsageFlags::VERTEX_BUFFER)?;
                let (index_buf, index_mem) =
                    match self.create_host_buffer(i_bytes, vk::BufferUsageFlags::INDEX_BUFFER) {
                        Ok(pair) => pair,
                        Err(e) => {
                            unsafe {
                                self.device.destroy_buffer(vertex_buf, None);
                                self.device.free_memory(vertex_mem, None);
                            }
                            return Err(e);
                        }
                    };

                self.meshes.push(VkMesh {
                    kind: pm.kind,
                    id: pm.id,
                    vertex_buf,
                    vertex_mem,
                    index_buf,
                    index_mem,
                    index_count: pm.indices.len() as u32,
                    base_model: pm.base_model,
                    base_color: pm.default_rgb,
                    color: pm.default_rgb,
                    y_offset: 0.0,
                });
            }

            self.country_count = country_count;
            self.state_count = state_count;
            Ok((self.country_count, self.state_count, from_cache))
        }

        fn create_host_buffer(
            &self,
            data: &[u8],
            usage: vk::BufferUsageFlags,
        ) -> Result<(vk::Buffer, vk::DeviceMemory), String> {
            let size = data.len() as vk::DeviceSize;
            let info = vk::BufferCreateInfo::default()
                .size(size)
                .usage(usage)
                .sharing_mode(vk::SharingMode::EXCLUSIVE);
            let buffer = unsafe {
                self.device
                    .create_buffer(&info, None)
                    .map_err(|e| format!("create_buffer: {e:?}"))?
            };
            let req = unsafe { self.device.get_buffer_memory_requirements(buffer) };
            let flags =
                vk::MemoryPropertyFlags::HOST_VISIBLE | vk::MemoryPropertyFlags::HOST_COHERENT;
            let mem_type = find_memory_type(&self.mem_props, req.memory_type_bits, flags)
                .ok_or_else(|| {
                    unsafe { self.device.destroy_buffer(buffer, None) };
                    "No se encontró memoria HOST_VISIBLE compatible en Vulkan.".to_string()
                })?;

            let alloc = vk::MemoryAllocateInfo::default()
                .allocation_size(req.size)
                .memory_type_index(mem_type);
            let memory = unsafe {
                self.device.allocate_memory(&alloc, None).map_err(|e| {
                    self.device.destroy_buffer(buffer, None);
                    format!("allocate_memory: {e:?}")
                })?
            };

            unsafe {
                self.device
                    .bind_buffer_memory(buffer, memory, 0)
                    .map_err(|e| {
                        self.device.destroy_buffer(buffer, None);
                        self.device.free_memory(memory, None);
                        format!("bind_buffer_memory: {e:?}")
                    })?;
                let ptr = self
                    .device
                    .map_memory(memory, 0, size, vk::MemoryMapFlags::empty())
                    .map_err(|e| {
                        self.device.destroy_buffer(buffer, None);
                        self.device.free_memory(memory, None);
                        format!("map_memory: {e:?}")
                    })?;
                std::ptr::copy_nonoverlapping(data.as_ptr(), ptr as *mut u8, data.len());
                self.device.unmap_memory(memory);
            }

            Ok((buffer, memory))
        }

        pub fn update_overlay(
            &mut self,
            logic: &MapLogicState,
            party_colors: &HashMap<String, [f32; 3]>,
            state_leaders: &HashMap<String, String>,
            player_support: &HashMap<String, f32>,
        ) {
            let prefix = country_prefix(&logic.playable_country_id);
            for m in &mut self.meshes {
                let (color, y_offset) = compute_mesh_overlay(
                    m.kind,
                    &m.id,
                    m.base_color,
                    logic,
                    prefix,
                    party_colors,
                    state_leaders,
                    player_support,
                );
                m.color = color;
                m.y_offset = y_offset;
            }
        }

        /// Graba los comandos de dibujo Vulkan 1.1 dentro del `VkCommandBuffer` activo.
        ///
        /// # Safety
        /// `cmd_raw` debe estar dentro de un `vkCmdBeginRenderPass` compatible.
        pub unsafe fn render_cmd(
            &self,
            cmd_raw: u64,
            camera: &MapCamera,
            vp_x: i32,
            vp_y: i32,
            vp_w: i32,
            vp_h: i32,
        ) {
            if self.destroyed || cmd_raw == 0 || vp_w <= 2 || vp_h <= 2 || self.meshes.is_empty() {
                return;
            }
            let cmd = vk::CommandBuffer::from_raw(cmd_raw as _);

            let aspect = (vp_w as f32 / (vp_h as f32).max(1.0)).max(0.2);
            let mut proj =
                Mat4::perspective_rh(CAMERA_FOV_DEG.to_radians(), aspect, CAMERA_NEAR, CAMERA_FAR);
            // Invierte eje Y en espacio de clip para coincidir con el origen superior-izquierdo de Vulkan.
            proj.y_axis.y *= -1.0;
            let vp_mat = proj * camera.view_matrix();

            let light = Vec3::new(0.38, 0.78, 0.49).normalize();

            let viewport = [vk::Viewport {
                x: vp_x.max(0) as f32,
                y: vp_y.max(0) as f32,
                width: vp_w as f32,
                height: vp_h as f32,
                min_depth: 0.0,
                max_depth: 1.0,
            }];
            let scissor = [vk::Rect2D {
                offset: vk::Offset2D {
                    x: vp_x.max(0),
                    y: vp_y.max(0),
                },
                extent: vk::Extent2D {
                    width: vp_w as u32,
                    height: vp_h as u32,
                },
            }];

            unsafe {
                self.device.cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
                self.device.cmd_set_viewport(cmd, 0, &viewport);
                self.device.cmd_set_scissor(cmd, 0, &scissor);

                for m in &self.meshes {
                    let model = Mat4::from_translation(Vec3::new(0.0, m.y_offset, 0.0)) * m.base_model;
                    let mvp = vp_mat * model;
                    let pc = VkPushConstants {
                        mvp: mvp.to_cols_array(),
                        color: [m.color[0], m.color[1], m.color[2], 1.0],
                        light_dir: [light.x, light.y, light.z, 0.56],
                    };
                    let pc_bytes = std::slice::from_raw_parts(
                        &pc as *const VkPushConstants as *const u8,
                        size_of::<VkPushConstants>(),
                    );
                    self.device.cmd_push_constants(
                        cmd,
                        self.pipeline_layout,
                        vk::ShaderStageFlags::VERTEX | vk::ShaderStageFlags::FRAGMENT,
                        0,
                        pc_bytes,
                    );
                    self.device.cmd_bind_vertex_buffers(cmd, 0, &[m.vertex_buf], &[0]);
                    self.device.cmd_bind_index_buffer(cmd, m.index_buf, 0, vk::IndexType::UINT32);
                    self.device.cmd_draw_indexed(cmd, m.index_count, 1, 0, 0, 0);
                }
            }
        }
    }

    fn bytes_to_u32_vec(bytes: &[u8]) -> Result<Vec<u32>, String> {
        if bytes.len() % 4 != 0 {
            return Err("El tamaño del módulo SPIR-V no es múltiplo de 4.".to_string());
        }
        let mut out = Vec::with_capacity(bytes.len() / 4);
        for chunk in bytes.chunks_exact(4) {
            out.push(u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }
        Ok(out)
    }

    fn find_memory_type(
        props: &vk::PhysicalDeviceMemoryProperties,
        type_filter: u32,
        required: vk::MemoryPropertyFlags,
    ) -> Option<u32> {
        for i in 0..props.memory_type_count {
            let matches_bit = (type_filter & (1 << i)) != 0;
            let matches_flags = props.memory_types[i as usize].property_flags.contains(required);
            if matches_bit && matches_flags {
                return Some(i);
            }
        }
        None
    }
}
