//! Draws figures on the GPU, in windows or in an image.

use crate::figure::{Figure, GROUPS, MAX_PRIMS, MAX_STROKES, Prim, Stroke};
use crate::sprite::Atlas;
use bytemuck::Zeroable;
use glam::{Vec2, vec2};
use std::{collections::HashMap, fmt};

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Scene {
    view: [f32; 4],
    place: [f32; 4],
    shadow: [f32; 4],
    fur: [f32; 4],
    line: [f32; 4],
    ears: [f32; 4],
    bounds: [f32; 4],
    screen: [f32; 4],
    sprite_from: [f32; 4],
    sprite_to: [f32; 4],
    tints: [[f32; 4]; GROUPS],
    pads: [[f32; 4]; 4],
    prims: [Prim; MAX_PRIMS],
    strokes: [Stroke; MAX_STROKES],
}

/// Computes a conservative 2D bounding box `(min_x, min_y, max_x, max_y)` in cat units
/// covering every primitive (with outline + drop shadow halo), ground shadow, paw pad, and stroke.
fn figure_bounds(figure: &Figure) -> [f32; 4] {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    let mut expand = |x0: f32, y0: f32, x1: f32, y1: f32| {
        min_x = min_x.min(x0);
        min_y = min_y.min(y0);
        max_x = max_x.max(x1);
        max_y = max_y.max(y1);
    };

    let pad = figure.outline_w + 14.0;
    for pr in &figure.prims {
        match pr.kind() {
            0 => {
                let r = pr.a[3].max(pr.b[3]) + pad;
                expand(
                    pr.a[0].min(pr.b[0]) - r,
                    pr.a[1].min(pr.b[1]) - r,
                    pr.a[0].max(pr.b[0]) + r,
                    pr.a[1].max(pr.b[1]) + r,
                );
            }
            1 => {
                let r = pr.a[3] + pad;
                expand(pr.a[0] - r, pr.a[1] - r, pr.a[0] + r, pr.a[1] + r);
            }
            _ => {
                let r = pr.a[3] + pad;
                expand(
                    pr.a[0].min(pr.b[0]).min(pr.c[0]) - r,
                    pr.a[1].min(pr.b[1]).min(pr.c[1]) - r,
                    pr.a[0].max(pr.b[0]).max(pr.c[0]) + r,
                    pr.a[1].max(pr.b[1]).max(pr.c[1]) + r,
                );
            }
        }
    }

    if figure.shadow_radius > 0.0 && figure.shadow_alpha > 0.0 {
        let rx = figure.shadow_radii.x * 1.45;
        let ry = figure.shadow_radii.y * 1.45;
        expand(
            figure.shadow_center.x - rx,
            figure.shadow_center.y - ry,
            figure.shadow_center.x + rx,
            figure.shadow_center.y + ry,
        );
    }

    if let Some(sprite) = &figure.sprite {
        let [left, top, right, bottom] = sprite.to;
        expand(left, top, right, bottom);
    }

    for g in &figure.pads {
        let rx = g[2] + 4.5;
        let ry = rx * 0.52;
        expand(g[0] - rx, g[1] - ry, g[0] + rx, g[1] + ry);
    }

    for s in &figure.strokes {
        let kind = s.more[0];
        if kind == 1.0 || kind == 3.0 {
            let rx = s.b[0].abs() + s.b[2].abs() + s.a[3].abs() + 2.5;
            let ry = s.b[1].abs() + s.b[3].abs() + s.a[3].abs() + 2.5;
            expand(s.a[0] - rx, s.a[1] - ry, s.a[0] + rx, s.a[1] + ry);
        } else if kind == 2.0 {
            let r = s.a[3].abs() * 1.25 + 2.5;
            expand(s.a[0] - r, s.a[1] - r, s.a[0] + r, s.a[1] + r);
        } else if kind == 4.0 {
            let r = s.more[1].abs().max(s.b[3].abs()) + s.a[3].abs() + 2.5;
            expand(
                s.a[0].min(s.b[0]) - r,
                s.a[1].min(s.b[1]) - r,
                s.a[0].max(s.b[0]) + r,
                s.a[1].max(s.b[1]) + r,
            );
        } else {
            let r = s.a[3].max(s.b[3]) + 2.5;
            expand(
                s.a[0].min(s.b[0]) - r,
                s.a[1].min(s.b[1]) - r,
                s.a[0].max(s.b[0]) + r,
                s.a[1].max(s.b[1]) + r,
            );
        }
    }

    if min_x.is_finite() { [min_x, min_y, max_x, max_y] } else { [0.0; 4] }
}

