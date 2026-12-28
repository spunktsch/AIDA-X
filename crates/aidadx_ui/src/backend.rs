//! Hardware-accelerated `wgpu` + `egui-wgpu` rendering backend (`WgpuUiBackend`, `TICKET-006`).
//!
//! Uploads all 7 provenance-embedded Comp 3 HiDPI 3D hardware plates as multi-level
//! premultiplied-alpha `Rgba8UnormSrgb` mipmapped GPU textures with trilinear sampling,
//! drives `AidaUiApp`, and renders either onto a host/window `wgpu::TextureView` or into
//! an offscreen GPU render target (`render_offscreen_rgba`) for headless CI & visual verification.

use std::fmt;

use egui::{Color32, Context, Pos2, RawInput, Rect, TextureId, Vec2};
use egui_wgpu::{Renderer, ScreenDescriptor};

use crate::app::{AidaUiApp, PlateTextureSet};
use crate::assets::{
    decode_ax_baffle_patch, decode_knob_cream_filmstrip, decode_plate, AssetError,
    DecodedRgbaImage, PlateAssetId, AX_BAFFLE_PATCH, KNOB_CREAM_FILMSTRIP,
};
use crate::model::{ParamEditSink, UiModel};
use crate::theme::STAGE_OBSIDIAN;

/// Errors returned while initializing or driving the `wgpu` + `egui` UI backend.
#[derive(Debug)]
pub enum BackendError {
    /// Failed decoding one of the embedded Comp 3 PNG plates.
    Asset(AssetError),
    /// No compatible `wgpu` adapter (hardware GPU or software Vulkan/GL fallback) was found.
    NoAdapter,
    /// `wgpu::Adapter::request_device` failed.
    RequestDevice(wgpu::RequestDeviceError),
    /// Offscreen buffer mapping failed during pixel readback.
    BufferMap(wgpu::BufferAsyncError),
    /// Invalid zero render target dimensions.
    InvalidDimensions { width: u32, height: u32 },
}

impl fmt::Display for BackendError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Asset(e) => write!(f, "{e}"),
            Self::NoAdapter => write!(f, "no compatible wgpu adapter available"),
            Self::RequestDevice(e) => write!(f, "wgpu request_device failed: {e}"),
            Self::BufferMap(e) => write!(f, "wgpu buffer readback failed: {e}"),
            Self::InvalidDimensions { width, height } => {
                write!(f, "invalid render dimensions {width}x{height}")
            }
        }
    }
}

impl std::error::Error for BackendError {}

impl From<AssetError> for BackendError {
    fn from(value: AssetError) -> Self {
        Self::Asset(value)
    }
}

/// Retains the underlying `wgpu::Texture` objects for all 7 mipmapped hardware plates
/// plus the 64-frame world-space-lit cream Bakelite knob filmstrip.
struct MipmappedPlateGpuTextures {
    _textures: Vec<wgpu::Texture>,
    ids: [TextureId; 7],
    knob_filmstrip_id: TextureId,
    ax_baffle_patch_id: TextureId,
}

/// Complete `wgpu` + `egui-wgpu` rendering backend owning the `egui::Context`,
/// `egui_wgpu::Renderer`, 7 trilinear-mipmapped hardware plate textures, and [`AidaUiApp`].
pub struct WgpuUiBackend {
    device: wgpu::Device,
    queue: wgpu::Queue,
    target_format: wgpu::TextureFormat,
    ctx: Context,
    renderer: Renderer,
    _gpu_plates: MipmappedPlateGpuTextures,
    app: AidaUiApp,
}

impl WgpuUiBackend {
    /// Gamma-space render target format matching `egui_wgpu::Renderer::new` recommendations.
    pub const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;

