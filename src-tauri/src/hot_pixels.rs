//! Upstream's hot and dead pixel removal (`decode/hot_pixels.rs`: `63b41575`, moved to the GPU
//! in `44bebcf7`; `shaders/hot_pixels.wgsl` unchanged). Before demosaicing, a sensor pixel far
//! brighter or darker than every same-colour neighbour within two pixels is replaced by their
//! median, unless its surroundings show it is detail: a neighbour that is clipped or bright as
//! well (a star, a specular highlight), or a busy area. The GPU screens every pixel and confirms
//! the few candidates; the CPU does the same when the GPU cannot. Unlike upstream, fast
//! (thumbnail) decodes skip it (`raw_processing`).

use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{Result, anyhow};
use rawler::RawImageData;
use rawler::rawimage::{RawImage, RawPhotometricInterpretation};
use rayon::prelude::*;
use wgpu::util::DeviceExt;

use crate::demosaic::{
    Built, active_domain, black_levels, on_decode_gpu, storage, upload, wait, white_level, whole,
    with_built,
};
use crate::image_processing::GpuContext;

const REACH: isize = 2;
const MARGIN: usize = 2 * REACH as usize;
const ISOLATION: f32 = 21.0 / 24.0;
const FLOOR: f32 = 1.0 / 256.0;
const CONTRAST: f32 = 0.25;
const SPILL: f32 = 0.25;
const CLIP: f32 = 0.95;
const SHADER: &str = include_str!("shaders/hot_pixels.wgsl");
/// The most same-colour neighbours a site can have within `REACH` (the shader's `MOST`).
const MOST: usize = 24;
const SITE_WORDS: usize = 2 + 2 * MOST;
const BAND_BYTES: usize = 64 << 20;
const MIN_CAPACITY: usize = 1 << 16;
const CAPACITY_SHARE: usize = 256;
const QUEUE_SHARE: usize = 16;
const LINEAR: u32 = 64;
const GROUP: u32 = 16;

/// One position of the colour pattern: its black level and its same-colour neighbours within
/// `REACH`, as index offsets with their black levels, nearest first.
struct Site {
    black: f32,
    same: Vec<(isize, f32)>,
}

struct Sensor<'a> {
    data: &'a [u16],
    stride: usize,
    period: [usize; 2],
    sites: Vec<Site>,
    floor: f32,
    clip: f32,
}

impl<'a> Sensor<'a> {
    fn new(
        data: &'a [u16],
        stride: usize,
        period: [usize; 2],
        sites: Vec<Site>,
        range: f32,
    ) -> Self {
        Self {
            data,
            stride,
            period,
            sites,
            floor: range.max(1.0) * FLOOR,
            clip: range * CLIP,
        }
    }

    fn row(&self, y: usize) -> &[Site] {
        &self.sites[(y % self.period[1]) * self.period[0]..][..self.period[0]]
    }

    fn site(&self, x: usize, y: usize) -> &Site {
        &self.row(y)[x % self.period[0]]
    }

    fn value(&self, i: usize, black: f32) -> f32 {
        self.data[i] as f32 - black
    }

    fn neighbours(&self, i: usize, site: &Site) -> impl Iterator<Item = f32> {
        site.same
            .iter()
            .map(move |&(offset, black)| self.value(i.wrapping_add_signed(offset), black))
    }

    fn median(&self, i: usize, site: &Site, center: Option<f32>) -> f32 {
        let mut samples = [0.0; MOST + 1];
        let mut n = 0;
        for value in self.neighbours(i, site).chain(center) {
            samples[n] = value;
            n += 1;
        }
        middle(&mut samples[..n])
    }

