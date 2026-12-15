//! Swept, tapered volumes in hand-local space. Y points towards the claw,
//! Z towards the viewer. Each strand is rooted on its own moving surface.
use glam::{vec3, Vec3};
use std::f32::consts::{PI, TAU};

#[repr(C)]
#[derive(Clone, Copy)]
pub struct Vertex {
    pub position: [f32; 4],
    pub normal: [f32; 4],
    pub detail: [f32; 4],
}

#[derive(Default)]
pub struct Mesh {
    pub vertices: Vec<Vertex>,
    pub indices: Vec<u32>,
    pub steam_start: u32,
    seed: u32,
}

// Center x/y/z, half-width and half-depth of a cross section.
type Ring = [f32; 5];

fn section(profile: &[Ring], t: f32) -> Ring {
    let s = t.clamp(0., 1.) * (profile.len() - 1) as f32;
    let index = (s as usize).min(profile.len() - 2);
    let a = profile[index.saturating_sub(1)];
    let b = profile[index];
    let c = profile[index + 1];
    let d = profile[(index + 2).min(profile.len() - 1)];
    let f = s - index as f32;
    std::array::from_fn(|i| {
        let m = (c[i] - a[i]) * 0.5;
        let n = (d[i] - b[i]) * 0.5;
        let delta = c[i] - b[i];
        b[i] + f * (m + f * (3. * delta - 2. * m - n + f * (m + n - 2. * delta)))
    })
}

struct CrossSection {
    center: Vec3,
    side: Vec3,
    depth: Vec3,
}

impl CrossSection {
    fn at(profile: &[Ring], t: f32) -> Self {
        let [x, y, z, w, h] = section(profile, t);
        let center_at = |t| Vec3::from_slice(&section(profile, t)[..3]);
        let axis = (center_at(t + 0.002) - center_at(t - 0.002)).normalize();
        let basis = if axis.x.abs() > 0.97 {
            Vec3::Y
        } else {
            Vec3::X
        };
        let depth = basis.cross(axis).normalize();
        Self {
            center: vec3(x, y, z),
            side: axis.cross(depth) * w.max(0.),
            depth: depth * h.max(0.),
        }
    }
    fn point(&self, sin: f32, cos: f32) -> Vec3 {
        self.center + self.side * cos + self.depth * sin
    }
}

