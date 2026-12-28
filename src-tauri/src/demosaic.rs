//! Upstream's demosaicing (`decode/demosaic.rs`: `041a4f43`, `80f6e635`, `dbb84900`,
//! `ffaa8793`, `d23c4e17`; CPU port `4a11c30b`): RCD with residual interpolation for Bayer
//! sensors and three-pass Markesteijn for X-Trans, on the GPU (`shaders/demosaic.wgsl`) with a
//! CPU port (`demosaic/cpu.rs`) for when the GPU cannot run it.
//!
//! Wave 5's GPU demosaic step 1 (owner 2026-12-04): the white-balanced camera RGB returns to
//! `raw_processing`, which keeps the fork's colour matrix, highlight compression and
//! orientation. Upstream's develop pass, which takes over from here there, is step 2.

use std::collections::HashMap;
use std::num::NonZeroU64;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use anyhow::{Result, anyhow};
use rawler::RawImageData;
use rawler::cfa::CFALayout;
use rawler::imgop::{Dim2, Point, Rect};
use rawler::rawimage::{RawImage, RawPhotometricInterpretation};
use rayon::prelude::*;
use wgpu::util::DeviceExt;

use crate::image_processing::GpuContext;

mod cpu;

const SHADER: &str = include_str!("shaders/demosaic.wgsl");
const WORKGROUP: u32 = 8;
const TILE_BUDGET: u64 = 320 << 20;
const MAX_TILE: u32 = 2048;
const RAW_ROW_SLACK: usize = 8;
/// Smallest side of a sensor area worth demosaicing here.
pub(crate) const MIN_DOMAIN: usize = 64;
/// Bytes of one demosaiced pixel (camera RGB, `f32` each).
const PIXEL_BYTES: usize = 12;
/// Pixels copied back from the GPU at a time (48 MB), so the staging buffer stays small.
const READBACK_PIXELS: usize = 1 << 22;
const GPU_TIMEOUT: Duration = Duration::from_secs(60);
/// `blur_radius`: darkest green photosite it compares, clipping level, and how much brighter a
/// photosite must be than all its green neighbours to count as a lone hot pixel.
const BLUR_FLOOR: f32 = 1000.0 / 65535.0;
const BLUR_CLIP: f32 = 0.98;
const BLUR_LONE_RATIO: f32 = 4.0;
/// `read_noise`/`lift` (upstream `798e846a`): the pedestal in read-noise sigmas, the fewest
/// samples below black worth measuring, and the histogram of how far below black they lie
/// (bins over 0–5% of white). The median of a half-normal is 0.6745 sigma.
const PEDESTAL_SIGMAS: f32 = 6.0;
const MIN_SHADOW_SAMPLES: u64 = 4096;
const NOISE_BINS: usize = 4096;
const NOISE_RANGE: f32 = 0.05;
const HALF_NORMAL_MEDIAN: f32 = 0.6745;

const BAYER_STAGES: &[&str] = &[
    "unpack",
    "rcd_vh",
    "rcd_green",
    "rcd_debias_h",
    "rcd_debias_v",
    "rb_prepare",
    "rb_stats",
    "rb_coef",
    "rb_average",
    "rb_tentative",
    "rb_residual",
    "rb_smooth",
];
/// Rows one thread of `rb_tentative` and `rb_out` fills (`RUN` in the shader), and of `rb_coef`
/// (`PAIR`): their vertical sums share the rows they read.
const RUN: u32 = 4;
const PAIR: u32 = 2;

/// Columns and rows one thread of `stage` covers.
fn span(stage: &str) -> (u32, u32) {
    match stage {
        "rb_coef" => (1, PAIR),
        "rb_tentative" | "rb_out" => (1, RUN),
        _ => (1, 1),
    }
}

const MARKESTEIJN_STAGES: &[&str] = &[
    "unpack",
    "xt_minmax",
    "xt_green",
    "xt_solitary_0",
    "xt_redblue_0",
    "xt_greens_0",
    "xt_recalc_0",
    "xt_commit_0",
    "xt_solitary_4",
    "xt_redblue_4",
    "xt_greens_4",
    "xt_recalc_4",
    "xt_commit_4",
    "xt_solitary_4",
    "xt_redblue_4",
    "xt_greens_4",
    "xt_drv",
    "xt_homo",
];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Pattern {
    Bayer,
    XTrans,
}

impl Pattern {
    fn period(self) -> usize {
        match self {
            Pattern::Bayer => 2,
            Pattern::XTrans => 6,
        }
    }

    /// Side of the blocks [`Mosaic::bin`] averages.
    fn bin(self) -> usize {
        match self {
            Pattern::Bayer => 2,
            Pattern::XTrans => 3,
        }
    }

    fn margin(self) -> u32 {
        match self {
            Pattern::Bayer => 40,
            Pattern::XTrans => 32,
        }
    }

    fn texel_bytes(self) -> [u64; 5] {
        match self {
            Pattern::Bayer => [4, 8, 160, 4, 0],
            Pattern::XTrans => [4, 8, 128, 32, 4],
        }
    }

    fn stages(self) -> &'static [&'static str] {
        match self {
            Pattern::Bayer => BAYER_STAGES,
            Pattern::XTrans => MARKESTEIJN_STAGES,
        }
    }

    fn output(self) -> &'static str {
        match self {
            Pattern::Bayer => "rb_out",
            Pattern::XTrans => "xt_out",
        }
    }
}

type Hexagons = [[[[i32; 2]; 8]; 3]; 3];