    /// The raw value that replaces the pixel at (`x`, `y`), or `None` when it is no hot or dead
    /// pixel.
    fn repair(&self, x: usize, y: usize, site: &Site) -> Option<u16> {
        let i = y * self.stride + x;
        let v = self.value(i, site.black);
        let first = self.neighbours(i, site).next()?;
        let sign = if v > first { 1.0 } else { -1.0 };
        if !self
            .neighbours(i, site)
            .all(|s| sign * (v - s) > self.floor.max(s * CONTRAST))
        {
            return None;
        }
        let (lo, hi) = self
            .neighbours(i, site)
            .fold((f32::MAX, f32::MIN), |(lo, hi), s| (lo.min(s), hi.max(s)));
        let spread = self.floor.max(hi - lo);
        let hot = v - hi > spread.max(hi * CONTRAST);
        let dead = lo - v > spread.max(lo * CONTRAST);
        if !hot && !dead {
            return None;
        }

        let deviation = v - self.median(i, site, Some(v));
        let mut surround = 0.0;
        let mut spill = 0.0;
        for dy in -REACH..=REACH {
            for dx in -REACH..=REACH {
                if dx != 0 || dy != 0 {
                    let (nx, ny) = (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy));
                    let ni = ny * self.stride + nx;
                    let neighbour = self.site(nx, ny);
                    let value = self.value(ni, neighbour.black);
                    let d = value - self.median(ni, neighbour, Some(value));
                    surround += d.abs();
                    if dx.abs() <= 1 && dy.abs() <= 1 {
                        if deviation > 0.0 && value >= self.clip {
                            return None;
                        }
                        spill += d;
                    }
                }
            }
        }
        if deviation.abs() <= ISOLATION * surround
            || spill * deviation.signum() > SPILL * deviation.abs()
        {
            return None;
        }

        let replacement = self.median(i, site, None) + site.black;
        Some(replacement.round().clamp(0.0, u16::MAX as f32) as u16)
    }
}

fn middle(samples: &mut [f32]) -> f32 {
    samples.sort_unstable_by(f32::total_cmp);
    let half = samples.len() / 2;
    if samples.len().is_multiple_of(2) {
        (samples[half - 1] + samples[half]) * 0.5
    } else {
        samples[half]
    }
}

/// The sites of a colour pattern repeating every `period` pixels on a sensor `width` pixels
/// wide; `color_at` and `black_at` take (x, y).
fn sites(
    width: usize,
    period: [usize; 2],
    color_at: impl Fn(usize, usize) -> usize,
    black_at: impl Fn(usize, usize) -> f32,
) -> Vec<Site> {
    let mut offsets = (-REACH..=REACH)
        .flat_map(|dy| (-REACH..=REACH).map(move |dx| (dx, dy)))
        .filter(|&(dx, dy)| dx != 0 || dy != 0)
        .collect::<Vec<_>>();
    offsets.sort_by_key(|&(dx, dy)| dx * dx + dy * dy);
    (0..period[0] * period[1])
        .map(|k| {
            let (x, y) = (k % period[0] + period[0], k / period[0] + period[1]);
            let color = color_at(x, y);
            let same = offsets
                .iter()
                .map(|&(dx, dy)| (x.wrapping_add_signed(dx), y.wrapping_add_signed(dy), dx, dy))
                .filter(|&(nx, ny, _, _)| color_at(nx, ny) == color)
                .map(|(nx, ny, dx, dy)| (dy * width as isize + dx, black_at(nx, ny)))
                .collect();
            Site {
                black: black_at(x, y),
                same,
            }
        })
        .collect()
}

/// Replaces the hot and dead pixels of a Bayer or X-Trans `raw_image` in place. Other sensors,
/// and images too small to check, are left alone.
pub fn repair_hot_pixels(raw_image: &mut RawImage) {
    // Upstream also skips rotated colour patterns (`CFALayout`); the fork's rawler reads only
    // rectangular ones.
    let RawPhotometricInterpretation::Cfa(config) = &raw_image.photometric else {
        return;
    };
    if raw_image.cpp != 1 {
        return;
    }
    let Some(domain) = active_domain(raw_image, 2 * MARGIN + 1) else {
        return;
    };
    let (width, height) = (raw_image.width, raw_image.height);
    let Some(black) = black_levels(raw_image) else {
        return;
    };
    let black_at = |x: usize, y: usize| black[(y & 1) * 2 + (x & 1)];
    let white = white_level(raw_image);
    let period = [config.cfa.width, config.cfa.height]
        .map(|p| if p.is_multiple_of(2) { p.max(2) } else { 2 * p });
    let sites = sites(width, period, |x, y| config.cfa.color_at(y, x), black_at);
    if sites.iter().any(|site| site.same.len() < 2) {
        return;
    }

    let RawImageData::Integer(data) = &mut raw_image.data else {
        return;
    };
    if data.len() < width * height {
        return;
    }

    let started = Instant::now();
    let sensor = Sensor::new(data, width, period, sites, white - black[0]);
    let (x0, x1) = (domain.p.x + MARGIN, domain.p.x + domain.d.w - MARGIN);
    let (y0, y1) = (domain.p.y + MARGIN, domain.p.y + domain.d.h - MARGIN);
    let (processor, repairs) = find(&sensor, [x0, x1, y0, y1], height);
    log::debug!(
        "{} hot pixel removal repaired {} pixels in {:?}",
        processor,
        repairs.len(),
        started.elapsed()
    );
    for (i, v) in repairs {
        data[i] = v;
    }
}

