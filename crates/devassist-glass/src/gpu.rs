// Copied from Quill (pencraft) app/src/gpu.rs at 6c6a0cc.
// Imports: `crate::app::lock` is `crate::sync::lock`.
// Renamed: `install_for_tests` is `install_own_device`, public and in every build (no longer `#[cfg(test)]`).
// Its doc text is Quill's, written when it was test-only.
// New code, not from Quill: `ADAPTER`, which `install_own_device` fills with its adapter's kind, and `software`;
// `Input::key`, `new_key` and `Gpu::inputs`, which keep the textures of the inputs that come again.

//! Runs a compiled shader on the GPU and reads the picture it drew back into memory.
//!
//! The app's window is drawn by eframe through wgpu; this borrows that same device. A shader is run once, over
//! a picture-sized target, and the result joins the other baked effect pictures, so the GPU isn't asked again
//! until the layer or the shader changes.

use std::borrow::Cow;
use std::collections::HashMap;
use std::future::Future;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, OnceLock};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use crate::shader::Program;
use crate::sync::lock;

/// The triangle that covers the whole target; the shader file is the fragment half.
const VERTEX: &str = "
@vertex
fn main(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let corner = vec2<f32>(f32((index << 1u) & 2u), f32(index & 2u));
    return vec4<f32>(corner * 2.0 - 1.0, 0.0, 1.0);
}
";
/// Pictures are premultiplied bytes that are blended as they are, like egui's own textures.
const FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
/// Rows of a texture copied to a buffer start at multiples of this many bytes.
const ROW_ALIGN: u32 = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
/// How long to wait for the GPU to hand a picture back.
const PATIENCE: Duration = Duration::from_secs(5);
/// How many inputs with a key the device keeps as textures, the last used: two for each blur of glass a window's panes
/// use (their body and their rim), with room to spare.
const INPUTS_KEPT: usize = 8;

/// The window's GPU device, with what has been built on it for shaders.
struct Gpu {
    device: wgpu::Device,
    queue: wgpu::Queue,
    vertex: wgpu::ShaderModule,
    /// A shader's pipeline and the layout of its inputs, by a hash of its source.
    pipelines: Mutex<HashMap<u64, Arc<Built>>>,
    /// Held while one picture is drawn and read back.
    busy: Mutex<()>,
    /// The textures of the last inputs that came with a key, the last used last: each key, its size and its texture.
    inputs: Mutex<Vec<KeptInput>>,
    /// The two samplers inputs are read with: mirroring past their edges, and repeating their edge pixels.
    samplers: [wgpu::Sampler; 2],
}

/// An input's texture kept on the device: its key, its size and the texture.
type KeptInput = (u64, (u32, u32), wgpu::Texture);

struct Built {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
}

static GPU: OnceLock<Gpu> = OnceLock::new();

/// The kind of adapter `install_own_device` made its device on.
// New code, not from Quill.
static ADAPTER: OnceLock<wgpu::DeviceType> = OnceLock::new();

/// Whether the device [`install_own_device`] made runs on a software adapter (the CPU), such as WARP or lavapipe
/// on a build server. False when it made none, and for a device a window lent with [`install`].
// New code, not from Quill.
#[must_use]
pub fn software() -> bool {
    ADAPTER.get() == Some(&wgpu::DeviceType::Cpu)
}

/// Keeps the window's device for running shaders. Called once at start-up; without it shaders aren't drawn.
pub fn install(device: wgpu::Device, queue: wgpu::Queue) {
    let vertex = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shader effect vertex"),
        source: wgpu::ShaderSource::Wgsl(Cow::Borrowed(VERTEX)),
    });
    // A second call would only find the same device already kept.
    let sampler = |address| {
        device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("shader effect sampler"),
            address_mode_u: address,
            address_mode_v: address,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        })
    };
    let samplers = [sampler(wgpu::AddressMode::MirrorRepeat), sampler(wgpu::AddressMode::ClampToEdge)];
    let _ = GPU.set(Gpu { device, queue, vertex, pipelines: Mutex::default(), busy: Mutex::default(), inputs: Mutex::default(), samplers });
}

/// Whether there is a GPU device to run shaders on.
#[must_use]
pub fn ready() -> bool {
    GPU.get().is_some()
}

