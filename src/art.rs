use crate::animation::Animation;
use std::borrow::Cow;
use tiny_skia::*;

pub struct Hand {
    pub id: &'static str,
    pub title: Cow<'static, str>,
    pub ink: u32,
    pub body: Cow<'static, [u8]>,
    pub shaft: Cow<'static, [u8]>,
    pub shadow: Cow<'static, [u8]>,
    pub thumb: Cow<'static, [u8]>,
    pub tip: Point,
    pub wrist_x: f32,
    pub shaft_x: f32,
    pub pad: f32,
}
macro_rules! hand {
    ($id:literal,$name:literal,$color:expr,$x:expr,$y:expr,$wx:expr,$rx:expr,$pad:expr) => {
        Hand {
            id: $id,
            title: Cow::Borrowed($name),
            ink: $color,
            tip: Point { x: $x, y: $y },
            wrist_x: $wx,
            shaft_x: $rx,
            pad: $pad,
            body: Cow::Borrowed(include_bytes!(concat!("../assets/", $id, "/hand.png"))),
            shaft: Cow::Borrowed(include_bytes!(concat!("../assets/", $id, "/rod.png"))),
            shadow: Cow::Borrowed(include_bytes!(concat!("../assets/", $id, "/shadow.png"))),
            thumb: Cow::Borrowed(include_bytes!(concat!("../assets/", $id, "/thumb.png"))),
        }
    };
}
include!("catalog.rs");
pub fn hands() -> &'static [Hand] {
    HANDS
}
pub const LASER: usize = 36;

// The layered Win32 surface consumes premultiplied BGRA. Keep all paints and
// sprites in that order so presenting a frame needs no pixel conversion.
pub fn color(hex: u32, alpha: u8) -> Color {
    Color::from_rgba8(hex as u8, (hex >> 8) as u8, (hex >> 16) as u8, alpha)
}
pub fn decode(data: &[u8]) -> Pixmap {
    let mut p = Pixmap::decode_png(data).expect("bundled sprite");
    for v in p.data_mut().chunks_exact_mut(4) {
        v.swap(0, 2);
    }
    p
}
pub fn paint(c: Color) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color(c);
    p
}
pub fn line(p: &mut PixmapMut, path: &Path, c: Color, width: f32, tf: Transform) {
    let stroke = Stroke {
        width,
        line_cap: LineCap::Round,
        line_join: LineJoin::Round,
        ..Default::default()
    };
    p.stroke_path(path, &paint(c), &stroke, tf, None);
}
pub fn blit(p: &mut PixmapMut, sprite: &Pixmap, tf: Transform) {
    let brush = PixmapPaint {
        quality: FilterQuality::Bilinear,
        ..Default::default()
    };
    p.draw_pixmap(0, 0, sprite.as_ref(), &brush, tf, None);
}

pub struct Sprite {
    body: Vec<Pixmap>,
    shaft: Pixmap,
    shade: Pixmap,
    shaft_width: f32,
    pub animation: Option<Animation>,
}
pub struct Placement {
    tip: Point,
    scale: f32,
    side: f32,
    axial: f32,
    press: f32,
    pub up: [f32; 2],
}

impl Sprite {
    pub fn advance(
        &mut self,
        now: std::time::Instant,
        lean: f32,
        invalidate: bool,
        pose: &Placement,
        scene: Option<&mut dyn crate::water::Background>,
    ) -> bool {
        let Some(animation) = &mut self.animation else {
            return false;
        };
        if invalidate {
            animation.invalidate();
        }
        animation.track(now, pose.tip, pose.scale, pose.up);
        match animation.advance(now, lean, pose.up, scene) {
            Ok(changed) => changed,
            Err(_) => {
                // Keep pointing with the bundled sprite if the GPU is lost.
                self.animation = None;
                true
            }
        }
    }

    pub fn load(hand: &Hand) -> Self {
        let mut body = vec![decode(&hand.body)];
        // Area-filtered levels keep fine materials stable as the stick rotates.
        while body.last().unwrap().height() > 100 {
            let src = body.last().unwrap();
            let mut dst = Pixmap::new(src.width().div_ceil(2), src.height().div_ceil(2)).unwrap();
            for y in 0..dst.height() {
                for x in 0..dst.width() {
                    let mut sum = [0u16; 4];
                    for yy in [2 * y, (2 * y + 1).min(src.height() - 1)] {
                        for xx in [2 * x, (2 * x + 1).min(src.width() - 1)] {
                            let i = ((yy * src.width() + xx) * 4) as usize;
                            for (a, b) in sum.iter_mut().zip(&src.data()[i..i + 4]) {
                                *a += u16::from(*b);
                            }
                        }
                    }
                    let i = ((y * dst.width() + x) * 4) as usize;
                    for (v, total) in dst.data_mut()[i..i + 4].iter_mut().zip(sum) {
                        *v = ((total + 2) / 4) as u8;
                    }
                }
            }
            body.push(dst);
        }
        let shaft = decode(&hand.shaft);
        let row = shaft.width() as usize * 4;
        let start = shaft.height() as usize / 2 * row;
        let shaft_width = shaft.data()[start..start + row]
            .chunks_exact(4)
            .filter(|p| p[3] > 128)
            .count() as f32;
        let animation = Animation::new(hand.id, &body);
        Self {
            animation,
            body,
            shaft,
            shade: decode(&hand.shadow),
            shaft_width,
        }
    }