    /// Initializes a headless or window-ready [`WgpuUiBackend`] by requesting the best available
    /// `wgpu` adapter (automatically using hardware Vulkan/Metal/DX12 or software Lavapipe in CI).
    pub fn new_headless() -> Result<Self, BackendError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor {
            backends: wgpu::Backends::all(),
            ..Default::default()
        });

        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: None,
            force_fallback_adapter: false,
        }))
        .or_else(|| {
            pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
                power_preference: wgpu::PowerPreference::LowPower,
                compatible_surface: None,
                force_fallback_adapter: true,
            }))
        })
        .ok_or(BackendError::NoAdapter)?;

        let (device, queue) = pollster::block_on(adapter.request_device(
            &wgpu::DeviceDescriptor {
                label: Some("aidadx_ui_wgpu_device"),
                required_features: wgpu::Features::empty(),
                required_limits:
                    wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits()),
                memory_hints: wgpu::MemoryHints::Performance,
            },
            None,
        ))
        .map_err(BackendError::RequestDevice)?;

        Self::from_device_and_queue(device, queue, Self::OFFSCREEN_FORMAT)
    }

    /// Creates a [`WgpuUiBackend`] from an existing `wgpu::Device`, `wgpu::Queue`, and surface/target
    /// `wgpu::TextureFormat` (used when attaching to a plugin parent window or `winit` surface).
    pub fn from_device_and_queue(
        device: wgpu::Device,
        queue: wgpu::Queue,
        target_format: wgpu::TextureFormat,
    ) -> Result<Self, BackendError> {
        let mut renderer = Renderer::new(&device, target_format, None, 1, true);
        let gpu_plates = upload_mipmapped_plates(&device, &queue, &mut renderer)?;
        let plate_set = PlateTextureSet::from_native_ids(gpu_plates.ids)
            .with_knob_filmstrip(gpu_plates.knob_filmstrip_id)
            .with_ax_baffle_patch(gpu_plates.ax_baffle_patch_id);

        let ctx = Context::default();
        crate::app::install_aida_fonts(&ctx);
        let app = AidaUiApp::with_plate_textures(plate_set);

        Ok(Self {
            device,
            queue,
            target_format,
            ctx,
            renderer,
            _gpu_plates: gpu_plates,
            app,
        })
    }

    /// Returns a reference to the underlying `wgpu::Device`.
    pub const fn device(&self) -> &wgpu::Device {
        &self.device
    }

    /// Returns a reference to the underlying `egui::Context`.
    pub const fn egui_context(&self) -> &Context {
        &self.ctx
    }

    /// Returns a reference to [`AidaUiApp`].
    pub const fn app(&self) -> &AidaUiApp {
        &self.app
    }

    /// Returns the `wgpu::TextureFormat` this renderer targets.
    pub const fn target_format(&self) -> wgpu::TextureFormat {
        self.target_format
    }

    /// Runs one `egui` frame, records + submits the `wgpu` render pass into `target_view`, and
    /// returns `egui::PlatformOutput` for native window cursor / IME handling.
    pub fn render_to_view(
        &mut self,
        target_view: &wgpu::TextureView,
        screen: ScreenDescriptor,
        mut raw_input: RawInput,
        model: &mut UiModel,
        sink: &mut dyn ParamEditSink,
    ) -> egui::PlatformOutput {
        let ppp = screen.pixels_per_point.max(0.5);
        let logical_w = (screen.size_in_pixels[0] as f32) / ppp;
        let logical_h = (screen.size_in_pixels[1] as f32) / ppp;
        raw_input.screen_rect = Some(Rect::from_min_size(
            Pos2::ZERO,
            Vec2::new(logical_w, logical_h),
        ));
        self.ctx.set_pixels_per_point(ppp);

        let full_output = self.ctx.run(raw_input, |ctx| {
            self.app.draw(ctx, model, sink);
        });

        for (id, delta) in &full_output.textures_delta.set {
            self.renderer
                .update_texture(&self.device, &self.queue, *id, delta);
        }

        let paint_jobs = self.ctx.tessellate(full_output.shapes, ppp);
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("aidadx_ui_frame_encoder"),
            });

        self.renderer.update_buffers(
            &self.device,
            &self.queue,
            &mut encoder,
            &paint_jobs,
            &screen,
        );

        let [r, g, b, _] = STAGE_OBSIDIAN.to_array();
        {
            let render_pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("aidadx_ui_egui_pass"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target_view,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: (r as f64) / 255.0,
                            g: (g as f64) / 255.0,
                            b: (b as f64) / 255.0,
                            a: 1.0,
                        }),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: None,
                timestamp_writes: None,
                occlusion_query_set: None,
            });
            let mut static_pass = render_pass.forget_lifetime();
            self.renderer.render(&mut static_pass, &paint_jobs, &screen);
        }

        self.queue.submit(std::iter::once(encoder.finish()));

        for id in &full_output.textures_delta.free {
            self.renderer.free_texture(id);
        }

        full_output.platform_output
    }

    /// Renders a complete frame at `(width_px, height_px)` with `pixels_per_point` (`1.0`, `2.0`, ...)
    /// into an offscreen `wgpu::Texture` and reads back the resulting `RGBA8` image.
    ///
    /// Note: Runs two quick warm-up + final layout passes on the very first render so `egui`'s font
    /// atlas and multi-pass popup/layout state settle completely cleanly.
    pub fn render_offscreen_rgba(
        &mut self,
        width_px: u32,
        height_px: u32,
        pixels_per_point: f32,
        model: &mut UiModel,
        sink: &mut dyn ParamEditSink,
    ) -> Result<DecodedRgbaImage, BackendError> {
        if width_px == 0 || height_px == 0 {
            return Err(BackendError::InvalidDimensions {
                width: width_px,
                height: height_px,
            });
        }

        let target_tex = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("aidadx_ui_offscreen_target"),
            size: wgpu::Extent3d {
                width: width_px,
                height: height_px,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.target_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target_view = target_tex.create_view(&wgpu::TextureViewDescriptor::default());

        let screen = ScreenDescriptor {
            size_in_pixels: [width_px, height_px],
            pixels_per_point,
        };

        // Pass 1 populates glyph atlas; Pass 2 renders final crisp frame.
        let _ = self.render_to_view(&target_view, screen, RawInput::default(), model, sink);
        let screen = ScreenDescriptor {
            size_in_pixels: [width_px, height_px],
            pixels_per_point,
        };
        let _ = self.render_to_view(&target_view, screen, RawInput::default(), model, sink);

        let unpadded_bytes_per_row = width_px * 4;
        let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let padded_bytes_per_row = unpadded_bytes_per_row.div_ceil(align) * align;
        let buffer_size = (padded_bytes_per_row as u64) * (height_px as u64);

        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("aidadx_ui_offscreen_readback"),
            size: buffer_size,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });

        let mut copy_encoder =
            self.device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("aidadx_ui_readback_encoder"),
                });
        copy_encoder.copy_texture_to_buffer(
            wgpu::ImageCopyTexture {
                texture: &target_tex,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::ImageCopyBuffer {
                buffer: &readback,
                layout: wgpu::ImageDataLayout {
                    offset: 0,
                    bytes_per_row: Some(padded_bytes_per_row),
                    rows_per_image: Some(height_px),
                },
            },
            wgpu::Extent3d {
                width: width_px,
                height: height_px,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(copy_encoder.finish()));

        let slice = readback.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |res| {
            let _ = tx.send(res);
        });
        self.device.poll(wgpu::Maintain::Wait);
        rx.recv()
            .expect("map_async callback channel closed")
            .map_err(BackendError::BufferMap)?;

        let mapped = slice.get_mapped_range();
        let mut pixels = Vec::with_capacity((unpadded_bytes_per_row * height_px) as usize);
        for row in 0..(height_px as usize) {
            let start = row * (padded_bytes_per_row as usize);
            let end = start + (unpadded_bytes_per_row as usize);
            pixels.extend_from_slice(&mapped[start..end]);
        }
        drop(mapped);
        readback.unmap();

        Ok(DecodedRgbaImage {
            width: width_px,
            height: height_px,
            pixels,
        })
    }
}