/// Makes a GPU device of the test's own and keeps it for shaders, since a test has no window to borrow one
/// from. Returns whether there is a device now; a machine without any adapter has none.
// Human: `WGPU_BACKEND` and `WGPU_ADAPTER_NAME` pick the adapter, so a build server can run these tests on a
// software adapter (for example `WGPU_BACKEND=vulkan` with lavapipe, or `dx12` with WARP).
pub fn install_own_device() -> bool {
    /// The value of a future that only has to be asked again until it is ready.
    fn wait<T>(future: impl Future<Output = T>) -> T {
        let mut future = std::pin::pin!(future);
        loop {
            if let Poll::Ready(value) = future.as_mut().poll(&mut Context::from_waker(Waker::noop())) {
                return value;
            }
            std::thread::yield_now();
        }
    }
    static TRIED: OnceLock<()> = OnceLock::new();
    TRIED.get_or_init(|| {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
        let Ok(adapter) = wait(instance.request_adapter(&wgpu::RequestAdapterOptions::default())) else { return };
        if let Ok((device, queue)) = wait(adapter.request_device(&wgpu::DeviceDescriptor::default())) {
            let _ = ADAPTER.set(adapter.get_info().device_type);
            install(device, queue);
        }
    });
    ready()
}

/// A picture a shader samples: premultiplied RGBA bytes, row by row from the top.
pub struct Input<'a> {
    /// The bytes, four a pixel.
    pub rgba: &'a [u8],
    /// Width in pixels.
    pub w: u32,
    /// Height in pixels.
    pub h: u32,
    /// Whether the picture mirrors past its edges; else its edge pixels repeat.
    pub mirror: bool,
    /// A number that names these bytes for as long as they are given under it ([`new_key`]): the device keeps the
    /// texture made of them and uses it again when they come again, instead of copying them to the GPU again. `None`
    /// for bytes given once.
    pub key: Option<u64>,
}

/// A number no other call gives, for [`Input::key`].
#[must_use]
pub fn new_key() -> u64 {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
}

/// The value of a future that is ready at once, as wgpu's are outside the browser.
fn at_once<T>(future: impl Future<Output = T>) -> Option<T> {
    let future = std::pin::pin!(future);
    match future.poll(&mut Context::from_waker(Waker::noop())) {
        Poll::Ready(value) => Some(value),
        Poll::Pending => None,
    }
}

