//! Local illumination and convection for the built-in volcanic hand.
use crate::art::{blit, color, line};
use image::{imageops, GrayImage, Luma};
use std::time::Instant;
use tiny_skia::{IntRect, PathBuilder, Pixmap, PixmapMut, Point, Transform};

// Crop the transparent sides of the 510 x 271 mip, with room for light spill
// on every edge. Geometry and vent positions use the original artwork's units.
const LEFT: usize = 140;
const PAD: usize = 34;
const WIDTH: usize = 244;
const HEIGHT: usize = 271 + 2 * PAD;

struct Surface {
    // Incandescent material visible through each crack, and the surrounding
    // rock warmed by that crack. Both are independent of the lighting clock.
    opening: f32,
    warmth: f32,
    glow: f32,
}

pub struct Lava {
    rock: Pixmap,
    frame: Pixmap,
    surface: Vec<Surface>,
    start: Instant,
    last_tick: Option<u64>,
    last_tap: Option<Instant>,
    tap_age: f32,
    origin: Point,
    backdrop: Option<Backdrop>,
    capture_backdrop: bool,
}

// Only the hand changes when the pointer is at rest. Save the composited
// background under its footprint, including any ink, stick and shadow.
struct Backdrop {
    bounds: IntRect,
    pixels: Pixmap,
    transform: Transform,
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0., 1.);
    x * x * (3. - 2. * x)
}

// Approximate a rounded light profile with finite support.
fn falloff(x: f32) -> f32 {
    (1. - x * x).max(0.).powi(2)
}

impl Lava {
    pub fn new(source: &Pixmap, start: Instant) -> Self {
        let mut rock = Pixmap::new(WIDTH as u32, HEIGHT as u32).unwrap();
        let mut emission = GrayImage::new(WIDTH as u32, HEIGHT as u32);
        for y in 0..source.height() as usize {
            for x in 0..WIDTH {
                let pixel = source.pixel((x + LEFT) as u32, y as u32).unwrap();
                let index = ((y + PAD) * WIDTH + x) * 4;
                // The layered window uses BGRA, so blue() contains red.
                let red = pixel.blue();
                let blue = pixel.red();
                let alpha = pixel.alpha();
                if alpha < 45 {
                    continue;
                }
                rock.data_mut()[index..index + 4].copy_from_slice(&[
                    blue,
                    pixel.green(),
                    red,
                    alpha,
                ]);
                let heat = red.saturating_sub(blue);
                emission.put_pixel(x as u32, (y + PAD) as u32, Luma([heat]));
            }
        }
        let near = imageops::blur(&emission, 3.2);
        let far = imageops::blur(&emission, 11.0);
        let surface = emission
            .iter()
            .zip(near.iter())
            .zip(far.iter())
            .map(|((&heat, &near), &far)| Surface {
                opening: smooth((heat as f32 - 58.) / 186.),
                warmth: near as f32 / 255.,
                glow: far as f32 / 255.,
            })
            .collect();
        let mut lava = Self {
            frame: rock.clone(),
            rock,
            surface,
            start,
            last_tick: None,
            last_tap: None,
            tap_age: f32::INFINITY,
            origin: Point::from_xy(0., 0.),
            backdrop: None,
            capture_backdrop: false,
        };
        lava.advance(start);
        lava
    }

    pub fn tap(&mut self, now: Instant, origin: Point) {
        self.last_tap = Some(now);
        self.origin = origin;
        self.last_tick = None;
    }