#[derive(Debug)]
pub struct Error(String);

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the GPU cannot draw the cat: {}", self.0)
    }
}

impl std::error::Error for Error {}

fn error(e: impl fmt::Display) -> Error {
    Error(e.to_string())
}

/// Divides the colors of premultiplied RGBA by how opaque they are.
pub fn unmultiply(pixels: &mut [u8]) {
    for pixel in pixels.as_chunks_mut::<4>().0 {
        let alpha = u32::from(pixel[3]).max(1);
        for channel in &mut pixel[..3] {
            *channel = (u32::from(*channel) * 255 / alpha).min(255) as u8;
        }
    }
}

/// What became of a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Drawn {
    Yes,
    /// Nothing can show now, as while the display is off.
    NotNow,
}

/// Puts an image and its smaller levels, premultiplied, where the shader can read them.
fn upload(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    [width, height]: [u32; 2],
    levels: &[&[u8]],
) -> wgpu::BindGroup {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: None,
        size: wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        mip_level_count: levels.len() as u32,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
        texture_binding_view_dimension: None,
    });
    for (level, pixels) in levels.iter().enumerate() {
        let (width, height) = (width >> level, height >> level);
        queue.write_texture(
            wgpu::TexelCopyTextureInfo { mip_level: level as u32, ..texture.as_image_copy() },
            pixels,
            wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(width * 4), rows_per_image: None },
            wgpu::Extent3d { width, height, depth_or_array_layers: 1 },
        );
    }
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: None,
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&texture.create_view(&Default::default())),
            },
            wgpu::BindGroupEntry { binding: 1, resource: wgpu::BindingResource::Sampler(&sampler) },
        ],
    })
}

pub struct Renderer {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    shader: wgpu::ShaderModule,
    layout: wgpu::BindGroupLayout,
    sheet_layout: wgpu::BindGroupLayout,
    /// The sprite sheet to draw from, or a single empty pixel.
    sheet: wgpu::BindGroup,
    pipelines: HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>,
}

/// A window's surface, with the values its shader reads.
pub struct Canvas {
    surface: wgpu::Surface<'static>,
    config: wgpu::SurfaceConfiguration,
    scene: SceneBuffer,
}

struct SceneBuffer {
    buffer: wgpu::Buffer,
    group: wgpu::BindGroup,
}