/// Runs `program` over a target of `size` pixels with the uniform bytes `block` and one input for each of its
/// samplers, in the order the shader declares them. Returns the target's premultiplied RGBA bytes.
///
/// # Errors
/// A sentence when there is no GPU, an input doesn't fit, or the GPU refuses the shader.
// Agent: BLOCKS the calling thread until the GPU has drawn (at most `PATIENCE`); MAIN-THREAD in practice.
pub fn run(program: &Program, size: (u32, u32), block: &[u8], inputs: &[Input<'_>]) -> Result<Vec<u8>, String> {
    let gpu = GPU.get().ok_or("this window has no GPU device to run shaders on")?;
    let limit = gpu.device.limits().max_texture_dimension_2d;
    if size.0 == 0 || size.1 == 0 || size.0 > limit || size.1 > limit {
        return Err(format!("a picture of {} × {} pixels doesn't fit the GPU", size.0, size.1));
    }
    // Human: without this scope a shader the GPU refuses would end the app; with it the refusal comes back
    // as an error and the layer is drawn unshaded.
    // Human: one picture at a time. Two threads waiting on the same device could each end the other's wait
    // before its own picture had come back, and the layer was then drawn without its shader.
    let _one_at_a_time = lock(&gpu.busy);
    let scope = gpu.device.push_error_scope(wgpu::ErrorFilter::Validation);
    let drawn = gpu.draw(program, size, block, inputs);
    match at_once(scope.pop()) {
        Some(None) => drawn,
        Some(Some(error)) => Err(error.to_string()),
        None => Err("the GPU didn't say whether the shader ran".to_owned()),
    }
}

impl Gpu {
    /// The pipeline for `program`, built on first use.
    fn built(&self, program: &Program) -> Arc<Built> {
        let mut hasher = DefaultHasher::new();
        program.glsl.hash(&mut hasher);
        let key = hasher.finish();
        if let Some(built) = lock(&self.pipelines).get(&key) {
            return built.clone();
        }
        let samplers = program.uniforms.iter().filter(|u| u.ty == crate::shader::Type::Sampler).count();
        let mut entries = vec![wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer { ty: wgpu::BufferBindingType::Uniform, has_dynamic_offset: false, min_binding_size: None },
            count: None,
        }];
        for index in 0..u32::try_from(samplers).unwrap_or(0) {
            entries.push(wgpu::BindGroupLayoutEntry {
                binding: 1 + 2 * index,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            });
            entries.push(wgpu::BindGroupLayoutEntry {
                binding: 2 + 2 * index,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            });
        }
        let layout =
            self.device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor { label: Some("shader effect inputs"), entries: &entries });
        let fragment = self.device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("shader effect"),
            source: wgpu::ShaderSource::Glsl { shader: Cow::Borrowed(&program.glsl), stage: wgpu::naga::ShaderStage::Fragment, defines: &[] },
        });
        let pipeline_layout = self.device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("shader effect"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let pipeline = self.device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("shader effect"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &self.vertex,
                entry_point: Some("main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &fragment,
                entry_point: Some("main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState { format: FORMAT, blend: None, write_mask: wgpu::ColorWrites::ALL })],
            }),
            multiview_mask: None,
            cache: None,
        });
        let built = Arc::new(Built { pipeline, layout });
        lock(&self.pipelines).insert(key, built.clone());
        built
    }

    fn texture(&self, size: (u32, u32), usage: wgpu::TextureUsages) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shader effect picture"),
            size: wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: FORMAT,
            usage,
            view_formats: &[],
        })
    }

    /// The texture of `input`: the one kept under its key when it has one of that size, else made of its bytes now
    /// (and kept under its key, the one used longest ago going when there are more than [`INPUTS_KEPT`]). One found is
    /// the last used now.
    fn input_texture(&self, input: &Input<'_>) -> wgpu::Texture {
        let size = (input.w, input.h);
        if let Some(key) = input.key {
            let mut kept = lock(&self.inputs);
            if let Some(at) = kept.iter().position(|(other, at, _)| *other == key && *at == size) {
                let found = kept.remove(at);
                let texture = found.2.clone();
                kept.push(found);
                return texture;
            }
        }
        let texture = self.texture(size, wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo { texture: &texture, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            input.rgba,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(input.w * 4), rows_per_image: Some(input.h) },
            wgpu::Extent3d { width: input.w, height: input.h, depth_or_array_layers: 1 },
        );
        if let Some(key) = input.key {
            let mut kept = lock(&self.inputs);
            kept.retain(|(other, ..)| *other != key);
            kept.push((key, size, texture.clone()));
            let over = kept.len().saturating_sub(INPUTS_KEPT);
            kept.drain(..over);
        }
        texture
    }

    /// The keys of the inputs kept, the one used longest ago first.
    #[cfg(test)]
    fn kept_keys(&self) -> Vec<u64> {
        lock(&self.inputs).iter().map(|(key, ..)| *key).collect()
    }

    fn draw(&self, program: &Program, size: (u32, u32), block: &[u8], inputs: &[Input<'_>]) -> Result<Vec<u8>, String> {
        let built = self.built(program);
        let uniforms = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shader effect uniforms"),
            size: u64::try_from(block.len().max(16)).map_err(|e| e.to_string())?,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&uniforms, 0, block);
        let mut views = Vec::new();
        let mut samplers = Vec::new();
        for input in inputs {
            let bytes = usize::try_from(u64::from(input.w) * u64::from(input.h) * 4).map_err(|e| e.to_string())?;
            if input.w == 0 || input.h == 0 || input.rgba.len() != bytes {
                return Err("a picture given to the shader has the wrong size".to_owned());
            }
            let texture = self.input_texture(input);
            views.push(texture.create_view(&wgpu::TextureViewDescriptor::default()));
            samplers.push(&self.samplers[usize::from(!input.mirror)]);
        }
        let mut entries = vec![wgpu::BindGroupEntry { binding: 0, resource: uniforms.as_entire_binding() }];
        for (index, (view, sampler)) in (0_u32..).zip(views.iter().zip(&samplers)) {
            entries.push(wgpu::BindGroupEntry { binding: 1 + 2 * index, resource: wgpu::BindingResource::TextureView(view) });
            entries.push(wgpu::BindGroupEntry { binding: 2 + 2 * index, resource: wgpu::BindingResource::Sampler(sampler) });
        }
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("shader effect inputs"),
            layout: &built.layout,
            entries: &entries,
        });

        let target = self.texture(size, wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC);
        let view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let row = (size.0 * 4).next_multiple_of(ROW_ALIGN);
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shader effect readback"),
            size: u64::from(row) * u64::from(size.1),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("shader effect") });
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("shader effect"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations { load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT), store: wgpu::StoreOp::Store },
                })],
                ..Default::default()
            });
            pass.set_pipeline(&built.pipeline);
            pass.set_bind_group(0, &bind_group, &[]);
            pass.draw(0..3, 0..1);
        }
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo { texture: &target, mip_level: 0, origin: wgpu::Origin3d::ZERO, aspect: wgpu::TextureAspect::All },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: Some(size.1) },
            },
            wgpu::Extent3d { width: size.0, height: size.1, depth_or_array_layers: 1 },
        );
        self.queue.submit([encoder.finish()]);

        let (sent, mapped) = std::sync::mpsc::channel();
        readback.map_async(wgpu::MapMode::Read, .., move |result| {
            // The receiver is only gone when this call has already given up waiting.
            let _ = sent.send(result);
        });
        self.device.poll(wgpu::PollType::Wait { submission_index: None, timeout: Some(PATIENCE) }).map_err(|e| e.to_string())?;
        mapped.recv_timeout(PATIENCE).map_err(|_| "the GPU didn't hand the picture back")?.map_err(|e| e.to_string())?;
        let data = readback.get_mapped_range(..).map_err(|e| e.to_string())?;
        let (row, width) = (usize::try_from(row).map_err(|e| e.to_string())?, usize::try_from(size.0 * 4).map_err(|e| e.to_string())?);
        // Row by row, each cut to the picture's width: the rows of the readback are padded to `ROW_ALIGN`.
        let mut bytes = Vec::with_capacity(width * usize::try_from(size.1).map_err(|e| e.to_string())?);
        for line in data.chunks(row) {
            bytes.extend_from_slice(line.get(..width).unwrap_or(&[]));
        }
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inputs_kept_are_the_last_used_and_no_more() {
        if !crate::gpu::install_own_device() {
            return;
        }
        let Some(gpu) = GPU.get() else { return };
        let bytes = [0_u8; 16];
        let input = |key| Input { rgba: &bytes, w: 2, h: 2, mirror: true, key: Some(key) };
        let keys: Vec<u64> = (0..=INPUTS_KEPT).map(|_| new_key()).collect();
        // Other tests may share the device: only these keys are looked at.
        let ours = |gpu: &Gpu| gpu.kept_keys().into_iter().filter(|key| keys.contains(key)).collect::<Vec<u64>>();
        for key in &keys[..INPUTS_KEPT] {
            gpu.input_texture(&input(*key));
        }
        // The first is used again: it is the last used now, so the next new one pushes out the second.
        gpu.input_texture(&input(keys[0]));
        gpu.input_texture(&input(keys[INPUTS_KEPT]));
        let kept = ours(gpu);
        assert!(kept.len() <= INPUTS_KEPT, "{kept:?}");
        assert!(!kept.contains(&keys[1]), "the one used longest ago stayed: {kept:?}");
        assert!(kept.contains(&keys[0]) && kept.contains(&keys[INPUTS_KEPT]), "{kept:?}");
        // A key of another size is another picture.
        let large = [0_u8; 64];
        gpu.input_texture(&Input { rgba: &large, w: 4, h: 4, mirror: true, key: Some(keys[0]) });
        assert_eq!(lock(&gpu.inputs).iter().filter(|(key, ..)| *key == keys[0]).map(|(_, size, _)| *size).collect::<Vec<_>>(), [(4, 4)]);
    }
}
