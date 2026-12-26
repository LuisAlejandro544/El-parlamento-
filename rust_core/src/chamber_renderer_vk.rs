//! Renderizador 3D de la sala parlamentaria en Rust puro sobre **Vulkan 1.1** (`ash 0.38`).
//!
//! Propósito y lógica:
//! - Reutiliza exactamente el mismo `VkRenderPass`, `VkPipelineCache` y shaders SPIR-V
//!   (`map_glb.vert`/`map_glb.frag`, push constants de **96 B** <= 128 B) que el mapa 3D.
//! - Dibuja la sala arquitectónica `.glb` generada por Python (`CHAMBER_*`) y los lotes
//!   de **todos** los escaños de la cámara desde `chamber_common.rs`.
//! - Sincroniza con `device_wait_idle` antes de liberar buffers al cambiar de sala o destruir.

#[cfg(feature = "vulkan_renderer")]
pub mod vk_backend {
    use crate::chamber_common::{
        load_chamber_glb_batches, ChamberBatch, ChamberLogicState, CHAMBER_FAR, CHAMBER_FOV_DEG,
        CHAMBER_NEAR,
    };
    use ash::vk::{self, Handle};
    use glam::{Mat4, Vec3};
    use std::ffi::{c_void, CStr};
    use std::mem::size_of;

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct VkPushConstants {
        mvp: [f32; 16],      // 64 bytes
        color: [f32; 4],     // 16 bytes
        light_dir: [f32; 4], // 16 bytes (xyz normalizado + w ambiente)
    }

    struct VkBatch {
        vertex_buf: vk::Buffer,
        vertex_mem: vk::DeviceMemory,
        index_buf: vk::Buffer,
        index_mem: vk::DeviceMemory,
        index_count: u32,
        color: [f32; 3],
    }

    pub struct ChamberVulkanRenderer {
        _instance: ash::Instance,
        device: ash::Device,
        mem_props: vk::PhysicalDeviceMemoryProperties,
        pipeline_layout: vk::PipelineLayout,
        pipeline: vk::Pipeline,
        room_batches: Vec<VkBatch>,
        seat_batches: Vec<VkBatch>,
        uploaded_seat_rev: u64,
        pub loaded_layout: String,
        destroyed: bool,
    }

    impl ChamberVulkanRenderer {
        /// Inicializa el pipeline Vulkan 1.1 compartiendo instancia, dispositivo y render pass de C++.
        ///
        /// # Safety
        /// Los handles raw y `get_instance_proc_addr` deben ser válidos y pertenecer al mismo contexto.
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
                return Err("Handles Vulkan 1.1 nulos al iniciar parlamento 3D.".to_string());
            }
            if vert_spv.len() < 16 || frag_spv.len() < 16 {
                return Err("SPIR-V vacío o inválido para el parlamento 3D Vulkan.".to_string());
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
                    .create_shader_module(
                        &vk::ShaderModuleCreateInfo::default().code(&vert_words),
                        None,
                    )
                    .map_err(|e| format!("create_shader_module (chamber vert): {e:?}"))?
            };
            let frag_module = match unsafe {
                device.create_shader_module(
                    &vk::ShaderModuleCreateInfo::default().code(&frag_words),
                    None,
                )
            } {
                Ok(m) => m,
                Err(e) => {
                    unsafe { device.destroy_shader_module(vert_module, None) };
                    return Err(format!("create_shader_module (chamber frag): {e:?}"));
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
                        format!("create_pipeline_layout (chamber): {e:?}")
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
                    return Err(format!("create_graphics_pipelines (chamber VK 1.1): {e:?}"));
                }
            };

