use crate::art::*;
use tiny_skia::*;

pub struct Dock {
    x: f32,
    y: f32,
    scale: f32,
}
pub const MORE: usize = 6;
pub const SOUND: usize = 7;
pub const HIDE: usize = 8;
impl Dock {
    pub fn new(w: f32, h: f32, dpi: f32) -> Self {
        let scale = dpi.min((w - 8.) / 382.).max(0.25);
        Self {
            x: (w - 382. * scale) * 0.5,
            y: h - 70. * scale,
            scale,
        }
    }
    pub fn hit(&self, pt: Point) -> Option<usize> {
        let x = (pt.x - self.x) / self.scale;
        let y = (pt.y - self.y) / self.scale;
        if (0.0..382.).contains(&x) && (0.0..54.).contains(&y) {
            Some(((x - 6.).max(0.) as usize / 41).min(HIDE))
        } else {
            None
        }
    }
    pub fn near(&self, pt: Point) -> bool {
        pt.y > self.y - 22. * self.scale
            && (pt.x - self.x).abs() < 410. * self.scale
            && pt.x > self.x - 22. * self.scale
    }
    pub fn gallery_hit(&self, pt: Point, page: usize, n: usize) -> Option<usize> {
        let x = (pt.x - self.x) / self.scale - 7.;
        let y = (pt.y - self.y) / self.scale + 241.;
        if !(0.0..368.).contains(&x) || !(0.0..230.).contains(&y) {
            return None;
        }
        let i = page * 40 + (y / 46.) as usize * 8 + (x / 46.) as usize;
        (i < n).then_some(i)
    }
    pub fn gallery(
        &self,
        p: &mut PixmapMut,
        thumbs: &[Pixmap],
        page: usize,
        style: usize,
        hover: Option<usize>,
    ) {
        let tf = Transform::from_translate(self.x, self.y).pre_scale(self.scale, self.scale);
        rounded(p, 0., -248., 382., 244., 15., color(0x292630, 252), tf);
        for (offset, img) in thumbs.iter().skip(page * 40).take(40).enumerate() {
            let i = page * 40 + offset;
            let slot = tf.pre_translate(
                7. + (offset % 8) as f32 * 46.,
                -241. + (offset / 8) as f32 * 46.,
            );
            if i == style || hover == Some(i) {
                rounded(p, 1., 1., 44., 44., 9., color(0x645a74, 255), slot);
            }
            let k = 37. / img.height().max(img.width()) as f32;
            blit(
                p,
                img,
                slot.pre_translate(
                    23. - img.width() as f32 * k / 2.,
                    23. - img.height() as f32 * k / 2.,
                )
                .pre_scale(k, k),
            );
        }
    }
    pub fn draw(
        &self,
        p: &mut PixmapMut,
        thumbs: &[Pixmap],
        pins: &[usize; 5],
        style: usize,
        sound: bool,
        hover: Option<usize>,
    ) {
        let tf = Transform::from_translate(self.x, self.y).pre_scale(self.scale, self.scale);
        rounded(p, 0., 2., 382., 54., 17., color(0, 65), tf);
        rounded(p, 0., 0., 382., 54., 17., color(0xa8a4b6, 200), tf);
        rounded(p, 0.8, 0.8, 380.4, 52.4, 16., color(0x23212a, 246), tf);
        for i in 0..9 {
            let x = 7. + i as f32 * 41.;
            let slot = tf.pre_translate(x, 7.);
            if hover == Some(i) || (i < 5 && pins[i] == style) || (i == 5 && style == LASER) {
                rounded(
                    p,
                    0.,
                    0.,
                    38.,
                    40.,
                    10.,
                    color(if hover == Some(i) { 0x686273 } else { 0x4c465b }, 255),
                    slot,
                );
            }
            if i < 5 {
                let img = &thumbs[pins[i]];
                let k = 32. / img.height().max(img.width()) as f32;
                blit(
                    p,
                    img,
                    slot.pre_translate(19. - img.width() as f32 * k / 2., 4.)
                        .pre_scale(k, k),
                );
            } else if i == 5 {
                let pt = Point::from_xy(self.x + (x + 19.) * self.scale, self.y + 27. * self.scale);
                laser(p, pt, 3.7 * self.scale);
            } else if i == MORE {
                for cx in [12., 19., 26.] {
                    p.fill_path(
                        &PathBuilder::from_circle(cx, 20., 1.6).unwrap(),
                        &paint(color(0xf6f3ff, 255)),
                        FillRule::Winding,
                        slot,
                        None,
                    );
                }
            } else {
                let mut b = PathBuilder::new();
                if i == HIDE {
                    b.move_to(14., 15.);
                    b.line_to(24., 25.);
                    b.move_to(24., 15.);
                    b.line_to(14., 25.);
                } else {
                    b.move_to(10., 17.);
                    b.line_to(14., 17.);
                    b.line_to(19., 13.);
                    b.line_to(19., 27.);
                    b.line_to(14., 23.);
                    b.line_to(10., 23.);
                    b.close();
                    if sound {
                        b.move_to(23., 16.);
                        b.quad_to(27., 20., 23., 24.);
                    } else {
                        b.move_to(23., 17.);
                        b.line_to(28., 23.);
                        b.move_to(28., 17.);
                        b.line_to(23., 23.);
                    }
                }
                line(p, &b.finish().unwrap(), color(0xf0edf7, 255), 1.8, slot);
            }
        }
    }
}
#[allow(clippy::too_many_arguments)]
fn rounded(p: &mut PixmapMut, x: f32, y: f32, w: f32, h: f32, r: f32, c: Color, tf: Transform) {
    let mut b = PathBuilder::new();
    b.move_to(x + r, y);
    b.line_to(x + w - r, y);
    b.quad_to(x + w, y, x + w, y + r);
    b.line_to(x + w, y + h - r);
    b.quad_to(x + w, y + h, x + w - r, y + h);
    b.line_to(x + r, y + h);
    b.quad_to(x, y + h, x, y + h - r);
    b.line_to(x, y + r);
    b.quad_to(x, y, x + r, y);
    b.close();
    p.fill_path(&b.finish().unwrap(), &paint(c), FillRule::Winding, tf, None);
}
