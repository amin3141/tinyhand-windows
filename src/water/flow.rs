//! Depth-averaged gravity waves on a closed shell. Heights live on the surface,
//! currents on the arcs between samples. An arc transfers the same volume
//! out of one cell and into its neighbour, including across the silhouette.
use super::thickness;
use glam::{vec2, Vec2};

const W: usize = 32;
const H: usize = 44;
const N: usize = W * H;
const DX: f32 = 14.;
const ORIGIN: Vec2 = Vec2::new(-217., -28.);
const GRAVITY: f32 = 4200.;
const WAVE_SPEED: f32 = 365.; // reference speed used to scale stored flux

pub fn coordinates(p: Vec2) -> [f32; 4] {
    let q = (p - ORIGIN) / DX;
    let i = q.floor();
    let uv = q - i;
    [i.x + i.y * W as f32, uv.x, uv.y, W as f32]
}

struct Arc {
    a: usize,
    b: usize,
    tangent: Vec2,
    inv_length: f32,
    current: f32,
    tap: f32,
    lever: f32,
    depth: f32,
}
pub struct Flow {
    arcs: Vec<Arc>,
    heights: Vec<f32>,
    drift: Vec<Vec2>,
    padded: Vec<(usize, usize)>,
    pub field: Vec<[[f32; 4]; 2]>,
    pub energy: f32,
    coast: f32,
}

fn pos(i: usize) -> Vec2 {
    ORIGIN + DX * vec2((i % W) as f32, (i / W) as f32)
}