            Ok(Self {
                _instance: instance,
                device,
                mem_props,
                pipeline_layout,
                pipeline,
                room_batches: Vec::new(),
                seat_batches: Vec::new(),
                uploaded_seat_rev: 0,
                loaded_layout: String::new(),
                destroyed: false,
            })
        }

        fn clear_vec(&self, list: &mut Vec<VkBatch>) {
            if list.is_empty() {
                return;
            }
            unsafe {
                let _ = self.device.device_wait_idle();
                for b in list.drain(..) {
                    self.device.destroy_buffer(b.vertex_buf, None);
                    self.device.free_memory(b.vertex_mem, None);
                    self.device.destroy_buffer(b.index_buf, None);
                    self.device.free_memory(b.index_mem, None);
                }
            }
        }

        fn upload_batches(&self, batches: &[ChamberBatch]) -> Result<Vec<VkBatch>, String> {
            let mut out = Vec::with_capacity(batches.len());
            for b in batches {
                if b.interleaved.is_empty() || b.indices.is_empty() {
                    continue;
                }
                let v_bytes = unsafe {
                    std::slice::from_raw_parts(
                        b.interleaved.as_ptr() as *const u8,
                        b.interleaved.len() * size_of::<f32>(),
                    )
                };
                let i_bytes = unsafe {
                    std::slice::from_raw_parts(
                        b.indices.as_ptr() as *const u8,
                        b.indices.len() * size_of::<u32>(),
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
                out.push(VkBatch {
                    vertex_buf,
                    vertex_mem,
                    index_buf,
                    index_mem,
                    index_count: b.indices.len() as u32,
                    color: b.color,
                });
            }
            Ok(out)
        }

        pub fn load_room_glb(&mut self, layout_key: &str, bytes: &[u8]) -> Result<usize, String> {
            let (batches, nodes) = load_chamber_glb_batches(bytes)?;
            let mut old = std::mem::take(&mut self.room_batches);
            self.clear_vec(&mut old);
            self.room_batches = self.upload_batches(&batches)?;
            self.loaded_layout = layout_key.to_string();
            Ok(nodes)
        }

        pub fn ensure_seats_uploaded(&mut self, logic: &ChamberLogicState) {
            let layout_key = logic.layout.key();
            let fallback_key = format!("fallback:{layout_key}");
            if self.loaded_layout != layout_key && self.loaded_layout != fallback_key {
                let fallback = logic.build_fallback_room_batches();
                if let Ok(uploaded) = self.upload_batches(&fallback) {
                    let mut old = std::mem::take(&mut self.room_batches);
                    self.clear_vec(&mut old);
                    self.room_batches = uploaded;
                    self.loaded_layout = fallback_key;
                }
            }
            if self.uploaded_seat_rev != logic.geometry_revision {
                let batches = logic.build_seat_batches();
                if let Ok(uploaded) = self.upload_batches(&batches) {
                    let mut old = std::mem::take(&mut self.seat_batches);
                    self.clear_vec(&mut old);
                    self.seat_batches = uploaded;
                    self.uploaded_seat_rev = logic.geometry_revision;
                }
            }
        }

        pub fn destroy(&mut self) {
            if self.destroyed {
                return;
            }
            let mut old_r = std::mem::take(&mut self.room_batches);
            let mut old_s = std::mem::take(&mut self.seat_batches);
            self.clear_vec(&mut old_r);
            self.clear_vec(&mut old_s);
            unsafe {
                self.device.destroy_pipeline(self.pipeline, None);
                self.device.destroy_pipeline_layout(self.pipeline_layout, None);
            }
            self.destroyed = true;
        }

        /// Graba comandos Vulkan 1.1 de la sala parlamentaria 3D en el `VkCommandBuffer` activo.
        ///
        /// # Safety
        /// `cmd_raw` debe estar dentro de un `vkCmdBeginRenderPass` compatible.
        pub unsafe fn render_cmd(
            &mut self,
            cmd_raw: u64,
            logic: &ChamberLogicState,
            vp_x: i32,
            vp_y: i32,
            vp_w: i32,
            vp_h: i32,
        ) {
            if self.destroyed || cmd_raw == 0 || vp_w <= 2 || vp_h <= 2 {
                return;
            }
            self.ensure_seats_uploaded(logic);
            if self.room_batches.is_empty() && self.seat_batches.is_empty() {
                return;
            }
            let cmd = vk::CommandBuffer::from_raw(cmd_raw as _);

            let aspect = (vp_w as f32 / (vp_h as f32).max(1.0)).max(0.2);
            let mut proj = Mat4::perspective_rh(
                CHAMBER_FOV_DEG.to_radians(),
                aspect,
                CHAMBER_NEAR,
                CHAMBER_FAR,
            );
            proj.y_axis.y *= -1.0;
            let vp_mat = proj * logic.camera.view_matrix();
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
                self.device
                    .cmd_bind_pipeline(cmd, vk::PipelineBindPoint::GRAPHICS, self.pipeline);
                self.device.cmd_set_viewport(cmd, 0, &viewport);
                self.device.cmd_set_scissor(cmd, 0, &scissor);

                for b in self.room_batches.iter().chain(self.seat_batches.iter()) {
                    let pc = VkPushConstants {
                        mvp: vp_mat.to_cols_array(),
                        color: [b.color[0], b.color[1], b.color[2], 1.0],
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
                    self.device
                        .cmd_bind_vertex_buffers(cmd, 0, &[b.vertex_buf], &[0]);
                    self.device
                        .cmd_bind_index_buffer(cmd, b.index_buf, 0, vk::IndexType::UINT32);
                    self.device.cmd_draw_indexed(cmd, b.index_count, 1, 0, 0, 0);
                }
            }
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
                    .map_err(|e| format!("create_buffer (chamber): {e:?}"))?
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
                    format!("allocate_memory (chamber): {e:?}")
                })?
            };

            unsafe {
                self.device
                    .bind_buffer_memory(buffer, memory, 0)
                    .map_err(|e| {
                        self.device.destroy_buffer(buffer, None);
                        self.device.free_memory(memory, None);
                        format!("bind_buffer_memory (chamber): {e:?}")
                    })?;
                let ptr = self
                    .device
                    .map_memory(memory, 0, size, vk::MemoryMapFlags::empty())
                    .map_err(|e| {
                        self.device.destroy_buffer(buffer, None);
                        self.device.free_memory(memory, None);
                        format!("map_memory (chamber): {e:?}")
                    })?;
                std::ptr::copy_nonoverlapping(data.as_ptr(), ptr as *mut u8, data.len());
                self.device.unmap_memory(memory);
            }
            Ok((buffer, memory))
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