/// Uploads a decoded straight-alpha RGBA8 image as a premultiplied-alpha mipmapped
/// `wgpu::Texture` (`Rgba8UnormSrgb`) and registers it on `egui_wgpu::Renderer`.
fn upload_single_mipmapped_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut Renderer,
    label: &str,
    base: &DecodedRgbaImage,
) -> (wgpu::Texture, TextureId) {
    let mips = base.generate_mipmaps();
    let mip_count = mips.len() as u32;

    let tex = device.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: base.width,
            height: base.height,
            depth_or_array_layers: 1,
        },
        mip_level_count: mip_count,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[wgpu::TextureFormat::Rgba8UnormSrgb],
    });

    for (level, mip) in mips.iter().enumerate() {
        // `egui-wgpu` blends with `SrcFactor::One, DstFactor::OneMinusSrcAlpha`, so every
        // texel in custom `Rgba8UnormSrgb` textures must be gamma-premultiplied (`Color32`).
        let mut premul = Vec::with_capacity(mip.pixels.len());
        for px in mip.pixels.chunks_exact(4) {
            let c = Color32::from_rgba_unmultiplied(px[0], px[1], px[2], px[3]);
            premul.extend_from_slice(&c.to_array());
        }

        queue.write_texture(
            wgpu::ImageCopyTexture {
                texture: &tex,
                mip_level: level as u32,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &premul,
            wgpu::ImageDataLayout {
                offset: 0,
                bytes_per_row: Some(mip.width * 4),
                rows_per_image: Some(mip.height),
            },
            wgpu::Extent3d {
                width: mip.width,
                height: mip.height,
                depth_or_array_layers: 1,
            },
        );
    }

    let view = tex.create_view(&wgpu::TextureViewDescriptor::default());
    let tex_id = renderer.register_native_texture_with_sampler_options(
        device,
        &view,
        wgpu::SamplerDescriptor {
            label: Some(label),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        },
    );

    (tex, tex_id)
}