/// A colour filter array image ready to demosaic: its samples, sensor area, pattern, black
/// levels, scale to 0–1 (white level, no clipping above), white balance and read noise.
pub struct Mosaic<'a> {
    data: &'a RawImageData,
    stride: usize,
    domain: Rect,
    pattern: Pattern,
    colors: [[u8; 6]; 6],
    hex: Hexagons,
    solitary: [usize; 2],
    black: [f32; 4],
    scale: f32,
    wb: [f32; 3],
    /// The sensor's read noise in 0–1 units (`read_noise`), 0 when it cannot be measured.
    noise: f32,
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    tile: [i32; 4],
    inner: [i32; 4],
    domain: [i32; 4],
    strides: [u32; 4],
    pattern: [i32; 4],
    black: [f32; 4],
    wb: [f32; 4],
    lift: [f32; 4],
    colors: [[u32; 4]; 9],
    hex: [[i32; 4]; 36],
}

fn markesteijn_hexagons(colors: &[[u8; 6]; 6]) -> Option<(Hexagons, [usize; 2])> {
    const ORTH: [i32; 12] = [1, 0, 0, 1, -1, 0, 0, -1, 1, 0, 0, 1];
    const PATT: [[i32; 16]; 2] = [
        [0, 1, 0, -1, 2, 0, -1, 0, 1, 1, 1, -1, 0, 0, 0, 0],
        [0, 1, 0, -2, 1, 0, -2, 0, 1, 1, -2, -2, 1, -1, -1, 1],
    ];
    let color = |row: i32, col: i32| colors[row.rem_euclid(6) as usize][col.rem_euclid(6) as usize];
    let mut hex: Hexagons = Default::default();
    let mut filled = [[false; 3]; 3];
    let mut solitary = None;
    for row in 0..3 {
        for col in 0..3 {
            let g = (color(row, col) == 1) as usize;
            let mut ng = 0;
            for d in (0..10).step_by(2) {
                if color(row + ORTH[d], col + ORTH[d + 2]) == 1 {
                    ng = 0;
                } else {
                    ng += 1;
                }
                if ng == 4 {
                    solitary = Some([row as usize, col as usize]);
                }
                if ng == g + 1 {
                    for c in 0..8 {
                        let v = ORTH[d] * PATT[g][c * 2] + ORTH[d + 1] * PATT[g][c * 2 + 1];
                        let h = ORTH[d + 2] * PATT[g][c * 2] + ORTH[d + 3] * PATT[g][c * 2 + 1];
                        hex[row as usize][col as usize][c ^ ((g * 2) & d)] = [h, v];
                    }
                    filled[row as usize][col as usize] = true;
                }
            }
        }
    }
    if !filled.iter().flatten().all(|&f| f) {
        return None;
    }
    Some((hex, solitary?))
}

struct Kernels {
    bind_layout: wgpu::BindGroupLayout,
    pipelines: HashMap<&'static str, wgpu::ComputePipeline>,
}

/// GPU kernels built once per device: the device they belong to and the result of building them.
pub(crate) type Built<K> = Mutex<Option<(Arc<wgpu::Device>, Result<K, String>)>>;

static KERNELS: Built<Kernels> = Mutex::new(None);

/// The GPU decoding runs on: the app's context once it exists (`use_gpu`).
static DECODE_GPU: Mutex<Option<GpuContext>> = Mutex::new(None);

impl Kernels {
    fn new(device: &wgpu::Device) -> Self {
        let buffer = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let mut entries = vec![
            buffer(0, wgpu::BufferBindingType::Uniform),
            buffer(1, wgpu::BufferBindingType::Storage { read_only: true }),
        ];
        entries.extend((2..8).map(|binding| {
            buffer(
                binding,
                wgpu::BufferBindingType::Storage { read_only: false },
            )
        }));
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Demosaic BGL"),
            entries: &entries,
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Demosaic Layout"),
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Demosaic Shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let mut pipelines = HashMap::new();
        for pattern in [Pattern::Bayer, Pattern::XTrans] {
            for entry in pattern.stages().iter().copied().chain([pattern.output()]) {
                pipelines.entry(entry).or_insert_with(|| {
                    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                        label: Some(entry),
                        layout: Some(&pipeline_layout),
                        module: &module,
                        entry_point: Some(entry),
                        compilation_options: Default::default(),
                        cache: None,
                    })
                });
            }
        }
        Self {
            bind_layout,
            pipelines,
        }
    }
}

/// Runs `run` and returns its output with the first GPU error it raised (out of memory,
/// validation, internal), which is then not left to the device's error handler.
pub(crate) fn capture_gpu_error<T>(
    device: &wgpu::Device,
    run: impl FnOnce() -> T,
) -> (T, Option<wgpu::Error>) {
    let out_of_memory = device.push_error_scope(wgpu::ErrorFilter::OutOfMemory);
    let invalid = device.push_error_scope(wgpu::ErrorFilter::Validation);
    let internal = device.push_error_scope(wgpu::ErrorFilter::Internal);
    let output = run();
    let internal = pollster::block_on(internal.pop());
    let invalid = pollster::block_on(invalid.pop());
    let error = pollster::block_on(out_of_memory.pop())
        .or(invalid)
        .or(internal);
    (output, error)
}

/// Runs `run`, failing with the first GPU error it raised (`capture_gpu_error`).
pub(crate) fn scoped<T>(device: &wgpu::Device, run: impl FnOnce() -> Result<T>) -> Result<T> {
    match capture_gpu_error(device, run) {
        (_, Some(error)) => Err(anyhow!("{}", error)),
        (result, None) => result,
    }
}