    pub fn placement(
        &self,
        h: f32,
        hand: &Hand,
        tip: Point,
        grip_x: f32,
        press: f32,
        size: f32,
    ) -> Placement {
        let grip = Point::from_xy(grip_x, h * 1.12);
        let scale = h * size * (1.0 - 0.06 * press) / self.body[0].height() as f32;
        let side = (hand.tip.x - hand.wrist_x) * scale;
        let dx = tip.x - grip.x;
        let dy = tip.y - grip.y;
        let axial = (dx * dx + dy * dy - side * side).max(0.).sqrt();
        // Rotate the unbent shaft around an off-screen grip, with the measured
        // fingertip exactly on the target even on asymmetrical hands.
        let angle = dy.atan2(dx) - (-axial).atan2(side);
        let (s, c) = angle.sin_cos();
        // Screen up expressed in the mesh's XY plane (positive Y points up).
        Placement {
            tip,
            scale,
            side,
            axial,
            press,
            up: [-s, c],
        }
    }

    #[cfg(test)]
    pub fn draw(
        &mut self,
        p: &mut PixmapMut,
        hand: &Hand,
        tip: Point,
        grip_x: f32,
        press: f32,
        size: f32,
    ) {
        let placement = self.placement(p.height() as f32, hand, tip, grip_x, press, size);
        self.draw_placed(p, hand, placement);
    }

    pub fn draw_placed(&mut self, p: &mut PixmapMut, hand: &Hand, placement: Placement) {
        let Placement {
            tip,
            scale,
            side,
            axial,
            press,
            up: [neg_s, c],
        } = placement;
        let h = p.height() as f32;
        let s = -neg_s;
        let base = Transform::from_row(c, s, -s, c, tip.x, tip.y);
        let relative = |x, y, sx, sy| base.pre_translate(x, y).pre_scale(sx, sy);
        // Extend the stick inside moving cuffs so it remains attached.
        let overlap = self.animation.as_ref().map_or(0., Animation::shaft_overlap);
        let wrist_y = (self.body[0].height() as f32 - 1. - hand.tip.y - overlap) * scale;
        let length = (axial - wrist_y).max(1.);
        let lift = h * 0.06 * (1. - 0.8 * press);
        let shade_tf = Transform::from_translate(lift * 0.6, lift).pre_concat(base);
        let axis = -side;
        let radius = (self.shaft_width * scale * 0.5 + h * 0.025).max(2.);
        let middle = self.shaft_width * scale / (radius * 2.);
        let shade = LinearGradient::new(
            Point::from_xy(axis - radius, 0.),
            Point::from_xy(axis + radius, 0.),
            vec![
                GradientStop::new(0., color(0, 0)),
                GradientStop::new(0.5, color(0, (middle * 80.).min(65.) as u8)),
                GradientStop::new(1., color(0, 0)),
            ],
            SpreadMode::Pad,
            Transform::identity(),
        )
        .unwrap();
        let shaft_shadow = Paint {
            shader: shade,
            ..Default::default()
        };
        if let Some(rect) = Rect::from_xywh(axis - radius, wrist_y, 2. * radius, length) {
            p.fill_rect(rect, &shaft_shadow, shade_tf, None);
        }
        let bw = self.body[0].width() as f32;
        let bh = self.body[0].height() as f32;
        let shadow_tf = shade_tf
            .pre_translate(
                -(hand.tip.x + hand.pad) * scale,
                -(hand.tip.y + hand.pad) * scale,
            )
            .pre_scale(
                (bw + 2. * hand.pad) * scale / self.shade.width() as f32,
                (bh + 2. * hand.pad) * scale / self.shade.height() as f32,
            );
        if !self.animation.as_ref().is_some_and(Animation::casts_shadow) {
            blit(p, &self.shade, shadow_tf);
        }
        blit(
            p,
            &self.shaft,
            relative(
                axis - hand.shaft_x * scale,
                wrist_y - 0.6,
                scale,
                (length + 1.) / self.shaft.height() as f32,
            ),
        );
        if let Some(animation) = &mut self.animation {
            let material = relative(-hand.tip.x * scale, -hand.tip.y * scale, scale, scale);
            animation.draw(p, material, bh * scale, lift);
            return;
        }
        let mip = self
            .body
            .iter()
            .rev()
            .find(|m| m.height() as f32 >= bh * scale)
            .unwrap_or(&self.body[0]);
        blit(
            p,
            mip,
            relative(
                -hand.tip.x * scale,
                -hand.tip.y * scale,
                bw * scale / mip.width() as f32,
                bh * scale / mip.height() as f32,
            ),
        );
    }
}
pub fn laser(p: &mut PixmapMut, pt: Point, r: f32) {
    let stops = [
        (0., 0xfffafa, 255),
        (0.12, 0xffe6de, 255),
        (0.23, 0xff3420, 255),
        (0.28, 0xff291f, 215),
        (0.48, 0xff281c, 75),
        (1., 0xff281c, 0),
    ];
    let shader = RadialGradient::new(
        pt,
        pt,
        r * 4.,
        stops
            .map(|(f, c, a)| GradientStop::new(f, color(c, a)))
            .to_vec(),
        SpreadMode::Pad,
        Transform::identity(),
    )
    .unwrap();
    p.fill_path(
        &PathBuilder::from_circle(pt.x, pt.y, r * 4.).unwrap(),
        &Paint {
            shader,
            ..Default::default()
        },
        FillRule::Winding,
        Transform::identity(),
        None,
    );
}