/// Uploads all 7 Comp 3 HiDPI hardware plates and the 64-frame world-space-lit knob filmstrip
/// to `wgpu` with full premultiplied-alpha mipmap chains and trilinear mipmap filtering.
fn upload_mipmapped_plates(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    renderer: &mut Renderer,
) -> Result<MipmappedPlateGpuTextures, AssetError> {
    let mut textures = Vec::with_capacity(8);
    let mut ids = [TextureId::default(); 7];

    for (idx, plate_id) in PlateAssetId::ALL.into_iter().enumerate() {
        let desc = plate_id.descriptor();
        let base = decode_plate(plate_id)?;
        let (tex, tex_id) =
            upload_single_mipmapped_texture(device, queue, renderer, desc.name, &base);
        ids[idx] = tex_id;
        textures.push(tex);
    }

    let filmstrip = decode_knob_cream_filmstrip()?;
    let (filmstrip_tex, knob_filmstrip_id) = upload_single_mipmapped_texture(
        device,
        queue,
        renderer,
        KNOB_CREAM_FILMSTRIP.name,
        &filmstrip,
    );
    textures.push(filmstrip_tex);

    let patch = decode_ax_baffle_patch()?;
    let (patch_tex, ax_baffle_patch_id) = upload_single_mipmapped_texture(
        device,
        queue,
        renderer,
        AX_BAFFLE_PATCH.0,
        &patch,
    );
    textures.push(patch_tex);

    Ok(MipmappedPlateGpuTextures {
        _textures: textures,
        ids,
        knob_filmstrip_id,
        ax_baffle_patch_id,
    })
}