/// Calls `f` with the kernels in `slot`, built for `device` first if they are missing or
/// belong to another device. A failed build is kept, so it is not retried on every call.
pub(crate) fn with_built<K, T>(
    slot: &Built<K>,
    device: &Arc<wgpu::Device>,
    build: impl FnOnce(&wgpu::Device) -> K,
    f: impl FnOnce(&K) -> Result<T>,
) -> Result<T> {
    let mut guard = slot.lock().unwrap_or_else(|e| e.into_inner());
    if guard
        .as_ref()
        .is_some_and(|(owner, _)| !Arc::ptr_eq(owner, device))
    {
        *guard = None;
    }
    let (_, kernels) = guard.get_or_insert_with(|| {
        let kernels = scoped(device, || Ok(build(device)));
        (Arc::clone(device), kernels.map_err(|e| e.to_string()))
    });
    f(kernels.as_ref().map_err(|e| anyhow!("{}", e))?)
}

fn with_kernels<T>(device: &Arc<wgpu::Device>, f: impl FnOnce(&Kernels) -> Result<T>) -> Result<T> {
    with_built(&KERNELS, device, Kernels::new, f)
}

/// Makes decoding remove hot pixels, demosaic and capture-sharpen on `context`'s GPU and builds
/// their kernels (on a warm-up thread, so the first RAW does not wait for them).
pub fn use_gpu(context: &GpuContext) {
    *DECODE_GPU.lock().unwrap_or_else(|e| e.into_inner()) = Some(context.clone());
    if let Err(e) = with_kernels(&context.device, |_| Ok(())) {
        log::warn!(
            "Demosaicing on the CPU, the GPU could not build its kernels: {}",
            e
        );
    }
    if let Err(e) = crate::capture_sharpening::warm(&context.device) {
        log::warn!(
            "Capture sharpening on the CPU, the GPU could not build its kernels: {}",
            e
        );
    }
    if let Err(e) = crate::hot_pixels::warm(&context.device) {
        log::warn!(
            "Hot pixel removal on the CPU, the GPU could not build its kernels: {}",
            e
        );
    }
}

/// Runs `run` on the decoding GPU, failing with the first GPU error it raised (`scoped`);
/// `None` when there is no decoding GPU.
pub(crate) fn on_decode_gpu<T>(run: impl FnOnce(&GpuContext) -> Result<T>) -> Option<Result<T>> {
    let context = DECODE_GPU
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()?;
    Some(scoped(&context.device, || run(&context)))
}

/// The sensor area that holds the photo: the active area, or the whole image; `None` when it
/// lies outside the image or is narrower than `min_size` either way.
pub(crate) fn active_domain(raw_image: &RawImage, min_size: usize) -> Option<Rect> {
    let domain = raw_image
        .active_area
        .unwrap_or(Rect::new(Point::zero(), raw_image.dim()));
    (domain.p.x + domain.d.w <= raw_image.width
        && domain.p.y + domain.d.h <= raw_image.height
        && domain.d.w >= min_size
        && domain.d.h >= min_size)
        .then_some(domain)
}

/// One black level per 2×2 position (upstream `7ab6241f`); `None` when the levels vary by
/// row or column beyond that (DNG `BlackLevelDeltaH`/`V`) or per sample.
pub(crate) fn black_levels(raw_image: &RawImage) -> Option<[f32; 4]> {
    let black = &raw_image.blacklevel;
    if black.cpp != 1 || black.delta_h.iter().chain(&black.delta_v).any(|d| d.n != 0) {
        return None;
    }
    let area = Rect::new(Point::zero(), raw_image.dim());
    let levels: [f32; 4] = std::array::from_fn(|i| black.level(i / 2, i % 2, 0, area));
    (0..2 * black.height)
        .all(|row| {
            (0..2 * black.width)
                .all(|col| black.level(row, col, 0, area) == levels[(row & 1) * 2 + (col & 1)])
        })
        .then_some(levels)
}

pub(crate) fn white_level(raw_image: &RawImage) -> f32 {
    raw_image
        .whitelevel
        .0
        .first()
        .copied()
        .unwrap_or(u16::MAX as u32) as f32
}

pub(crate) fn whole(binding: u32, buffer: &wgpu::Buffer) -> wgpu::BindGroupEntry<'_> {
    wgpu::BindGroupEntry {
        binding,
        resource: buffer.as_entire_binding(),
    }
}

pub(crate) fn storage(
    device: &wgpu::Device,
    label: &'static str,
    bytes: u64,
    usage: wgpu::BufferUsages,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: bytes.max(16).div_ceil(16) * 16,
        usage,
        mapped_at_creation: false,
    })
}

pub(crate) fn upload(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    offset: usize,
    bytes: &[u8],
) -> Result<()> {
    let size = NonZeroU64::new(bytes.len().div_ceil(4) as u64 * 4)
        .ok_or_else(|| anyhow!("Empty GPU upload"))?;
    let mut view = queue
        .write_buffer_with(buffer, offset as u64, size)
        .ok_or_else(|| anyhow!("GPU upload of {} bytes failed", size))?;
    let (mut data, mut pad) = view.slice(..).split_at(bytes.len());
    data.copy_from_slice(bytes);
    pad.fill(0);
    Ok(())
}