    pub fn advance(&mut self, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.start);
        let tick = elapsed.as_micros() as u64 * 30 / 1_000_000;
        if self.last_tick == Some(tick) {
            return false;
        }
        self.last_tick = Some(tick);
        self.tap_age = self.last_tap.map_or(f32::INFINITY, |tap| {
            now.saturating_duration_since(tap).as_secs_f32()
        });
        let time = elapsed.as_secs_f32();
        self.illuminate(time);
        self.boil(time);
        true
    }

    fn illuminate(&mut self, time: f32) {
        // The three moving bands shear past one another. Evaluating the waves
        // along diagonals keeps trigonometry out of the inner pixel loop.
        let mut broad = [0.; WIDTH + HEIGHT];
        let mut fine = [0.; WIDTH + HEIGHT];
        let mut eddy = [0.; WIDTH * 2 + HEIGHT];
        for (i, v) in broad.iter_mut().enumerate() {
            *v = (i as f32 * 0.069 + time * 2.3).sin();
            fine[i] = (i as f32 * 0.184 + time * 4.1).sin();
        }
        for (i, v) in eddy.iter_mut().enumerate() {
            *v = (i as f32 * 0.117 - time * 2.7).sin();
        }
        let pixels = self.frame.data_mut();
        let rock = self.rock.data();
        for y in 0..HEIGHT {
            let depth = (y as f32 - PAD as f32) / 271.;
            let surge = falloff((depth - self.tap_age * 2.7) / 0.32);
            let convection = (y as f32 * 0.033 + time * 1.86).sin();
            for x in 0..WIDTH {
                let i = y * WIDTH + x;
                let material = &self.surface[i];
                if material.glow == 0. && material.warmth == 0. && material.opening == 0. {
                    continue;
                }
                let j = i * 4;
                let alpha = rock[j + 3] as f32;
                let current = 0.32 * broad[x + y]
                    + 0.26 * fine[WIDTH - x + y]
                    + 0.18 * eddy[x * 2 + HEIGHT - y]
                    + 0.24 * convection;
                let intensity = 0.55 + current * 0.82 + surge * 0.84;
                let spill = (material.glow * (134. + 70. * convection + 120. * surge)
                    + material.warmth * 88.)
                    .clamp(0., 195.)
                    * (1. - alpha / 255.);
                let outer = (alpha + spill).min(255.);
                let seam = material.opening;
                let reflected = material.warmth * (0.35 + intensity).max(0.);
                let red = rock[j + 2] as f32;
                let green = rock[j + 1] as f32;
                let blue = rock[j] as f32;
                let r = red + (alpha - red) * (seam * intensity + reflected * 0.28).clamp(0., 1.);
                let g = green + seam * (intensity * 204. - 50.) + reflected * 9.;
                let b = blue + seam * (intensity - 0.74).max(0.) * 148.;
                pixels[j] = b.clamp(0., alpha) as u8;
                pixels[j + 1] = (g.clamp(0., alpha) + spill * 0.27).min(outer) as u8;
                pixels[j + 2] = (r + spill).min(outer) as u8;
                pixels[j + 3] = outer as u8;
            }
        }
    }

    fn boil(&mut self, time: f32) {
        // Actual junctions of the incandescent seams, from nail to cuff.
        const VENTS: &[(f32, f32, f32)] = &[
            (469., 44., 13.),
            (481., 112., 10.),
            (500., 170., 12.),
            (487., 225., 19.),
            (451., 274., 12.),
            (410., 320., 19.),
            (511., 302., 12.),
            (550., 332., 17.),
            (585., 252., 14.),
            (648., 291., 12.),
            (623., 369., 15.),
            (518., 438., 20.),
            (458., 406., 13.),
            (573., 425., 10.),
            (460., 484., 15.),
            (528., 492., 13.),
            (598., 333., 10.),
            (390., 343., 10.),
        ];
        for (index, &(x, y, radius)) in VENTS.iter().enumerate() {
            let seed = index as f32 * 0.618034;
            let period = 1.65 + 1.7 * (seed * 3.7).fract();
            let cycle = time / period + seed;
            let phase = cycle.fract();
            if phase > 0.58 {
                continue;
            }
            let angle = cycle.floor() * 2.7 + seed * 7.;
            let (drift, lean) = angle.sin_cos();
            let rupture = 0.36 + 0.05 * lean;
            let grown = smooth(phase / rupture);
            let burst = smooth((phase - rupture) / (0.58 - rupture));
            let roll = (angle + phase * 9.).sin();
            let cx = x * 0.5 - LEFT as f32 + drift * 1.6 + roll * 0.95;
            let cy = y * 0.5 + PAD as f32 + (0.27 - phase) * (6. + 3. * lean);
            let size = radius * (0.51 + drift * 0.08);
            let radius = size * (0.23 + 0.77 * grown + 0.27 * burst);
            let strength = smooth(phase / 0.13) * (1. - burst);
            let flash = falloff((phase - rupture - 0.023) / 0.061);
            let (sin, cos) = (angle + 0.34 * roll).sin_cos();
            let pixels = self.frame.data_mut();
            let reach = (radius * 2.3 + 2.).ceil() as usize;
            for row in cy as usize - reach..=cy as usize + reach {
                for col in cx as usize - reach..=cx as usize + reach {
                    let i = row * WIDTH + col;
                    let material = &self.surface[i];
                    let dx = (col as f32 - cx) / radius;
                    let dy = (row as f32 - cy) / radius;
                    // A gas pocket stretches along the flow and pinches at the
                    // tail. The rock texture breaks up its edge as it opens.
                    let u = dx * cos + dy * sin;
                    let v = dy * cos - dx * sin;
                    let along = u * (0.78 + 0.12 * roll) + 0.19 * v * v;
                    let across =
                        v * (1.34 + 0.21 * lean) + 0.26 * (u * 3.4 + phase * 8. + seed).sin();
                    let crust = 1. - material.opening;
                    let depth = 1. - along * along - across * across - 0.55 * crust
                        + 0.24 * (material.warmth - 0.5);
                    if depth < -0.52 {
                        continue;
                    }
                    let j = i * 4;
                    let alpha = pixels[j + 3] as f32;
                    // Only the upstream lip catches light. As the skin breaks,
                    // incandescent liquid wells up through the fissure beneath.
                    let exposure = smooth(material.opening + material.warmth * grown * 0.63 - 0.22);
                    let mix = strength * exposure * smooth((depth + 0.52) * 1.8);
                    let lip =
                        falloff((depth - 0.07) / 0.55) * smooth(0.36 + across * 0.82 + u * 0.47);
                    let skin = smooth(depth) * (1. - flash) * (0.21 + 0.31 * grown);
                    let molten = (0.19
                        + 0.34 * material.opening
                        + lip * 0.54
                        + flash * (0.39 + 0.36 * smooth(u + 0.45))
                        - skin
                        - 0.17 * burst)
                        .clamp(0., 1.28);
                    let rgb = [
                        166. * (molten - 0.78).max(0.),
                        molten * molten * 218. + 15. * material.warmth,
                        121. + molten * 340.,
                    ];
                    for (channel, value) in pixels[j..j + 3].iter_mut().zip(rgb) {
                        *channel = (*channel as f32 * (1. - mix) + value.min(alpha) * mix) as u8;
                    }
                }
            }
        }
    }

    pub fn invalidate(&mut self) {
        self.backdrop = None;
        self.capture_backdrop = false;
    }

    pub fn refresh(&mut self, canvas: &mut PixmapMut) -> Option<IntRect> {
        let Some(backdrop) = &self.backdrop else {
            self.capture_backdrop = true;
            return None;
        };
        let rect = backdrop.bounds;
        let stride = canvas.width() as usize * 4;
        let width = rect.width() as usize * 4;
        for (row, bytes) in backdrop.pixels.data().chunks_exact(width).enumerate() {
            let offset = (rect.y() as usize + row) * stride + rect.x() as usize * 4;
            canvas.data_mut()[offset..offset + width].copy_from_slice(bytes);
        }
        blit(canvas, &self.frame, backdrop.transform);
        Some(rect)
    }

    pub fn draw(&mut self, canvas: &mut PixmapMut, transform: Transform, height: f32) {
        let tf = transform
            .pre_translate(2. * LEFT as f32, -2. * PAD as f32)
            .pre_scale(2., 2.);
        if self.capture_backdrop && self.tap_age >= 0.65 {
            let mut corners = [
                Point::from_xy(0., 0.),
                Point::from_xy(WIDTH as f32, 0.),
                Point::from_xy(0., HEIGHT as f32),
                Point::from_xy(WIDTH as f32, HEIGHT as f32),
            ];
            tf.map_points(&mut corners);
            let screen = IntRect::from_xywh(0, 0, canvas.width(), canvas.height()).unwrap();
            let area = tiny_skia::Rect::from_points(&corners)
                .and_then(|r| r.outset(2., 2.))
                .and_then(|r| r.round_out())
                .and_then(|r| r.intersect(&screen));
            self.backdrop = area.and_then(|bounds| {
                Some(Backdrop {
                    bounds,
                    pixels: canvas.as_ref().clone_rect(bounds)?,
                    transform: tf,
                })
            });
        }
        blit(canvas, &self.frame, tf);
        // The stick turns with the cursor. Detached sparks rise in screen space.
        if self.tap_age < 0.65 {
            for i in 0..9 {
                let seed = i as f32 * 2.4;
                let t = self.tap_age / (0.39 + 0.24 * (seed * 0.36).fract());
                if t >= 1. {
                    continue;
                }
                let trajectory = |u: f32| {
                    Point::from_xy(
                        self.origin.x + height * (0.018 + u * 0.205) * seed.cos(),
                        self.origin.y - height * (u * (0.28 + 0.16 * seed.sin()) - 0.16 * u * u),
                    )
                };
                let width = (height * 0.007).max(1.1) * (1. - t * t);
                let head = trajectory(t);
                for (length, size, tint, opacity) in [
                    (0.11, 2.6, 0xff5400, 38.),
                    (0.085, 0.65, 0xff6500, 204.),
                    (0.032, 1., 0xffeb91, 255.),
                ] {
                    let tail = trajectory((t - length).max(0.));
                    let mut stroke = PathBuilder::new();
                    stroke.move_to(tail.x, tail.y);
                    stroke.line_to(head.x, head.y);
                    if let Some(path) = stroke.finish() {
                        line(
                            canvas,
                            &path,
                            color(tint, (opacity * (1. - t)) as u8),
                            width * size,
                            Transform::identity(),
                        );
                    }
                }
            }
        }
    }
}