impl Renderer {
    /// `target` is a window the renderer will draw in, if there is one.
    pub fn new(target: Option<wgpu::SurfaceTarget<'static>>) -> Result<(Self, Option<wgpu::Surface<'static>>), Error> {
        let mut options = wgpu::InstanceDescriptor::new_without_display_handle();
        // Of the ways to present on Windows, only this one keeps transparency.
        options.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
        let instance = wgpu::Instance::new(options);
        let surface = target.map(|t| instance.create_surface(t)).transpose().map_err(error)?;
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::LowPower,
            compatible_surface: surface.as_ref(),
            ..Default::default()
        }))
        .map_err(error)?;
        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            memory_hints: wgpu::MemoryHints::MemoryUsage,
            ..Default::default()
        }))
        .map_err(error)?;

        let shader = device.create_shader_module(wgpu::include_wgsl!("figure.wgsl"));
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let sheet_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: None,
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                ),
                entry(1, wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering)),
            ],
        });
        let sheet = upload(&device, &queue, &sheet_layout, [1, 1], &[&[0; 4]]);
        let pipelines = HashMap::new();
        let renderer =
            Renderer { instance, adapter, device, queue, shader, layout, sheet_layout, sheet, pipelines };
        Ok((renderer, surface))
    }

    /// Sets the sheet that figures with a sprite are drawn from.
    pub fn set_atlas(&mut self, atlas: Option<&Atlas>) {
        let levels: Vec<&[u8]> = atlas.map_or(vec![&[0; 4]], |a| a.levels.iter().map(Vec::as_slice).collect());
        let size = atlas.map_or([1, 1], |a| a.size);
        self.sheet = upload(&self.device, &self.queue, &self.sheet_layout, size, &levels);
    }

    pub fn surface(&self, target: wgpu::SurfaceTarget<'static>) -> Result<wgpu::Surface<'static>, Error> {
        self.instance.create_surface(target).map_err(error)
    }

    pub fn canvas(&mut self, surface: wgpu::Surface<'static>, size: u32) -> Result<Canvas, Error> {
        let caps = surface.get_capabilities(&self.adapter);
        let format = *caps
            .formats
            .iter()
            .find(|f| matches!(f, wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Rgba8Unorm))
            .ok_or_else(|| error("no plain 8-bit format"))?;
        use wgpu::CompositeAlphaMode::{PostMultiplied, PreMultiplied};
        let alpha_mode = [PreMultiplied, PostMultiplied]
            .into_iter()
            .find(|m| caps.alpha_modes.contains(m))
            .ok_or_else(|| error("no transparent windows"))?;
        let mut config = surface
            .get_default_config(&self.adapter, size, size)
            .ok_or_else(|| error("the window cannot be drawn in"))?;
        config.format = format;
        config.alpha_mode = alpha_mode;
        config.present_mode = wgpu::PresentMode::Fifo;
        config.desired_maximum_frame_latency = 2;
        surface.configure(&self.device, &config);
        self.prepare(format);
        Ok(Canvas { surface, config, scene: self.scene() })
    }

    fn scene(&self) -> SceneBuffer {
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: size_of::<Scene>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.layout,
            entries: &[wgpu::BindGroupEntry { binding: 0, resource: buffer.as_entire_binding() }],
        });
        SceneBuffer { buffer, group }
    }

    fn prepare(&mut self, format: wgpu::TextureFormat) {
        let (device, shader) = (&self.device, &self.shader);
        let layouts = [Some(&self.layout), Some(&self.sheet_layout)];
        self.pipelines.entry(format).or_insert_with(|| {
            let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                label: None,
                bind_group_layouts: &layouts,
                ..Default::default()
            });
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: None,
                layout: Some(&layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: shader,
                    entry_point: Some("fs"),
                    compilation_options: Default::default(),
                    targets: &[Some(format.into())],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        });
    }

    #[expect(clippy::too_many_arguments, reason = "internal GPU pass encoder")]
    fn encode(
        &self,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        to: &SceneBuffer,
        figure: &Figure,
        origin: Vec2,
        unit: f32,
        size: u32,
    ) -> wgpu::CommandEncoder {
        let mut scene = Scene::zeroed();
        let prim_count = figure.prims.len().min(MAX_PRIMS);
        let stroke_count = figure.strokes.len().min(MAX_STROKES);
        let shadow_on = f32::from(figure.shadow_radius > 0.0);
        let inv_size = 1.0 / (size.max(1) as f32);
        scene.view = [unit, prim_count as f32, figure.marks as f32, stroke_count as f32];
        scene.place = [
            origin.x,
            origin.y,
            figure.shadow_radii.x * shadow_on,
            figure.shadow_radii.y * shadow_on,
        ];
        scene.shadow = [
            figure.shadow_center.x,
            figure.shadow_center.y,
            figure.shadow_alpha * shadow_on,
            figure.crouch_g,
        ];
        scene.fur = [figure.fur[0], figure.fur[1], figure.fur[2], figure.outline_w];
        scene.line = [figure.line[0], figure.line[1], figure.line[2], figure.pads.len().min(4) as f32];
        scene.ears = [figure.ear_tips[0].x, figure.ear_tips[0].y, figure.ear_tips[1].x, figure.ear_tips[1].y];
        scene.bounds = figure_bounds(figure);
        let flags = [figure.tinted, figure.extras, figure.loose_ears, figure.sprite.is_some()];
        let flags: u32 = flags.iter().enumerate().map(|(i, &on)| u32::from(on) << i).sum();
        scene.screen = [inv_size, inv_size, figure.ball, flags as f32];
        let sprite = figure.sprite.unwrap_or_default();
        (scene.sprite_from, scene.sprite_to) = (sprite.from, sprite.to);
        scene.tints = figure.tints.map(|[r, g, b]| [r, g, b, 1.0]);
        for (to_pad, from_pad) in scene.pads.iter_mut().zip(&figure.pads) {
            *to_pad = *from_pad;
        }
        scene.prims[..prim_count].copy_from_slice(&figure.prims[..prim_count]);
        scene.strokes[..stroke_count].copy_from_slice(&figure.strokes[..stroke_count]);
        self.queue.write_buffer(&to.buffer, 0, bytemuck::bytes_of(&scene));

        let mut encoder = self.device.create_command_encoder(&Default::default());
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipelines[&format]);
        pass.set_bind_group(0, &to.group, &[]);
        pass.set_bind_group(1, &self.sheet, &[]);
        pass.draw(0..6, 0..1);
        drop(pass);
        encoder
    }

    /// Draws `figure` with its origin at `origin`, in pixels, at `unit` pixels
    /// a unit. `before_present` runs once the frame is ready to show.
    pub fn draw(
        &self,
        canvas: &mut Canvas,
        figure: &Figure,
        origin: Vec2,
        unit: f32,
        before_present: impl FnOnce(),
    ) -> Drawn {
        use wgpu::CurrentSurfaceTexture as Current;
        let frame = match canvas.surface.get_current_texture() {
            Current::Success(frame) => frame,
            Current::Suboptimal(_) | Current::Outdated | Current::Lost => {
                canvas.surface.configure(&self.device, &canvas.config);
                match canvas.surface.get_current_texture() {
                    Current::Success(frame) | Current::Suboptimal(frame) => frame,
                    _ => return Drawn::NotNow,
                }
            }
            Current::Timeout | Current::Occluded | Current::Validation => return Drawn::NotNow,
        };
        let view = frame.texture.create_view(&Default::default());
        let encoder = self.encode(&view, canvas.config.format, &canvas.scene, figure, origin, unit, canvas.config.width);
        self.queue.submit([encoder.finish()]);
        before_present();
        self.queue.present(frame);
        Drawn::Yes
    }

    pub fn resize(&self, canvas: &mut Canvas, size: u32) {
        if canvas.config.width != size {
            (canvas.config.width, canvas.config.height) = (size, size);
            canvas.surface.configure(&self.device, &canvas.config);
        }
    }

    /// Draws a figure in the middle of a square image, as large as makes the
    /// longer of its sides `fill` pixels.
    pub fn fitted(&mut self, figure: &Figure, fill: f32, size: u32) -> Result<Vec<u8>, Error> {
        // Large enough to measure it to a fraction of a pixel, with the origin
        // low because a sprite stands on it.
        const SIDE: u32 = 512;
        const UNIT: f32 = 3.0;
        let from = vec2(0.5, 0.7) * SIDE as f32;
        let large = self.image(figure, from, UNIT, SIDE)?;
        let (mut least, mut most) = (Vec2::MAX, Vec2::MIN);
        for (i, _) in large.as_chunks::<4>().0.iter().enumerate().filter(|(_, pixel)| pixel[3] > 24) {
            let at = vec2((i as u32 % SIDE) as f32, (i as u32 / SIDE) as f32);
            (least, most) = (least.min(at), most.max(at + 1.0));
        }
        if least.x >= most.x {
            return self.image(figure, from, UNIT, size);
        }
        let unit = fill * UNIT / (most - least).max_element();
        let middle = ((least + most) / 2.0 - from) / UNIT;
        self.image(figure, Vec2::splat(size as f32 / 2.0) - middle * unit, unit, size)
    }

    /// Draws a figure in a square image, as premultiplied RGBA.
    pub fn image(&mut self, figure: &Figure, origin: Vec2, unit: f32, size: u32) -> Result<Vec<u8>, Error> {
        let format = wgpu::TextureFormat::Rgba8Unorm;
        self.prepare(format);
        let extent = wgpu::Extent3d { width: size, height: size, depth_or_array_layers: 1 };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
            texture_binding_view_dimension: None,
        });
        let row = (size * 4).next_multiple_of(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT);
        let buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(row * size),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let view = texture.create_view(&Default::default());
        let mut encoder = self.encode(&view, format, &self.scene(), figure, origin, unit, size);
        encoder.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout { offset: 0, bytes_per_row: Some(row), rows_per_image: None },
            },
            extent,
        );
        self.queue.submit([encoder.finish()]);
        buffer.slice(..).map_async(wgpu::MapMode::Read, |_| {});
        self.device.poll(wgpu::PollType::wait_indefinitely()).map_err(error)?;
        let mapped = buffer.slice(..).get_mapped_range().map_err(error)?;
        Ok(mapped.chunks(row as usize).flat_map(|r| &r[..size as usize * 4]).copied().collect())
    }
}