impl Flow {
    pub fn new() -> Self {
        let mut arcs = Vec::new();
        let mut padded = Vec::new();
        let z: Vec<f32> = (0..N).map(|i| thickness(pos(i)).max(0.).sqrt()).collect();
        let contact = vec2(-58.5, 527.);
        for i in 0..N {
            if z[i] == 0. {
                // Extend values just past the waterline for bilinear sampling.
                let q = pos(i);
                let nearest = (0..N)
                    .filter(|&j| z[j] > 0.)
                    .min_by_key(|&j| pos(j).distance_squared(q) as u32)
                    .unwrap();
                padded.push((i, nearest));
                continue;
            }
            for j in [i + 1, i + W] {
                if z[j] == 0. {
                    continue;
                }
                for (side, depth) in [(0, 1.), (N, -0.78)] {
                    let edge = (pos(j) - pos(i)).extend(depth * (z[j] - z[i]));
                    let tangent = edge.normalize().truncate();
                    let center = (pos(i) + pos(j)) * 0.5 - contact;
                    let tap = if side == 0 {
                        center.normalize_or_zero().dot(tangent)
                            * (-center.length_squared() / 3000.).exp()
                    } else {
                        0.
                    };
                    arcs.push(Arc {
                        a: i + side,
                        b: j + side,
                        tangent,
                        inv_length: edge.length().recip(),
                        current: 0.,
                        depth: 0.,
                        tap,
                        lever: center.perp().dot(tangent),
                    });
                }
            }
            if [i - 1, i + 1, i - W, i + W].iter().any(|&j| z[j] == 0.) {
                // The fold joins the front to the shallower back. The
                // tangent at the fold points along the viewing axis.
                arcs.push(Arc {
                    a: i,
                    b: i + N,
                    tangent: Vec2::ZERO,
                    inv_length: (1.78 * z[i] + DX).recip(),
                    current: 0.,
                    depth: 0.,
                    tap: 0.,
                    lever: 0.,
                });
            }
        }
        let depths: Vec<_> = z
            .iter()
            .enumerate()
            .map(|(i, &half)| {
                // A curved glass core under thicker pools on the palm.
                let p = pos(i);
                let pool = (-p.distance_squared(vec2(0., 182.)) / 18000.).exp();
                13. + half * 0.24 + pool * 13.
            })
            .collect();
        for arc in &mut arcs {
            arc.depth = (depths[arc.a % N] + depths[arc.b % N]) * 0.5;
        }
        let mut field = vec![[[0.; 4]; 2]; N];
        for (i, d) in depths.iter().enumerate() {
            field[i][1][2] = *d;
        }
        Self {
            arcs,
            heights: vec![0.; 2 * N],
            drift: vec![Vec2::ZERO; N],
            padded,
            field,
            energy: 0.,
            coast: 0.,
        }
    }
    pub fn impulse(&mut self, strength: f32) {
        for arc in &mut self.arcs {
            arc.current += strength * arc.tap;
        }
        self.energy = 1.;
        self.coast = 0.;
    }
    pub fn reset(&mut self) {
        for arc in &mut self.arcs {
            arc.current = 0.;
        }
        self.heights.fill(0.);
        self.drift.fill(Vec2::ZERO);
        self.coast = 0.;
        self.energy = 0.;
    }
    pub fn step(&mut self, dt: f32, dv: Vec2, spin_change: f32) {
        // Integrate the component of the acceleration along each arc,
        // then let gravity redistribute the displaced layer. Velocities are
        // expressed in height units (current = speed * depth / wave speed).
        let steps = (dt * 120.).ceil().max(1.) as usize;
        let h = dt / steps as f32;
        // Keep the original resistance under acceleration, then ease it
        // off as the water coasts. Viscosity still damps the fine ripples.
        // Convert angular motion to tangential motion near the palm.
        if dv.length() + spin_change.abs() * 300. > 800. * dt {
            self.coast = 0.;
        } else {
            self.coast = (self.coast + dt).min(0.4);
        }
        let t = self.coast / 0.4;
        let drag = (-(3.6 - 0.97 * t * t * (3. - 2. * t)) * h).exp();
        for arc in &mut self.arcs {
            let kick = dv.dot(arc.tangent) + spin_change * arc.lever;
            arc.current -= kick * (arc.depth / WAVE_SPEED) * 0.115;
        }
        for _ in 0..steps {
            let mut changes = [0f32; 2 * N];
            for arc in &mut self.arcs {
                let slope = (self.heights[arc.a] - self.heights[arc.b]) * arc.inv_length;
                arc.current = (arc.current + h * (GRAVITY * arc.depth / WAVE_SPEED) * slope) * drag;
                // Damp ripples shorter than a few cells with a conservative
                // diffusion flux. Long swells still travel around the hand.
                let viscosity = 1460. * slope;
                let volume = h * arc.inv_length * (WAVE_SPEED * arc.current + viscosity);
                changes[arc.a] -= volume;
                changes[arc.b] += volume;
            }
            // Every arc reads the same water levels for this substep.
            for (height, delta) in self.heights.iter_mut().zip(changes) {
                *height += delta;
            }
        }
        // Integrate local drift to carry short wave fronts with the current.
        for [s, m] in &mut self.field {
            *s = [0.; 4];
            m[0] = 0.;
            m[1] = 0.;
        }
        for arc in self.arcs.iter().filter(|a| a.b < N) {
            let slope =
                arc.tangent * ((self.heights[arc.b] - self.heights[arc.a]) * arc.inv_length * 0.5);
            let flux = arc.tangent * arc.current * 0.5;
            for i in [arc.a, arc.b] {
                let [surface, motion] = &mut self.field[i];
                surface[1] += slope.x;
                surface[2] += slope.y;
                motion[0] += flux.x;
                motion[1] += flux.y;
            }
        }
        self.energy = 0.;
        for (i, [surface, motion]) in self.field.iter_mut().enumerate() {
            let height = self.heights[i];
            let velocity = vec2(motion[0], motion[1]);
            self.drift[i] = (self.drift[i] + velocity * dt * 7.2) * (-2.8 * dt).exp();
            // Ease into the displacement limit so a hard reversal keeps moving
            // the short wave fronts instead of pinning the texture in place.
            let drift = self.drift[i];
            let shift = drift / (1. + drift.length_squared() / 38f32.powi(2)).sqrt();
            motion[0] = shift.x;
            motion[1] = shift.y;
            surface[0] = height;
            surface[3] = (velocity.length() * 0.045).min(1.);
            self.energy = self.energy.max(height.abs()).max(velocity.length());
        }
        for &(i, j) in &self.padded {
            self.field[i] = self.field[j];
        }
        // Filter just the visual displacement near the silhouette. Keep the
        // simulated heights intact so smoothing never adds or removes water.
        let heights: [f32; N] = std::array::from_fn(|i| self.field[i][0][0]);
        for i in W + 1..N - W - 1 {
            self.field[i][0][0] = (4. * heights[i]
                + heights[i - 1]
                + heights[i + 1]
                + heights[i - W]
                + heights[i + W])
                * 0.125;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn water_flick_crosses_the_palm_then_settles() {
        // Equal travel, different durations. Measure the rebound after
        // the pointer stops, independently of the shader's ambient waves.
        let stroke = |hz: u32, frames: u32| {
            let dt = 1. / hz as f32;
            let mut inertia = super::super::Inertia::default();
            let mut flow = Flow::new();
            let mut peak = 0f32;
            let mut after = 0f32;
            let mut last_swell = 0f32;
            let mut swing = [0f32; 2];
            let mut total = Vec2::ZERO;
            let mut previous = 0.;
            for i in 1..=frames + hz * 4 {
                let t = (i as f32 / frames as f32).min(1.);
                let x = 850. * t * t * (3. - 2. * t);
                let dv = inertia.impulse(vec2(x - previous, 0.), dt);
                total += dv;
                previous = x;
                flow.step(dt, dv, 0.);
                assert!(flow.heights.iter().sum::<f32>().abs() < 0.025);
                let mut l = 0.;
                let mut r = 0.;
                let mut count = 0;
                let mut norm = 0.;
                for (j, height) in flow.heights[..N].iter().enumerate() {
                    let p = pos(j);
                    if p.distance_squared(vec2(0., 180.)) < 125. * 125. {
                        norm += height * height;
                        if p.x < 0. {
                            l += height;
                        } else {
                            r += height;
                        }
                        count += 1;
                    }
                }
                let rms = (norm / count as f32).sqrt();
                peak = peak.max(rms);
                if i >= frames {
                    // Track the last rebound above 5% of peak palm displacement.
                    if rms >= 0.05 * peak {
                        last_swell = (i - frames) as f32 * dt;
                    }
                    let tilt = (r - l) / count as f32;
                    swing[0] = swing[0].min(tilt);
                    swing[1] = swing[1].max(tilt);
                    if i >= frames + hz / 5 {
                        after = after.max(rms);
                    }
                }
            }
            println!("{hz} Hz, {frames} frames: peak {peak:.2}, after {after:.2}, last swell {last_swell:.2}s, swing {swing:?}, residual {:.2}",flow.energy);
            assert!(
                (1.9..2.6).contains(&last_swell),
                "swell duration {last_swell}s"
            );
            assert!(total.length() < 0.025 && flow.energy < 0.5);
            (peak, after, swing)
        };
        let slow = stroke(60, 60);
        let fast = stroke(60, 6);
        assert!(fast.0 > 3. * slow.0 && fast.1 > slow.0);
        assert!(fast.2[0] < -0.5 && fast.2[1] > 0.5);
        for hz in [30, 120] {
            let other = stroke(hz, hz / 10);
            assert!((0.8..1.2).contains(&(other.0 / fast.0)));
        }
    }

    #[test]
    fn water_jerk_boost_is_transient() {
        let mut motion = super::super::Inertia::default();
        let dt = 1. / 60.;
        let kick = motion.impulse(vec2(100., 0.), dt);
        assert!(kick.x > motion.velocity.x * 1.2);
        for _ in 0..90 {
            motion.impulse(vec2(100., 0.), dt);
        }
        assert!(motion.impulse(vec2(100., 0.), dt).length() < 0.01);
        let v = motion.velocity;
        assert!(motion.impulse(Vec2::ZERO, dt).x < 1.2 * (motion.velocity - v).x);
    }

    #[test]
    fn water_propagates_around_the_back_and_conserves_volume() {
        let mut f = Flow::new();
        f.impulse(27.);
        let mut back = 0f32;
        let mut palm = 0f32;
        let mut peak = 0f32;
        for k in 0..480 {
            f.step(1. / 120., Vec2::ZERO, 0.);
            assert!(f.heights.iter().sum::<f32>().abs() < 0.01);
            if k == 0 {
                assert!(f.heights[N..].iter().all(|x| *x == 0.));
            }
            for i in 0..N {
                back = back.max(f.heights[i + N].abs());
                if pos(i).distance(vec2(0., 180.)) < 80. {
                    palm = palm.max(f.heights[i].abs());
                }
            }
            peak = peak.max(f.energy);
        }
        assert!(back > 0.3 && palm > 0.1, "back={back} palm={palm}");
        assert!(f.energy < peak * 0.025, "wave did not dissipate");
    }
}