/// The repairs inside `bounds` (`[x0, x1, y0, y1]`), on the GPU when it can, and which
/// processor found them.
fn find(sensor: &Sensor, bounds: [usize; 4], height: usize) -> (&'static str, Vec<(usize, u16)>) {
    let gpu = on_decode_gpu(|context| {
        with_built(&KERNELS, &context.device, Kernels::new, |kernels| {
            detect_gpu(kernels, context, sensor, bounds, height)
        })
    });
    match gpu {
        Some(Ok(Some(repairs))) => ("GPU", repairs),
        Some(Err(e)) => {
            log::warn!("Hot pixel removal on the CPU, the GPU failed: {}", e);
            ("CPU", detect_cpu(sensor, bounds))
        }
        _ => ("CPU", detect_cpu(sensor, bounds)),
    }
}

fn detect_cpu(sensor: &Sensor, [x0, x1, y0, y1]: [usize; 4]) -> Vec<(usize, u16)> {
    (y0..y1)
        .into_par_iter()
        .flat_map_iter(|y| {
            let sites = sensor.row(y).iter().cycle().skip(x0 % sensor.period[0]);
            (x0..x1).zip(sites).filter_map(move |(x, site)| {
                sensor
                    .repair(x, y, site)
                    .map(|v| (y * sensor.stride + x, v))
            })
        })
        .collect()
}

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Params {
    stride: u32,
    base: u32,
    x0: u32,
    x1: u32,
    y0: u32,
    y1: u32,
    px: u32,
    py: u32,
    floor: f32,
    clip: f32,
    capacity: u32,
    words: u32,
    queued: u32,
    pad: [u32; 3],
}

struct Kernels {
    layout: wgpu::BindGroupLayout,
    screen: wgpu::ComputePipeline,
    confirm: wgpu::ComputePipeline,
}

static KERNELS: Built<Kernels> = Mutex::new(None);

impl Kernels {
    fn new(device: &wgpu::Device) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::COMPUTE,
            ty: wgpu::BindingType::Buffer {
                ty,
                has_dynamic_offset: false,
                min_binding_size: None,
            },
            count: None,
        };
        let storage = |read_only| wgpu::BufferBindingType::Storage { read_only };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("Hot Pixels BGL"),
            entries: &[
                entry(0, wgpu::BufferBindingType::Uniform),
                entry(1, storage(true)),
                entry(2, storage(true)),
                entry(3, storage(false)),
                entry(4, storage(false)),
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("Hot Pixels Layout"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let module = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Hot Pixels Shader"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let pipeline = |entry: &'static str| {
            device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                module: &module,
                entry_point: Some(entry),
                compilation_options: Default::default(),
                cache: None,
            })
        };
        Self {
            layout,
            screen: pipeline("screen"),
            confirm: pipeline("confirm"),
        }
    }
}

/// Builds the GPU kernels for `device` ahead of the first photo.
pub fn warm(device: &Arc<wgpu::Device>) -> Result<()> {
    with_built(&KERNELS, device, Kernels::new, |_| Ok(()))
}