/// Waits until the GPU has finished `submission`, or (`None`) all work submitted so far.
pub(crate) fn wait(device: &wgpu::Device, submission: Option<wgpu::SubmissionIndex>) -> Result<()> {
    device
        .poll(wgpu::PollType::Wait {
            submission_index: submission,
            timeout: Some(GPU_TIMEOUT),
        })
        .map(drop)
        .map_err(|e| anyhow!("Decoding GPU: {}", e))
}

/// Copies `pixels` RGB pixels from `buffer` back, `READBACK_PIXELS` at a time, straight into
/// the result.
fn read_back(context: &GpuContext, buffer: &wgpu::Buffer, pixels: usize) -> Result<Vec<[f32; 3]>> {
    let (device, queue) = (&context.device, &context.queue);
    let mut out = Vec::with_capacity(pixels);
    let band = READBACK_PIXELS.min(pixels);
    let staging = storage(
        device,
        "Demosaic Readback",
        (band * PIXEL_BYTES) as u64,
        wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
    );
    for first in (0..pixels).step_by(band) {
        let size = (band.min(pixels - first) * PIXEL_BYTES) as u64;
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Demosaic Readback Encoder"),
        });
        encoder.copy_buffer_to_buffer(buffer, (first * PIXEL_BYTES) as u64, &staging, 0, size);
        queue.submit(Some(encoder.finish()));

        let slice = staging.slice(..size);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        wait(device, None)?;
        rx.recv()??;
        out.extend_from_slice(bytemuck::cast_slice(&slice.get_mapped_range()?));
        staging.unmap();
    }
    Ok(out)
}

impl<'a> Mosaic<'a> {
    /// The mosaic of `raw_image` with white balance `wb` (camera RGB multipliers), or `None`
    /// when the image is not a Bayer or X-Trans mosaic this can demosaic.
    pub fn new(raw_image: &'a RawImage, wb: [f32; 3]) -> Option<Self> {
        let RawPhotometricInterpretation::Cfa(config) = &raw_image.photometric else {
            return None;
        };
        let len = match &raw_image.data {
            RawImageData::Integer(data) => data.len(),
            RawImageData::Float(data) => data.len(),
        };
        if raw_image.cpp != 1
            || config.layout != CFALayout::Rectangular
            || len < raw_image.width * raw_image.height
            || wb.iter().any(|c| !c.is_finite() || *c <= 0.0)
        {
            return None;
        }
        let pattern = match (config.cfa.width, config.cfa.height) {
            (2, 2) => Pattern::Bayer,
            (6, 6) => Pattern::XTrans,
            _ => return None,
        };
        let colors: [[u8; 6]; 6] =
            std::array::from_fn(|y| std::array::from_fn(|x| config.cfa.color_at(y, x) as u8));
        let counts = [0u8, 1, 2].map(|c| colors.iter().flatten().filter(|&&v| v == c).count());
        if colors.iter().flatten().any(|&c| c > 2) || counts.contains(&0) {
            return None;
        }
        let (hex, solitary) = match pattern {
            Pattern::Bayer => Default::default(),
            Pattern::XTrans if counts == [8, 20, 8] => markesteijn_hexagons(&colors)?,
            Pattern::XTrans => return None,
        };

        let domain = active_domain(raw_image, MIN_DOMAIN)?;
        let black = black_levels(raw_image)?;
        let white = white_level(raw_image);

        let mut mosaic = Self {
            data: &raw_image.data,
            stride: raw_image.width,
            domain,
            pattern,
            colors,
            hex,
            solitary,
            black,
            scale: 1.0 / (white - black[0]).max(1.0),
            wb,
            noise: 0.0,
        };
        mosaic.noise = mosaic.read_noise();
        Some(mosaic)
    }

    /// The read noise (upstream `798e846a`): photosites below black are noise around a black
    /// signal, a half-normal whose median gives sigma. Every other row pair is enough. 0 when
    /// too few photosites lie below black (a camera that clips at black, or no shadows).
    fn read_noise(&self) -> f32 {
        let Rect { p, d } = self.domain;
        let unit = NOISE_BINS as f32 / NOISE_RANGE;
        let hist = (p.y..p.y + d.h)
            .into_par_iter()
            .filter(|y| y & 2 == 0)
            .fold(
                || vec![0u64; NOISE_BINS],
                |mut hist, y| {
                    let line = y * self.stride;
                    let black = &self.black[(y & 1) * 2..(y & 1) * 2 + 2];
                    for x in p.x..p.x + d.w {
                        let below = (black[x & 1] - self.sample(line + x)) * self.scale;
                        if below > 0.0 {
                            hist[((below * unit) as usize).min(NOISE_BINS - 1)] += 1;
                        }
                    }
                    hist
                },
            )
            .reduce(
                || vec![0u64; NOISE_BINS],
                |mut a, b| {
                    a.iter_mut().zip(b).for_each(|(a, b)| *a += b);
                    a
                },
            );
        let total: u64 = hist.iter().sum();
        if total < MIN_SHADOW_SAMPLES {
            return 0.0;
        }
        let mut seen = 0;
        let median = hist
            .iter()
            .position(|&n| {
                seen += n;
                2 * seen >= total
            })
            .unwrap_or(0);
        (median as f32 + 0.5) / unit / HALF_NORMAL_MEDIAN
    }

    /// The pedestal added before demosaicing so the noise below black survives its clamps,
    /// and taken off after it (upstream `798e846a`): per white-balanced channel, then
    /// unbalanced (`w`). Without it the clamps keep only the noise above black, which lifts
    /// and tints the shadows (magenta on Canon CR3 files).
    fn lift(&self) -> [f32; 4] {
        let pedestal = PEDESTAL_SIGMAS * self.noise;
        [
            pedestal * self.wb[0],
            pedestal * self.wb[1],
            pedestal * self.wb[2],
            pedestal,
        ]
    }

