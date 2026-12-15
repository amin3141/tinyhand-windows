mod gpu;
mod mesh;

use std::time::Instant;
use tiny_skia::Pixmap;
use windows::core::Result;

pub struct Monster {
    gpu: gpu::Renderer,
    pub frame: Pixmap,
    pub shadow: Pixmap,
    start: Instant,
    last_frame: Instant,
    tap: Option<(Instant, f32, f32)>,
    released: Option<Instant>,
    yaw: f32,
}

impl Monster {
    pub fn new() -> Result<Self> {
        let mesh = mesh::Mesh::build();
        let gpu = gpu::Renderer::new(&mesh)?;
        let mut frame = Pixmap::new(gpu::WIDTH, gpu::HEIGHT).unwrap();
        gpu.draw([0.; 4], [0., 1.], &mut frame)?;
        let mut shadow = Pixmap::new(gpu::WIDTH / 8, gpu::HEIGHT / 8).unwrap();
        update_shadow(&frame, &mut shadow);
        let start = Instant::now();
        Ok(Self {
            gpu,
            frame,
            shadow,
            start,
            last_frame: start,
            tap: None,
            released: None,
            yaw: 0.,
        })
    }

    pub fn tap(&mut self, now: Instant) {
        // A double-click starts from the current pose rather than snapping open.
        let (_, curl, scatter) = self.gesture(now);
        self.tap = Some((now, curl, scatter));
        self.released = None;
    }

    pub fn release(&mut self, now: Instant) {
        self.released = Some(now);
    }

    fn gesture(&self, now: Instant) -> (f32, f32, f32) {
        let Some((start, finger, gnats)) = self.tap else {
            return (f32::INFINITY, 0., 0.);
        };
        let age = now.saturating_duration_since(start).as_secs_f32();
        let ease = |x: f32| {
            let x = x.clamp(0., 1.);
            x * x * (3. - 2. * x)
        };
        // A quick tap completes its downstroke. A drag has no time limit.
        let lift = self.released.map_or(0., |released| {
            let elapsed = now.saturating_duration_since(released).as_secs_f32();
            ease(elapsed.min(age - 0.095) / 0.17)
        });
        let curl = (finger + (1. - finger) * ease(age / 0.085)) * (1. - lift);
        let scatter = gnats + (1. - gnats) * ease(age / 0.13) - ease((age - 0.18) / 0.85);
        (age, curl, scatter)
    }

    pub fn advance(&mut self, now: Instant, lean: f32, up: [f32; 2]) -> Result<bool> {
        let dt = now.saturating_duration_since(self.last_frame).as_secs_f32();
        let (age, curl, scatter) = self.gesture(now);
        let interval = if age < 0.35 || (self.released.is_some() && curl > 0.) {
            0.012
        } else {
            0.030
        };
        if dt < interval {
            return Ok(false);
        }
        self.last_frame = now;
        let t = now.saturating_duration_since(self.start).as_secs_f32();
        self.yaw += (lean.clamp(-1., 1.) * 0.24 - self.yaw) * (1. - (-dt * 9.).exp());
        self.gpu
            .draw([t, curl, scatter, self.yaw], up, &mut self.frame)?;
        update_shadow(&self.frame, &mut self.shadow);
        Ok(true)
    }
}

// Sample the opaque silhouette, excluding haze, then soften the small mask.
// The cast shadow follows the animated claw even on a light desktop.
fn update_shadow(frame: &Pixmap, shadow: &mut Pixmap) {
    let w = shadow.width() as usize;
    let h = shadow.height() as usize;
    let mut mask = [0u8; (gpu::WIDTH * gpu::HEIGHT / 64) as usize];
    for (i, alpha) in mask.iter_mut().enumerate() {
        let x = (i % w) * 8 + 4;
        let y = (i / w) * 8 + 4;
        *alpha = u8::from(frame.data()[(y * gpu::WIDTH as usize + x) * 4 + 3] > 180);
    }
    for y in 2..h - 2 {
        for x in 2..w - 2 {
            let mut sum = 0;
            for row in y - 2..=y + 2 {
                let mid = row * w + x;
                sum += mask[mid - 2..=mid + 2].iter().sum::<u8>();
            }
            shadow.data_mut()[(y * w + x) * 4 + 3] = sum * 2;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn model_has_dense_finite_indexed_geometry() {
        let mesh = mesh::Mesh::build();
        println!(
            "{} vertices, {} triangles",
            mesh.vertices.len(),
            mesh.indices.len() / 3
        );
        assert!(mesh.indices.len() / 3 > 250_000);
        assert!(mesh
            .indices
            .iter()
            .all(|i| (*i as usize) < mesh.vertices.len()));
        assert!(mesh.vertices.iter().all(|v| v
            .position
            .iter()
            .chain(&v.normal)
            .all(|n| n.is_finite())));
    }

    #[test]
    #[ignore = "requires Direct3D 11 hardware"]
    fn animate_monster() {
        let mut model = Monster::new().unwrap();
        let start = model.start;
        // Stored as BGRA. Look for amber nail pixels around the same
        // projected contact point on every frame, even during a long drag.
        let nail_pixels = |frame: &Pixmap| {
            (115..136)
                .flat_map(|y| (349..372).map(move |x| (x, y)))
                .filter(|&(x, y)| {
                    let p = frame.pixel(x, y).unwrap();
                    p.blue() > 190 && p.red() < 140 && p.green() < 230
                })
                .count()
        };
        let mut min_nail = usize::MAX;
        let clock = Instant::now();
        for i in 0..180 {
            let now = start + Duration::from_secs_f32(i as f32 / 30.);
            if i == 35 || i == 124 {
                model.tap(now);
            }
            if i == 112 || i == 125 {
                model.release(now);
            }
            // Exercise the padded bounds across a full range of stick angles.
            let (sin, cos) = (1.48 * (i as f32 * 0.045).sin()).sin_cos();
            model
                .advance(now, (i as f32 * 0.06).sin(), [-sin, cos])
                .unwrap();
            if (38..=112).contains(&i) {
                assert_eq!(model.gesture(now).1, 1.);
            }
            if i == 120 || i == 138 {
                assert_eq!(model.gesture(now).1, 0.);
            }
            min_nail = min_nail.min(nail_pixels(&model.frame));
            let frame = &model.frame;
            for x in 0..frame.width() {
                for y in [0, frame.height() - 1] {
                    assert_eq!(
                        frame.pixel(x, y).unwrap().alpha(),
                        0,
                        "top or bottom clipped"
                    );
                }
            }
            for y in 0..frame.height() {
                for x in [0, frame.width() - 1] {
                    assert_eq!(
                        frame.pixel(x, y).unwrap().alpha(),
                        0,
                        "left or right clipped"
                    );
                }
            }
            if let Some(dir) = std::env::var_os("MONSTER_FRAMES") {
                let mut img = model.frame.clone();
                for px in img.data_mut().chunks_exact_mut(4) {
                    px.swap(0, 2);
                }
                img.save_png(std::path::PathBuf::from(dir).join(format!("{i:03}.png")))
                    .unwrap();
            }
        }
        println!("180 frames in {:?}", clock.elapsed());
        assert!(
            min_nail > 4,
            "nail left contact region, minimum {min_nail} amber pixels"
        );
    }
}