/// The repairs the GPU finds, band by band; `None` when the sensor does not fit its buffers or
/// more candidates or repairs turn up than they hold, so the CPU checks the photo instead.
fn detect_gpu(
    kernels: &Kernels,
    context: &GpuContext,
    sensor: &Sensor,
    [x0, x1, y0, y1]: [usize; 4],
    height: usize,
) -> Result<Option<Vec<(usize, u16)>>> {
    let (device, queue) = (&*context.device, &*context.queue);
    let width = sensor.stride;
    let halo = MARGIN;
    let band_rows = (BAND_BYTES / (2 * width)).saturating_sub(2 * halo).max(1);
    let raw_bytes = ((band_rows + 2 * halo) * width * 2).div_ceil(4) * 4;
    let binding_limit = context
        .limits
        .max_storage_buffer_binding_size
        .min(context.limits.max_buffer_size);
    if raw_bytes as u64 > binding_limit {
        return Ok(None);
    }
    let capacity = (width * height / CAPACITY_SHARE).max(MIN_CAPACITY);
    let found_bytes = ((1 + 2 * capacity) * 4) as u64;
    let queued = (band_rows * (x1 - x0) / QUEUE_SHARE).max(MIN_CAPACITY);

    let mut table = vec![0u32; sensor.sites.len() * SITE_WORDS];
    for (words, site) in table
        .as_chunks_mut::<SITE_WORDS>()
        .0
        .iter_mut()
        .zip(&sensor.sites)
    {
        if site.same.len() > MOST {
            return Ok(None);
        }
        words[0] = site.same.len() as u32;
        words[1] = site.black.to_bits();
        for (pair, &(offset, black)) in words[2..].as_chunks_mut::<2>().0.iter_mut().zip(&site.same)
        {
            pair[0] = offset as i32 as u32;
            pair[1] = black.to_bits();
        }
    }
    let sites = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("Hot Pixel Sites"),
        contents: bytemuck::cast_slice(&table),
        usage: wgpu::BufferUsages::STORAGE,
    });
    let raw = storage(
        device,
        "Hot Pixel Raw",
        raw_bytes as u64,
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_DST,
    );
    let found = storage(
        device,
        "Hot Pixel Repairs",
        found_bytes,
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
    );
    let candidates = storage(
        device,
        "Hot Pixel Candidates",
        ((1 + queued) * 4) as u64,
        wgpu::BufferUsages::STORAGE | wgpu::BufferUsages::COPY_SRC | wgpu::BufferUsages::COPY_DST,
    );
    let staging = storage(
        device,
        "Hot Pixel Readback",
        found_bytes + 4,
        wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
    );

    let mut repairs = Vec::new();
    for top in (y0..y1).step_by(band_rows) {
        let bottom = (top + band_rows).min(y1);
        let base = top - halo;
        let end = (bottom + halo).min(height);
        upload(
            queue,
            &raw,
            0,
            bytemuck::cast_slice(&sensor.data[base * width..end * width]),
        )?;
        let params = Params {
            stride: width as u32,
            base: base as u32,
            x0: x0 as u32,
            x1: x1 as u32,
            y0: top as u32,
            y1: bottom as u32,
            px: sensor.period[0] as u32,
            py: sensor.period[1] as u32,
            floor: sensor.floor,
            clip: sensor.clip,
            capacity: capacity as u32,
            words: SITE_WORDS as u32,
            queued: queued as u32,
            pad: [0; 3],
        };
        let uniform = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("Hot Pixel Params"),
            contents: bytemuck::bytes_of(&params),
            usage: wgpu::BufferUsages::UNIFORM,
        });
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("Hot Pixels BG"),
            layout: &kernels.layout,
            entries: &[
                whole(0, &uniform),
                whole(1, &raw),
                whole(2, &sites),
                whole(3, &found),
                whole(4, &candidates),
            ],
        });
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("Hot Pixels Encoder"),
        });
        encoder.clear_buffer(&found, 0, Some(4));
        encoder.clear_buffer(&candidates, 0, Some(4));
        {
            let mut pass = encoder.begin_compute_pass(&Default::default());
            pass.set_bind_group(0, &bind_group, &[]);
            pass.set_pipeline(&kernels.screen);
            pass.dispatch_workgroups(
                ((x1 - x0) as u32).div_ceil(GROUP),
                ((bottom - top) as u32).div_ceil(GROUP),
                1,
            );
            pass.set_pipeline(&kernels.confirm);
            pass.dispatch_workgroups((queued as u32).div_ceil(LINEAR), 1, 1);
        }
        encoder.copy_buffer_to_buffer(&found, 0, &staging, 0, found_bytes);
        encoder.copy_buffer_to_buffer(&candidates, 0, &staging, found_bytes, 4);
        let submission = queue.submit(Some(encoder.finish()));
        let slice = staging.slice(..);
        let (tx, rx) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
        wait(device, Some(submission))?;
        rx.recv()?
            .map_err(|e| anyhow!("Hot pixel readback failed: {}", e))?;
        let overflow = {
            let mapped = slice.get_mapped_range()?;
            let words: &[u32] = bytemuck::cast_slice(&mapped);
            let count = words[0] as usize;
            repairs.extend(
                words[1..1 + 2 * count.min(capacity)]
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|pair| (pair[0] as usize, pair[1] as u16)),
            );
            count > capacity || words[found_bytes as usize / 4] as usize > queued
        };
        staging.unmap();
        if overflow {
            return Ok(None);
        }
    }
    Ok(Some(repairs))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WIDTH: usize = 96;
    const HEIGHT: usize = 80;
    const BLACK: f32 = 512.0;
    const WHITE: f32 = 16383.0;
    /// RGGB.
    const COLORS: [[usize; 2]; 2] = [[0, 1], [1, 2]];

    /// A gently textured RGGB mosaic.
    fn mosaic() -> Vec<u16> {
        (0..WIDTH * HEIGHT)
            .map(|i| {
                let (x, y) = (i % WIDTH, i / WIDTH);
                let level = [3000.0, 5000.0, 2000.0][COLORS[y % 2][x % 2]];
                let texture = 150.0 * ((x as f32 * 0.3).sin() + (y as f32 * 0.2).cos());
                (BLACK + level + texture).round() as u16
            })
            .collect()
    }

    fn repairs(data: &[u16]) -> Vec<(usize, u16)> {
        let sensor = sensor(data);
        let mut found = detect_cpu(&sensor, bounds());
        found.sort_unstable();
        found
    }

    fn sensor(data: &[u16]) -> Sensor<'_> {
        let sites = sites(WIDTH, [2, 2], |x, y| COLORS[y % 2][x % 2], |_, _| BLACK);
        Sensor::new(data, WIDTH, [2, 2], sites, WHITE - BLACK)
    }

    fn bounds() -> [usize; 4] {
        [MARGIN, WIDTH - MARGIN, MARGIN, HEIGHT - MARGIN]
    }

    #[test]
    fn a_smooth_mosaic_is_left_alone() {
        assert!(repairs(&mosaic()).is_empty());
    }

    #[test]
    fn lone_hot_and_dead_pixels_are_replaced_by_their_neighbours() {
        let clean = mosaic();
        let mut data = clean.clone();
        let hot = 30 * WIDTH + 41;
        let dead = 50 * WIDTH + 60;
        data[hot] = 15000;
        data[dead] = BLACK as u16;
        let found = repairs(&data);
        assert_eq!(
            found.iter().map(|&(i, _)| i).collect::<Vec<_>>(),
            [hot, dead]
        );
        for (i, v) in found {
            assert!(
                (v as f32 - clean[i] as f32).abs() < 250.0,
                "{i}: {v} vs {}",
                clean[i]
            );
        }
    }

    #[test]
    fn a_bright_spot_wider_than_one_pixel_is_kept() {
        let mut data = mosaic();
        for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
            data[(40 + dy) * WIDTH + 30 + dx] = 15000;
        }
        assert!(repairs(&data).is_empty());
    }

    #[test]
    fn the_shader_validates_and_matches_the_rust_params() {
        let module =
            wgpu::naga::front::wgsl::parse_str(SHADER).expect("hot pixel WGSL should parse");
        wgpu::naga::valid::Validator::new(
            wgpu::naga::valid::ValidationFlags::all(),
            wgpu::naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .expect("hot pixel WGSL should validate");
        assert_eq!(
            crate::gpu_compute::struct_span(&module, "Params"),
            size_of::<Params>()
        );
    }

    #[test]
    fn the_gpu_matches_the_cpu() {
        let Some(context) = crate::gpu_processing::headless_gpu_context() else {
            eprintln!("No GPU adapter, skipping");
            return;
        };
        let mut data = mosaic();
        for (i, v) in [
            (30 * WIDTH + 41, 15000),
            (50 * WIDTH + 60, 0),
            (20 * WIDTH + 70, 9000),
        ] {
            data[i] = v;
        }
        let sensor = sensor(&data);
        let mut gpu = crate::demosaic::scoped(&context.device, || {
            with_built(&KERNELS, &context.device, Kernels::new, |kernels| {
                detect_gpu(kernels, &context, &sensor, bounds(), HEIGHT)
            })
        })
        .expect("GPU hot pixel removal")
        .expect("the test sensor fits the GPU buffers");
        gpu.sort_unstable();
        assert_eq!(gpu, repairs(&data));
        assert!(!gpu.is_empty());
    }
}