impl Mesh {
    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) as f32 / 16777216.
    }

    fn sweep(
        &mut self,
        part: u32,
        profile: &[Ring],
        fur: f32,
        rings: u32,
        sides: u32,
        material: u32,
    ) {
        let start = self.vertices.len() as u32;
        for row in 0..=rings {
            let t = row as f32 / rings as f32;
            let slice = CrossSection::at(profile, t);
            let before = CrossSection::at(profile, t - 0.001);
            let after = CrossSection::at(profile, t + 0.001);
            for column in 0..sides {
                let angle = TAU * column as f32 / sides as f32;
                let (sin, cos) = angle.sin_cos();
                let p = slice.point(sin, cos);
                let tangent = after.point(sin, cos) - before.point(sin, cos);
                let across = slice.depth * cos - slice.side * sin;
                let normal = tangent.cross(across).try_normalize().unwrap_or_else(|| {
                    tangent.normalize_or_zero() * if row == 0 { -1. } else { 1. }
                });
                let texture = (p.x * 0.091 + (p.y * 0.045).sin() * 2.7).sin()
                    * (p.z * 0.072 + p.y * 0.11).cos();
                let groove = if material == 1 {
                    (angle * 19. + t * 4.).sin() * 0.34
                } else {
                    texture * 1.25
                };
                let vertex = Vertex {
                    position: (p + normal * groove * (PI * t).sin())
                        .extend(part as f32)
                        .to_array(),
                    normal: normal.extend(material as f32).to_array(),
                    detail: [t, 0., texture, angle],
                };
                self.vertices.push(vertex);
                if row > 0 {
                    let a = start + (row - 1) * sides + column;
                    let b = start + (row - 1) * sides + (column + 1) % sides;
                    self.indices
                        .extend([a, a + sides, b, b, a + sides, b + sides]);
                }
            }
        }
        if fur == 0. {
            return;
        }
        let end = self.vertices.len();
        for i in start as usize..end {
            let root = self.vertices[i];
            let p = Vec3::from_slice(&root.position);
            let n = Vec3::from_slice(&root.normal);
            if n.z < -0.68 || n.length_squared() < 0.5 {
                continue;
            }
            let tangent = n.any_orthonormal_vector();
            let bitangent = n.cross(tangent);
            let random = self.random();
            let swirl = (p.y * 0.09 + p.x * 0.13 + n.z * 3.).sin();
            let flow = vec3(0.36 * swirl, -1., 0.24);
            let comb = flow - n * n.dot(flow);
            let length = fur * (0.55 + random * 0.65 + root.detail[2] * 0.17);
            let width = 0.86 + self.random() * 0.72;
            let offset =
                tangent * (self.random() - 0.5) * 3. + bitangent * (self.random() - 0.5) * 3.;
            let base = p + offset - n * 1.3;
            let bend = comb * 0.82 + offset * 0.15;
            let tip = base + (n * 0.69 + bend) * length;
            let mid = base + (n * 0.55 + bend * 0.31) * length;
            let edge = (tip - base)
                .cross(Vec3::Z)
                .try_normalize()
                .unwrap_or(tangent)
                * width;
            let first = self.vertices.len() as u32;
            let shade = self.random() * 2. - 1.;
            for (pos, f) in [
                (base - edge, 0.),
                (base + edge, 0.),
                (mid - edge * 0.53, 0.55),
                (mid + edge * 0.53, 0.55),
                (tip, 1.),
            ] {
                let mut vertex = root;
                vertex.position = pos.extend(part as f32).to_array();
                vertex.detail[1] = f;
                vertex.detail[3] = shade;
                self.vertices.push(vertex);
            }
            self.indices
                .extend([0, 1, 2, 2, 1, 3, 2, 3, 4].map(|j| first + j));
        }
    }

    pub fn build() -> Self {
        let mut mesh = Self::default();
        // Palm and wrist roll.
        mesh.sweep(
            0,
            &[
                [0., 57., 0., 0., 0.],
                [0., 85., 0., 92., 69.],
                [-1., 143., 0., 139., 90.],
                [3., 219., 0., 151., 94.],
                [5., 273., 0., 143., 78.],
                [0., 305., 0., 105., 50.],
                [0., 319., 0., 0., 0.],
            ],
            22.,
            128,
            192,
            0,
        );
        mesh.sweep(
            0,
            &[
                [0., 4., 0., 0., 0.],
                [0., 11., 0., 82., 57.],
                [0., 25., 0., 110., 76.],
                [0., 66., 0., 112., 77.],
                [0., 85., 0., 104., 72.],
                [0., 95., 0., 74., 51.],
                [0., 98., 0., 0., 0.],
            ],
            16.,
            68,
            128,
            0,
        );
        // Index finger and its curved amber nail share the same two hinges.
        mesh.sweep(
            1,
            &[
                [-53., 214., 23., 0., 0.],
                [-56., 270., 23., 55., 53.],
                [-55., 335., 18., 47., 47.],
                [-54., 395., 18., 43., 43.],
                [-55., 420., 19., 46., 46.],
                [-57., 465., 17., 40., 41.],
                [-56., 494., 19., 41., 41.],
                [-56., 519., 18., 37., 37.],
                [-56., 535., 17., 27., 26.],
                [-55., 542., 16., 0., 0.],
            ],
            18.,
            160,
            128,
            0,
        );
        mesh.sweep(
            1,
            &[
                [-55., 511., 22., 0., 0.],
                [-54., 536., 23., 26., 24.],
                [-53., 561., 25., 20., 18.],
                [-50., 582., 21., 10., 9.],
                [-45., 593., 16., 0., 0.],
            ],
            0.,
            52,
            64,
            1,
        );
        // The three folded digits turn away from the camera at the first joint.
        for (part, x, y, r) in [
            (2, 29., 363., 43.),
            (3, 101., 341., 39.),
            (4, 155., 297., 32.),
        ] {
            mesh.sweep(
                part,
                &[
                    [x * 0.68, 173., 30., 0., 0.],
                    [x * 0.87, y - 121., 40., r * 0.89, r],
                    [x, y - 48., 41., r, r],
                    [x, y - 13., 23., r * 0.96, r],
                    [x - 3., y, -12., r * 0.90, r * 0.89],
                    [x - 9., y - 24., -50., r * 0.85, r * 0.87],
                    [x - 12., y - 69., -74., r * 0.72, r * 0.81],
                    [x - 16., y - 95., -73., 0., 0.],
                ],
                17.,
                92,
                96,
                0,
            );
        }
        mesh.sweep(
            5,
            &[
                [-78., 101., 2., 0., 0.],
                [-111., 153., 15., 51., 46.],
                [-133., 211., 30., 51., 48.],
                [-142., 257., 12., 44., 42.],
                [-141., 283., -10., 33., 31.],
                [-138., 301., -25., 0., 0.],
            ],
            18.,
            94,
            104,
            0,
        );
        for (part, x, y, sign) in [(5, -145., 276., -1.), (4, 151., 305., 1.)] {
            mesh.sweep(
                part,
                &[
                    [x, y - 26., 4., 0., 0.],
                    [x, y, 4., 25., 24.],
                    [x + sign * 9., y + 23., 5., 18., 17.],
                    [x + sign * 19., y + 42., -1., 9., 9.],
                    [x + sign * 22., y + 56., -10., 0., 0.],
                ],
                0.,
                48,
                64,
                1,
            );
        }
        // Each insect has a tapered body and two hinged wings.
        for part in 6..9 {
            mesh.sweep(
                part,
                &[
                    [0., -8., 0., 0., 0.],
                    [0., -3., 0., 5.2, 5.],
                    [0., 3., 0., 5., 4.],
                    [0., 7., 0., 3.5, 3.5],
                    [0., 8., 0., 0., 0.],
                ],
                0.,
                16,
                16,
                3,
            );
            for side in [-1., 1.] {
                mesh.sweep(
                    part,
                    &[
                        [0., 2., 1., 0., 0.],
                        [side * 4., 6., 1., 3., 1.],
                        [side * 9., 11., 1., 3.6, 1.],
                        [side * 12., 14., 1., 0., 0.],
                    ],
                    0.,
                    12,
                    12,
                    4,
                );
            }
        }
        // Each strip starts on a different part of the hand. The shader moves
        // the cross sections up and towards the eye and rolls their edges.
        mesh.steam_start = mesh.indices.len() as u32;
        const STEPS: u32 = 48;
        for (id, (x, y, z, width)) in [
            (-152., 238., -25., 47.),
            (-68., 336., -12., 38.),
            (14., 332., 18., 44.),
            (95., 297., -26., 53.),
            (153., 243., -2., 45.),
            (21., 186., 63., 36.),
        ]
        .into_iter()
        .enumerate()
        {
            for row in 0..=STEPS {
                let first = mesh.vertices.len() as u32;
                for side in [-1., 1.] {
                    mesh.vertices.push(Vertex {
                        position: [x, y, z, 0.],
                        normal: [0., 0., 1., 5.],
                        detail: [side, row as f32 / STEPS as f32, id as f32, width],
                    });
                }
                if row < STEPS {
                    mesh.indices.extend([0, 1, 2, 2, 1, 3].map(|i| i + first));
                }
            }
        }
        mesh
    }
}
