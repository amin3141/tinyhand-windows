//! Surface flow around a glass core. The shell refracts a small patch of the desktop.
mod flow;
pub mod wake;
use crate::gpu::{self, Vertex};
use glam::{vec2, vec3, Vec2};
use std::time::Instant;
use tiny_skia::{Pixmap, Point};
use windows::core::Result;

/// A live monitor, or an in-memory test scene. Coordinates are local to it.
pub trait Background {
    fn size(&self) -> (u32, u32);
    fn read(&mut self, area: tiny_skia::IntRect, pixels: &mut [u8]) -> bool;
}

fn footprint(tip: Vec2, scale: f32, up: [f32; 2], size: (u32, u32)) -> Option<tiny_skia::IntRect> {
    // The padded hand bounds are centered at model (0,264). Rotate
    // its padded footprint by the same transform as the final blit.
    let down = vec2(up[0], up[1]);
    let right = vec2(up[1], -up[0]);
    let center = tip + (58.5 * right + 263. * down) * scale;
    let radius = (right.abs() * 193. + down.abs() * 281.) * scale;
    let axis = |p: f32, r: f32, limit: u32| {
        let length = (((r * 2. + 4.).ceil() as u32).next_multiple_of(32)).min(limit);
        let start = ((p - length as f32 * 0.5).round() as i32).clamp(0, (limit - length) as i32);
        (start, length)
    };
    let (x, w) = axis(center.x, radius.x, size.0);
    let (y, h) = axis(center.y, radius.y, size.1);
    tiny_skia::IntRect::from_xywh(x, y, w, h)
}

// Derivatives use model units per second so the three sizes respond to
// comparable movements relative to the hand. Filter before differentiating
// to avoid exciting waves with individual pixel steps at low speeds.
#[derive(Default)]
struct Inertia {
    velocity: Vec2,
    acceleration: Vec2,
}

impl Inertia {
    fn impulse(&mut self, travel: Vec2, dt: f32) -> Vec2 {
        let speed = travel / dt;
        // Roll off gradually, leaving room above an ordinary swipe.
        let speed2 = speed.length_squared();
        let gain = 0.87 + 0.68 * speed2 / (3400f32.powi(2) + speed2);
        let target = speed * (gain / (1. + speed2 / 8500f32.powi(2)).sqrt());
        let dv = (target - self.velocity) * (1. - (-30. * dt).exp());
        self.velocity += dv;
        let acceleration = self.acceleration.lerp(dv / dt, 1. - (-35. * dt).exp());
        let jerk = (acceleration - self.acceleration) / dt;
        self.acceleration = acceleration;
        // Give the leading edge of a sharp change an extra 18 ms of
        // momentum. The integral of jerk cancels once acceleration settles.
        dv + jerk * (0.018 * dt)
    }
}

pub struct Water {
    pixels: Vec<u8>,
    scale: f32,
    pub needs_refresh: bool,
    renderer: gpu::Renderer,
    pub frame: Pixmap,
    pub shadow: Pixmap,
    start: Instant,
    last: Instant,
    pointer: Option<(Instant, Vec2, Vec2)>,
    inertia: Inertia,
    spin: f32,
    flow: flow::Flow,
    impact: Option<Instant>,
    held: bool,
    pressure: f32,
}

// Squared half-thickness of rounded volumes joined by smooth unions.
// Positive Y points from the cuff to the fingertip. The pointer is the
// upper pole of the index capsule, (-58.5, 527) in these coordinates.
fn thickness(p: Vec2) -> f32 {
    let capsule = |x: f32, y: f32, dx: f32, dy: f32, r: f32, z: f32| {
        let v = p - vec2(x, y);
        let axis = vec2(dx, dy);
        let t = (v.dot(axis) / axis.length_squared()).clamp(0., 1.);
        (r * r - (v - axis * t).length_squared()) * (z / r).powi(2)
    };
    let ellipsoid = |x: f32, y: f32, w: f32, h: f32, z: f32| {
        (1. - ((p - vec2(x, y)) / vec2(w, h)).length_squared()) * z * z
    };
    let join = |a: f32, b: f32, k: f32| a.max(b) + (k - (a - b).abs()).max(0.).powi(2) / (4. * k);
    let mut d = ellipsoid(0., 179., 157., 132., 79.);
    d = join(d, capsule(-119., 182., -11., 42., 43., 61.), 1080.);
    d = join(d, capsule(-62., 266., 3.5, 215., 46., 49.), 1500.);
    for (x, y, r) in [(29., 280., 44.), (94., 259., 39.), (137., 218., 31.)] {
        d = join(d, capsule(x - 8., y - 63., 8., 63., r, 64.), 900.);
    }
    d = join(d, ellipsoid(-2., 87., 103., 32., 60.), 920.);
    join(d, capsule(-87., 32., 174., 0., 33., 55.), 520.)
}