    #[inline]
    fn sample(&self, i: usize) -> f32 {
        match self.data {
            RawImageData::Integer(data) => data[i] as f32,
            RawImageData::Float(data) => data[i],
        }
    }

    fn sample_bytes(&self) -> usize {
        match self.data {
            RawImageData::Integer(_) => 2,
            RawImageData::Float(_) => 4,
        }
    }

    /// The sensor area demosaicing reads (`active_domain`).
    pub fn domain(&self) -> Rect {
        self.domain
    }

    /// Upstream's estimate (`699e27db`) of the Gaussian blur radius capture sharpening undoes:
    /// the steepest brightness ratio `r` between diagonal green photosites, skipping clipped
    /// areas and lone hot pixels, gives `σ = sqrt(1 / ln r)` (a sharper sensor allows steeper
    /// steps). `None` for a mosaic without any step.
    pub fn blur_radius(&self) -> Option<f32> {
        let Rect { p, d } = self.domain;
        let (x0, x1) = (p.x + 3, (p.x + d.w).saturating_sub(3));
        let (y0, y1) = (p.y + 2, (p.y + d.h).saturating_sub(3));
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
        let green = |y: usize, x: usize| self.colors[y % 6][x % 6] == 1;
        let value = |y: usize, x: usize| {
            (self.sample(y * self.stride + x) - self.black[(y & 1) * 2 + (x & 1)]) * self.scale
        };
        let unreliable = |(by, bx): (usize, usize), (py, px): (usize, usize), bright: f32| {
            let mut lone = true;
            for y in by - 2..=by + 2 {
                for x in bx - 2..=bx + 2 {
                    if !green(y, x) || (y, x) == (by, bx) || (y, x) == (py, px) {
                        continue;
                    }
                    let v = value(y, x);
                    if v >= BLUR_CLIP {
                        return true;
                    }
                    lone &= v * BLUR_LONE_RATIO < bright;
                }
            }
            lone
        };
        let ratio = (y0..y1)
            .into_par_iter()
            .map(|y| {
                let mut best = 1.0f32;
                for x in (x0..x1).filter(|&x| green(y, x)) {
                    let here = value(y, x);
                    for nx in [x - 1, x + 1].into_iter().filter(|&nx| green(y + 1, nx)) {
                        let there = value(y + 1, nx);
                        let (bright, dim, at, other) = if here > there {
                            (here, there, (y, x), (y + 1, nx))
                        } else {
                            (there, here, (y + 1, nx), (y, x))
                        };
                        if dim > BLUR_FLOOR
                            && bright < BLUR_CLIP
                            && bright > best * dim
                            && !unreliable(at, other, bright)
                        {
                            best = bright / dim;
                        }
                    }
                }
                best
            })
            .reduce(|| 1.0, f32::max);
        (ratio > 1.0).then(|| (1.0 / ratio.ln()).sqrt())
    }

    /// Demosaics `crop` (sensor coordinates, inside [`Self::domain`]): white-balanced camera
    /// RGB, row by row. On the GPU when it can, otherwise with the CPU port (same algorithm).
    pub fn demosaic_crop(&self, crop: Rect) -> Vec<[f32; 3]> {
        let started = Instant::now();
        let gpu = on_decode_gpu(|context| {
            with_kernels(&context.device, |kernels| self.run(kernels, context, crop))
        });
        let (processor, rgb) = match gpu {
            Some(Ok(rgb)) => ("GPU", rgb),
            Some(Err(e)) => {
                log::warn!("Demosaicing on the CPU, the GPU failed: {}", e);
                ("CPU", self.demosaic(crop))
            }
            None => ("CPU", self.demosaic(crop)),
        };
        log::info!(
            "{} demosaic of {}x{} took {:?}",
            processor,
            crop.d.w,
            crop.d.h,
            started.elapsed()
        );
        rgb
    }

    /// `crop` (sensor coordinates, inside [`Self::domain`]) shrunk by averaging each colour
    /// over blocks of one pattern period (2×2 Bayer, 3×3 X-Trans): white-balanced camera RGB at
    /// a quarter (Bayer) or a ninth (X-Trans) of the pixels, and its size. For fast decodes
    /// (thumbnails), after upstream's `Mosaic::bin` (`7ab6241f`); nothing is clamped, so no
    /// pedestal is needed.
    pub fn bin(&self, crop: Rect) -> (Vec<[f32; 3]>, Dim2) {
        let size = self.pattern.bin();
        let align = |start: usize, solitary: usize| match self.pattern {
            Pattern::Bayer => start,
            Pattern::XTrans => start + (solitary + 2 + 3 - start % 3) % 3,
        };
        let x0 = align(crop.p.x, self.solitary[1]);
        let y0 = align(crop.p.y, self.solitary[0]);
        let width = (crop.p.x + crop.d.w).saturating_sub(x0) / size;
        let height = (crop.p.y + crop.d.h).saturating_sub(y0) / size;

        let gain: [[(usize, f32, f32); 6]; 6] = std::array::from_fn(|y| {
            std::array::from_fn(|x| {
                let c = self.colors[y][x] as usize;
                (
                    c,
                    self.black[(y & 1) * 2 + (x & 1)],
                    self.scale * self.wb[c],
                )
            })
        });
        let mut counts = [0f32; 3];
        for y in 0..size {
            for x in 0..size {
                counts[gain[(y0 + y) % 6][(x0 + x) % 6].0] += 1.0;
            }
        }
        let norm = counts.map(|n| 1.0 / n);

        let mut out = vec![[0.0f32; 3]; width * height];
        out.par_chunks_exact_mut(width.max(1))
            .enumerate()
            .for_each(|(by, row)| {
                let top = y0 + by * size;
                for (bx, px) in row.iter_mut().enumerate() {
                    let left = x0 + bx * size;
                    let mut sum = [0.0f32; 3];
                    for y in top..top + size {
                        let line = y * self.stride;
                        let lut = &gain[y % 6];
                        for x in left..left + size {
                            let (c, black, mul) = lut[x % 6];
                            sum[c] += (self.sample(line + x) - black) * mul;
                        }
                    }
                    *px = std::array::from_fn(|c| sum[c] * norm[c]);
                }
            });
        (out, Dim2::new(width, height))
    }