fn surface() -> (Vec<Vertex>, Vec<u32>) {
    const W: usize = 205;
    const H: usize = 281;
    let mut vertices = Vec::with_capacity(W * H);
    let mut indices = Vec::new();
    for row in 0..H {
        for col in 0..W {
            let p = vec2(col as f32 * 2. - 204., row as f32 * 2. - 12.);
            let d = thickness(p);
            let z = d.max(0.).sqrt();
            let grad = |v| (thickness(p + v) - thickness(p - v)) * 0.25;
            let normal = vec3(-grad(Vec2::X), -grad(Vec2::Y), z.max(0.5)).normalize();
            vertices.push(Vertex {
                position: [p.x, p.y, z, d],
                normal: normal.extend(0.).to_array(),
                detail: flow::coordinates(p),
            });
            if col > 0 && row > 0 {
                let a = (row * W + col) as u32;
                let b = a - W as u32;
                if [a - 1, a, b - 1, b]
                    .iter()
                    .any(|&i| vertices[i as usize].position[3] >= 0.)
                {
                    indices.extend([a - 1, b - 1, b, b, a, a - 1]);
                }
            }
        }
    }
    (vertices, indices)
}

impl Water {
    pub fn new() -> Result<Self> {
        let (vertices, indices) = surface();
        let mut renderer = gpu::Renderer::new(
            &vertices,
            &indices,
            indices.len() as u32,
            include_bytes!("ocean.hlsl"),
        )?;
        let mut frame = Pixmap::new(gpu::WIDTH, gpu::HEIGHT).unwrap();
        let flow = flow::Flow::new();
        renderer.set_field(&flow.field)?;
        renderer.draw([0., 10., 0., 0.], [0., 1., 0., 0.], &mut frame)?;
        let mut shadow = Pixmap::new(gpu::WIDTH / 8, gpu::HEIGHT / 8).unwrap();
        gpu::shadow_mask(&frame, &mut shadow, 45, 1);
        let start = Instant::now();
        Ok(Self {
            renderer,
            pixels: vec![],
            scale: 0.,
            needs_refresh: true,
            frame,
            shadow,
            start,
            last: start,
            pointer: None,
            inertia: Inertia::default(),
            spin: 0.,
            flow,
            impact: None,
            held: false,
            pressure: 0.,
        })
    }
    pub fn press(&mut self, now: Instant) {
        self.impact = Some(now);
        self.held = true;
        self.flow.impulse(18.);
    }
    pub fn release(&mut self, now: Instant) {
        if self
            .impact
            .is_some_and(|start| now.saturating_duration_since(start).as_secs_f32() > 0.65)
        {
            self.impact = Some(now);
        }
        self.flow.impulse(-8.);
        self.held = false;
    }
    pub fn track(&mut self, now: Instant, tip: Point, scale: f32, up: [f32; 2]) {
        let pt = vec2(tip.x, -tip.y);
        self.scale = scale;
        let up = Vec2::from_array(up);
        let Some((prev, pos, old_up)) = self.pointer.replace((now, pt, up)) else {
            return;
        };
        let dt = now.saturating_duration_since(prev).as_secs_f32();
        if dt > 0.2 {
            self.inertia = Inertia::default();
            self.spin = 0.;
            self.flow.reset();
            self.flow.step(0., Vec2::ZERO, 0.);
            return;
        }
        if dt < 0.001 {
            return;
        }
        let filter = 1. - (-23. * dt).exp();
        let dv = self.inertia.impulse((pt - pos) / scale.max(0.02), dt);
        let spin = -(old_up.perp_dot(up) / dt).clamp(-4., 4.);
        let angular = (spin - self.spin) * filter;
        self.spin += angular;
        self.flow
            .step(dt, vec2(up.y, -up.x) * dv.x + up * dv.y, angular);
    }
    pub fn advance(
        &mut self,
        now: Instant,
        up: [f32; 2],
        scene: Option<&mut dyn Background>,
    ) -> Result<bool> {
        let age = now.saturating_duration_since(self.last).as_secs_f32();
        let tap = self.impact.map_or(10., |t| {
            now.saturating_duration_since(t).as_secs_f32().min(10.)
        });
        let active = tap < 1.4 || self.flow.energy > 0.7 || self.held;
        let interval = if active { 0.012 } else { 0.030 };
        if age < interval && !(self.needs_refresh && scene.is_some()) {
            return Ok(false);
        }
        self.needs_refresh = false;
        self.last = now;
        let target = if self.held { 1. } else { 0. };
        self.pressure += (target - self.pressure) * (1. - (-age * 21.).exp());
        let t = now.saturating_duration_since(self.start).as_secs_f32();
        let mut lens = [0.; 3];
        if let (Some(scene), Some((_, position, _))) = (scene, self.pointer) {
            let tip = vec2(position.x, -position.y);
            if let Some(area) = footprint(tip, self.scale, up, scene.size()) {
                let (w, h) = (area.width(), area.height());
                self.pixels.resize((w * h * 4) as usize, 0);
                if scene.read(area, &mut self.pixels)
                    && self.renderer.set_background(w, h, &self.pixels).is_ok()
                {
                    lens = [self.scale, tip.x - area.x() as f32, tip.y - area.y() as f32];
                }
                self.pixels.fill(0);
            }
        }
        self.renderer.set_field(&self.flow.field)?;
        self.renderer.draw(
            [t, tap, self.pressure, lens[0]],
            [up[0], up[1], lens[1], lens[2]],
            &mut self.frame,
        )?;
        gpu::shadow_mask(&self.frame, &mut self.shadow, 45, 1);
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    #[test]
    #[ignore = "requires Direct3D 11 hardware"]
    fn water_refracts_a_stripe_beyond_its_original_position() {
        let mut water = Water::new().unwrap();
        let (w, h) = (gpu::WIDTH, gpu::HEIGHT);
        let mut sky = Pixmap::new(w, h).unwrap();
        sky.fill(tiny_skia::Color::BLACK);
        let render = |water: &mut Water, sky: &Pixmap| {
            water.renderer.set_background(w, h, sky.data()).unwrap();
            water
                .renderer
                .draw([1., 10., 0., 1.], [0., 1., 333.5, 80.], &mut water.frame)
                .unwrap();
        };
        // A translucent surface must also work with desktop reads disabled.
        assert!((65..145).contains(&water.frame.pixel(394, 426).unwrap().alpha()));
        render(&mut water, &sky);
        let dark = water.frame.clone();
        for row in sky.data_mut().chunks_exact_mut(w as usize * 4) {
            for x in 440..450 {
                row[x * 4 + 2] = 255;
            }
        }
        render(&mut water, &sky);
        let mut bent = 0;
        for y in 310..510 {
            for x in 392..510 {
                if (438..452).contains(&x) {
                    continue;
                }
                let k = ((y * w + x) * 4) as usize;
                let before = &dark.data()[k..k + 4];
                let after = &water.frame.data()[k..k + 4];
                // Allow one quantization step in the multisample resolve.
                assert!(
                    before[3].abs_diff(after[3]) <= 1,
                    "opacity at {x},{y}: {before:?} vs {after:?}"
                );
                if after[2].saturating_sub(before[2]) > 42 {
                    bent += 1;
                }
            }
        }
        assert!(bent > 150, "only {bent} pixels bent beyond the stripe");
    }

    #[test]
    fn water_surface_is_finite_and_indexed() {
        let (vertices, indices) = surface();
        assert!(indices.len() / 3 > 40000);
        assert!(indices.iter().all(|i| (*i as usize) < vertices.len()));
        assert!(vertices
            .iter()
            .all(|v| v.position.iter().chain(&v.normal).all(|x| x.is_finite())));
        assert!(thickness(vec2(-58.5, 527.)).abs() < 0.01);
    }
    #[test]
    #[ignore = "requires Direct3D 11 hardware"]
    fn water_render() {
        let mut water = Water::new().unwrap();
        let start = water.start;
        let clock = Instant::now();
        let idle = water.frame.clone();
        for i in 0..120 {
            let now = start + Duration::from_secs_f32(i as f32 / 30.);
            if i == 32 {
                water.press(now);
            }
            if i == 56 {
                water.release(now);
            }
            let travel = ((i as f32 - 60.) / 8.).clamp(0., 1.);
            water.track(
                now,
                Point::from_xy(120. + 180. * travel, 100. - 92. * travel),
                0.3,
                [0., 1.],
            );
            water.advance(now, [0., 1.], None).unwrap();
            if i == 24 {
                assert!(idle.data() != water.frame.data());
            }
            if i == 64 || i == 72 {
                assert!(water.flow.energy > 1.);
            }
            assert!(water.frame.pixel(334, 83).unwrap().alpha() > 175);
            if i % 10 == 0 {
                assert!(water
                    .frame
                    .data()
                    .chunks_exact(4)
                    .all(|p| p[..3].iter().all(|v| *v <= p[3])));
            }
            if let Some(dir) = std::env::var_os("WATER_FRAMES") {
                if matches!(i, 0 | 18 | 34 | 43 | 64 | 72 | 88) {
                    let mut img = water.frame.clone();
                    for pixel in img.data_mut().chunks_exact_mut(4) {
                        pixel.swap(0, 2);
                    }
                    img.save_png(std::path::PathBuf::from(dir).join(format!("sea-{i:03}.png")))
                        .unwrap();
                }
            }
        }
        assert!(water.flow.energy < 3., "residual {}", water.flow.energy);
        println!("120 frames with checks in {:?}", clock.elapsed());
    }
}