    fn params(&self) -> Params {
        let mut colors = [[0u32; 4]; 9];
        for i in 0..36 {
            colors[i / 4][i % 4] = self.colors[i / 6][i % 6] as u32;
        }
        let mut hex = [[0i32; 4]; 36];
        for row in 0..3 {
            for col in 0..3 {
                for k in 0..8 {
                    let e = (row * 3 + col) * 8 + k;
                    let [dx, dy] = self.hex[row][col][k];
                    hex[e / 2][(e % 2) * 2] = dx;
                    hex[e / 2][(e % 2) * 2 + 1] = dy;
                }
            }
        }
        Params {
            tile: [0; 4],
            inner: [0; 4],
            domain: [
                self.domain.p.x as i32,
                self.domain.p.y as i32,
                (self.domain.p.x + self.domain.d.w) as i32,
                (self.domain.p.y + self.domain.d.h) as i32,
            ],
            strides: [0; 4],
            pattern: [
                self.pattern.period() as i32,
                self.solitary[1] as i32,
                self.solitary[0] as i32,
                (self.sample_bytes() == 4) as i32,
            ],
            black: self.black,
            wb: [self.wb[0], self.wb[1], self.wb[2], self.scale],
            lift: self.lift(),
            colors,
            hex,
        }
    }

    /// Upstream's GPU path (`Mosaic::run`): the raw rows go up as they are, tiles with a
    /// margin run every stage, and the result is read back instead of developed further.
    fn run(&self, kernels: &Kernels, context: &GpuContext, crop: Rect) -> Result<Vec<[f32; 3]>> {
        let started = Instant::now();
        let device = &*context.device;
        let queue = &*context.queue;
        let limits = &context.limits;
        let binding_limit = limits
            .max_storage_buffer_binding_size
            .min(limits.max_buffer_size);
        let alignment = limits.min_storage_buffer_offset_alignment.max(4) as usize;

        let pattern = self.pattern;
        let margin = pattern.margin();
        let texel = pattern.texel_bytes();
        let largest = texel.iter().copied().max().unwrap_or(4);
        let total: u64 = texel.iter().sum();
        let texels = (binding_limit / largest).min(TILE_BUDGET / total);
        let side = ((texels as f64).sqrt() as u32).min(MAX_TILE) / WORKGROUP * WORKGROUP;

        let (crop_w, crop_h) = (crop.d.w as u32, crop.d.h as u32);
        let inner_w = side.saturating_sub(2 * margin).min(crop_w);
        let inner_h = side.saturating_sub(2 * margin).min(crop_h);
        if inner_w < 16 || inner_h < 16 {
            return Err(anyhow!("GPU limits too small for demosaicing"));
        }
        let tile_texels = (inner_w + 2 * margin) as u64 * (inner_h + 2 * margin) as u64;

        let scratch: Vec<wgpu::Buffer> = texel
            .iter()
            .map(|bytes| {
                storage(
                    device,
                    "Demosaic Scratch",
                    tile_texels * bytes,
                    wgpu::BufferUsages::STORAGE,
                )
            })
            .collect();
        let cam = storage(
            device,
            "Demosaic Camera",
            (crop.d.w * crop.d.h * PIXEL_BYTES) as u64,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC,
        );

        let first_row = self.domain.p.y;
        let rows = first_row * self.stride..(first_row + self.domain.d.h) * self.stride;
        let raw_data: &[u8] = match self.data {
            RawImageData::Integer(data) => bytemuck::cast_slice(&data[rows]),
            RawImageData::Float(data) => bytemuck::cast_slice(&data[rows]),
        };
        let bytes = self.sample_bytes();
        let raw_bytes = raw_data.len().div_ceil(4) * 4;
        let raw = storage(
            device,
            "Demosaic Raw",
            raw_bytes as u64,
            wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
        );
        let mut uploaded = 0;

        let base = self.params();
        for y0 in (0..crop_h).step_by(inner_h as usize) {
            let rows = inner_h.min(crop_h - y0);
            let top = (crop.p.y as u32 + y0) as i32 - margin as i32;
            let row_lo = (top - RAW_ROW_SLACK as i32).max(first_row as i32) as usize - first_row;
            let row_hi = ((top + (rows + 2 * margin) as i32) as usize + RAW_ROW_SLACK)
                .min(first_row + self.domain.d.h)
                - first_row;
            let start = row_lo * self.stride * bytes / alignment * alignment;
            let end = ((row_hi * self.stride * bytes).div_ceil(4) * 4).min(raw_bytes);
            let raw_base = first_row * self.stride + start / bytes;
            if end > uploaded {
                upload(
                    queue,
                    &raw,
                    uploaded,
                    &raw_data[uploaded..end.min(raw_data.len())],
                )?;
                uploaded = end;
            }
            let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("Demosaic Encoder"),
            });
            let mut x0 = 0;
            while x0 < crop_w {
                let cols = inner_w.min(crop_w - x0);
                let tile = [cols + 2 * margin, rows + 2 * margin];
                let origin = [(crop.p.x as u32 + x0) as i32 - margin as i32, top];

                let params = Params {
                    tile: [origin[0], origin[1], tile[0] as i32, tile[1] as i32],
                    inner: [margin as i32, margin as i32, cols as i32, rows as i32],
                    strides: [
                        self.stride as u32,
                        raw_base as u32,
                        crop_w,
                        (y0 * crop_w + x0) * 3,
                    ],
                    ..base
                };
                let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("Demosaic Params"),
                    contents: bytemuck::bytes_of(&params),
                    usage: wgpu::BufferUsages::UNIFORM,
                });
                let mut entries = vec![
                    whole(0, &uniform),
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                            buffer: &raw,
                            offset: start as u64,
                            size: NonZeroU64::new((end - start) as u64),
                        }),
                    },
                ];
                entries.extend(
                    scratch
                        .iter()
                        .enumerate()
                        .map(|(i, b)| whole(2 + i as u32, b)),
                );
                entries.push(whole(7, &cam));
                let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Demosaic BG"),
                    layout: &kernels.bind_layout,
                    entries: &entries,
                });

                let mut pass = encoder.begin_compute_pass(&Default::default());
                pass.set_bind_group(0, &bind_group, &[]);
                for stage in pattern.stages() {
                    let (sx, sy) = span(stage);
                    pass.set_pipeline(&kernels.pipelines[stage]);
                    pass.dispatch_workgroups(
                        tile[0].div_ceil(WORKGROUP * sx),
                        tile[1].div_ceil(WORKGROUP * sy),
                        1,
                    );
                }
                let (sx, sy) = span(pattern.output());
                pass.set_pipeline(&kernels.pipelines[pattern.output()]);
                pass.dispatch_workgroups(
                    cols.div_ceil(WORKGROUP * sx),
                    rows.div_ceil(WORKGROUP * sy),
                    1,
                );
                drop(pass);
                x0 += cols;
            }
            queue.submit(Some(encoder.finish()));
        }
        drop((scratch, raw));
        let submitted = started.elapsed();
        wait(device, None)?;
        let computed = started.elapsed();
        let rgb = read_back(context, &cam, crop.d.w * crop.d.h)?;
        log::info!(
            "GPU demosaic parts: upload and setup {:?}, GPU work {:?}, readback {:?}",
            submitted,
            computed - submitted,
            started.elapsed() - computed
        );
        Ok(rgb)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rawler::imgop::Dim2;

    const WIDTH: usize = 200;
    const HEIGHT: usize = 160;
    const BLACK: [f32; 4] = [510.0, 512.0, 514.0, 516.0];
    const WHITE: f32 = 16383.0;
    const WB: [f32; 3] = [2.0, 1.0, 1.5];
    /// Fujifilm's X-Trans layout.
    const XTRANS: [[u8; 6]; 6] = [
        [1, 1, 0, 1, 1, 2],
        [1, 1, 2, 1, 1, 0],
        [2, 0, 1, 0, 2, 1],
        [1, 1, 2, 1, 1, 0],
        [1, 1, 0, 1, 1, 2],
        [0, 2, 1, 2, 0, 1],
    ];

    fn colors(pattern: Pattern) -> [[u8; 6]; 6] {
        match pattern {
            // RGGB
            Pattern::Bayer => {
                std::array::from_fn(|y| std::array::from_fn(|x| [[0, 1], [1, 2]][y % 2][x % 2]))
            }
            Pattern::XTrans => XTRANS,
        }
    }

    /// The sensor samples of `scene` (white-balanced camera RGB at each pixel).
    fn samples(pattern: Pattern, scene: impl Fn(usize, usize) -> [f32; 3]) -> RawImageData {
        let colors = colors(pattern);
        let scale = 1.0 / (WHITE - BLACK[0]);
        RawImageData::Integer(
            (0..WIDTH * HEIGHT)
                .map(|i| {
                    let (x, y) = (i % WIDTH, i / WIDTH);
                    let c = colors[y % 6][x % 6] as usize;
                    let black = BLACK[(y & 1) * 2 + (x & 1)];
                    (black + scene(x, y)[c] / (scale * WB[c])).round() as u16
                })
                .collect(),
        )
    }

    fn mosaic(data: &RawImageData, pattern: Pattern) -> Mosaic<'_> {
        let colors = colors(pattern);
        let (hex, solitary) = match pattern {
            Pattern::Bayer => Default::default(),
            Pattern::XTrans => markesteijn_hexagons(&colors).expect("X-Trans hexagons"),
        };
        let mut mosaic = Mosaic {
            data,
            stride: WIDTH,
            domain: Rect::new(Point::new(4, 2), Dim2::new(WIDTH - 8, HEIGHT - 4)),
            pattern,
            colors,
            hex,
            solitary,
            black: BLACK,
            scale: 1.0 / (WHITE - BLACK[0]),
            wb: WB,
            noise: 0.0,
        };
        mosaic.noise = mosaic.read_noise();
        mosaic
    }

    /// An odd offset inside the domain, so pattern phases and tile origins are exercised.
    fn crop() -> Rect {
        Rect::new(Point::new(7, 5), Dim2::new(WIDTH - 20, HEIGHT - 14))
    }

    fn textured(x: usize, y: usize) -> [f32; 3] {
        let (fx, fy) = (x as f32 / WIDTH as f32, y as f32 / HEIGHT as f32);
        let ripple = 0.15 * (x as f32 * 0.4).sin() * (y as f32 * 0.3).cos();
        let edge = if x > WIDTH / 2 { 0.4 } else { 0.0 };
        [0.2 + 0.6 * fx, 0.4 + ripple, 0.1 + 0.5 * fy + edge]
    }

    #[test]
    fn a_flat_colour_comes_back_white_balanced_and_scaled() {
        let colour = [0.3, 0.5, 0.2];
        for pattern in [Pattern::Bayer, Pattern::XTrans] {
            let data = samples(pattern, |_, _| colour);
            let rgb = mosaic(&data, pattern).demosaic(crop());
            assert_eq!(rgb.len(), crop().d.w * crop().d.h);
            for pixel in rgb {
                for (value, expected) in pixel.iter().zip(colour) {
                    assert!(
                        (value - expected).abs() < 1e-3,
                        "{:?}: {:?} instead of {:?}",
                        pattern as u8,
                        pixel,
                        colour
                    );
                }
            }
        }
    }

    #[test]
    fn the_blur_radius_follows_the_steepest_green_step() {
        for pattern in [Pattern::Bayer, Pattern::XTrans] {
            let flat = samples(pattern, |_, _| [0.3, 0.4, 0.2]);
            assert_eq!(mosaic(&flat, pattern).blur_radius(), None);

            // A hard step from 0.1 to 0.5 in green: ratio 5, so σ = sqrt(1 / ln 5) ≈ 0.79.
            let step = samples(pattern, |x, _| {
                let g = if x >= WIDTH / 2 { 0.5 } else { 0.1 };
                [0.3, g, 0.2]
            });
            let radius = mosaic(&step, pattern).blur_radius().expect("a step");
            let expected = (1.0 / 5f32.ln()).sqrt();
            assert!(
                (radius - expected).abs() < 0.02,
                "{:?}: {} instead of {}",
                pattern as u8,
                radius,
                expected
            );
        }
    }

    /// A black frame with read noise: the noise is measured from the photosites below black,
    /// and the demosaiced black stays at 0 on average. Without the pedestal the clamps keep
    /// only the noise above black, which lifts every channel (the magenta shadow tint).
    #[test]
    fn noise_below_black_is_measured_and_keeps_black_at_zero() {
        const SIGMA: f32 = 8.0;
        let mut state = 12345u32;
        let mut gaussian = move || {
            let mut sum = 0.0;
            for _ in 0..12 {
                state = state.wrapping_mul(1664525).wrapping_add(1013904223);
                sum += (state >> 8) as f32 / (1u32 << 24) as f32;
            }
            sum - 6.0
        };
        for pattern in [Pattern::Bayer, Pattern::XTrans] {
            let data = RawImageData::Integer(
                (0..WIDTH * HEIGHT)
                    .map(|i| {
                        let black = BLACK[((i / WIDTH) & 1) * 2 + ((i % WIDTH) & 1)];
                        (black + SIGMA * gaussian()).round() as u16
                    })
                    .collect(),
            );
            let mut mosaic = mosaic(&data, pattern);
            let expected = SIGMA * mosaic.scale;
            assert!(
                (mosaic.noise - expected).abs() < 0.15 * expected,
                "{:?}: noise {} instead of {}",
                pattern as u8,
                mosaic.noise,
                expected
            );
            let means = |rgb: Vec<[f32; 3]>| {
                let n = rgb.len() as f32;
                [0, 1, 2].map(|c| rgb.iter().map(|p| p[c]).sum::<f32>() / n)
            };
            for (c, mean) in means(mosaic.demosaic(crop())).into_iter().enumerate() {
                assert!(
                    mean.abs() < 0.1 * expected * WB[c],
                    "{:?}: channel {c} black at {mean}",
                    pattern as u8
                );
            }
            mosaic.noise = 0.0;
            for (c, mean) in means(mosaic.demosaic(crop())).into_iter().enumerate() {
                assert!(
                    mean > 0.1 * expected * WB[c],
                    "{:?}: channel {c} not lifted without the pedestal ({mean})",
                    pattern as u8
                );
            }
        }
    }

    #[test]
    fn the_gpu_matches_the_cpu_port() {
        let Some(context) = crate::gpu_processing::headless_gpu_context() else {
            eprintln!("No GPU adapter, skipping");
            return;
        };
        for pattern in [Pattern::Bayer, Pattern::XTrans] {
            let data = samples(pattern, textured);
            let mosaic = mosaic(&data, pattern);
            let gpu = scoped(&context.device, || {
                with_kernels(&context.device, |kernels| {
                    mosaic.run(kernels, &context, crop())
                })
            })
            .expect("GPU demosaic");
            let cpu = mosaic.demosaic(crop());
            assert_eq!(gpu.len(), cpu.len());
            let off = gpu
                .iter()
                .zip(&cpu)
                .filter(|(g, c)| g.iter().zip(c.iter()).any(|(g, c)| (g - c).abs() > 1e-3))
                .count();
            assert!(
                off * 1000 <= cpu.len(),
                "{} of {} pixels differ ({:?})",
                off,
                cpu.len(),
                pattern as u8
            );
        }
    }
}
