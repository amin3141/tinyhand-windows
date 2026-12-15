use crate::{art::blit, lava::Lava, monster::Monster, water::Water};
use std::time::Instant;
use tiny_skia::{IntRect, Pixmap, PixmapMut, Point, Transform};

enum Motion {
    Lava(Lava),
    Monster(Monster),
    Water(Water),
}

pub struct Animation {
    motion: Motion,
    patch: Patch,
}

impl Animation {
    pub fn new(id: &str, levels: &[Pixmap]) -> Option<Self> {
        let motion = match id {
            "lava" => Motion::Lava(Lava::new(&levels[1], Instant::now())),
            "monster" => Motion::Monster(Monster::new().ok()?),
            "water" => Motion::Water(Water::new().ok()?),
            _ => return None,
        };
        Some(Self {
            motion,
            patch: Patch::default(),
        })
    }

    pub fn tap(&mut self, now: Instant, point: Point) {
        match &mut self.motion {
            Motion::Lava(lava) => lava.tap(now, point),
            Motion::Monster(monster) => monster.tap(now),
            Motion::Water(water) => water.press(now),
        }
    }
    pub fn release(&mut self, now: Instant) {
        match &mut self.motion {
            Motion::Monster(monster) => monster.release(now),
            Motion::Water(water) => water.release(now),
            Motion::Lava(_) => (),
        }
    }
    pub fn track(&mut self, now: Instant, tip: Point, scale: f32, up: [f32; 2]) {
        if let Motion::Water(water) = &mut self.motion {
            water.track(now, tip, scale, up);
        }
    }
    pub fn advance(
        &mut self,
        now: Instant,
        lean: f32,
        up: [f32; 2],
        scene: Option<&mut dyn crate::water::Background>,
    ) -> windows::core::Result<bool> {
        match &mut self.motion {
            Motion::Lava(lava) => Ok(lava.advance(now)),
            Motion::Monster(monster) => monster.advance(now, lean, up),
            Motion::Water(water) => water.advance(now, up, scene),
        }
    }
    pub fn invalidate(&mut self) {
        if let Motion::Water(water) = &mut self.motion {
            water.needs_refresh = true;
        }
        self.patch.invalidate();
    }
    pub fn shaft_overlap(&self) -> f32 {
        match self.motion {
            Motion::Monster(_) => 105.,
            Motion::Water(_) => 18.,
            Motion::Lava(_) => 0.,
        }
    }
    pub fn casts_shadow(&self) -> bool {
        matches!(self.motion, Motion::Monster(_) | Motion::Water(_))
    }
    pub fn refresh(&mut self, canvas: &mut PixmapMut) -> Option<IntRect> {
        let (frame, shadow) = match &self.motion {
            Motion::Lava(lava) => (&lava.frame, None),
            Motion::Monster(monster) => (&monster.frame, Some(&monster.shadow)),
            Motion::Water(water) => (&water.frame, Some(&water.shadow)),
        };
        self.patch.refresh(canvas, frame, shadow)
    }
    pub fn draw(&mut self, canvas: &mut PixmapMut, transform: Transform, height: f32, lift: f32) {
        match &self.motion {
            Motion::Lava(lava) => lava.draw(canvas, &mut self.patch, transform, height),
            Motion::Water(water) => {
                // One model unit per texel, centered on the wrist in X.
                let tf = transform.pre_translate(523. - 392., 533. - 607.);
                self.patch
                    .draw(canvas, &water.frame, tf, true, Some((&water.shadow, lift)));
            }
            Motion::Monster(monster) => {
                // Mesh point (-45,593) in the padded [-560,560] x [-190,770]
                // viewport stays pinned to the cursor throughout the bend.
                let tf = transform.pre_translate(480. - 515., 6. - 177.).pre_scale(
                    1120. / monster.frame.width() as f32,
                    960. / monster.frame.height() as f32,
                );
                self.patch.draw(
                    canvas,
                    &monster.frame,
                    tf,
                    true,
                    Some((&monster.shadow, lift)),
                );
            }
        }
    }
}

// Only the hand changes when the pointer is at rest. Save the composited
// background under its footprint, including any ink and stick.
struct Backdrop {
    bounds: IntRect,
    pixels: Pixmap,
    transform: Transform,
    lift: f32,
}

fn composite(
    canvas: &mut PixmapMut,
    frame: &Pixmap,
    tf: Transform,
    shadow: Option<&Pixmap>,
    lift: f32,
) {
    if let Some(mask) = shadow {
        let scale = frame.width() as f32 / mask.width() as f32;
        blit(
            canvas,
            mask,
            tf.pre_scale(scale, scale).post_translate(lift * 0.6, lift),
        );
    }
    blit(canvas, frame, tf);
}

#[derive(Default)]
pub struct Patch {
    backdrop: Option<Backdrop>,
    capture_backdrop: bool,
}

impl Patch {
    pub fn invalidate(&mut self) {
        self.backdrop = None;
        self.capture_backdrop = false;
    }

    fn refresh(
        &mut self,
        canvas: &mut PixmapMut,
        frame: &Pixmap,
        shadow: Option<&Pixmap>,
    ) -> Option<IntRect> {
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
        composite(canvas, frame, backdrop.transform, shadow, backdrop.lift);
        Some(rect)
    }

    pub fn draw(
        &mut self,
        canvas: &mut PixmapMut,
        frame: &Pixmap,
        tf: Transform,
        cacheable: bool,
        shadow: Option<(&Pixmap, f32)>,
    ) {
        let lift = shadow.map_or(0., |(_, lift)| lift);
        if self.capture_backdrop && cacheable {
            let mut corners = [
                Point::from_xy(0., 0.),
                Point::from_xy(frame.width() as f32, 0.),
                Point::from_xy(0., frame.height() as f32),
                Point::from_xy(frame.width() as f32, frame.height() as f32),
            ];
            tf.map_points(&mut corners);
            let screen = IntRect::from_xywh(0, 0, canvas.width(), canvas.height()).unwrap();
            let area = tiny_skia::Rect::from_points(&corners)
                .and_then(|r| {
                    tiny_skia::Rect::from_ltrb(
                        r.left(),
                        r.top(),
                        r.right() + lift * 0.6,
                        r.bottom() + lift,
                    )
                })
                .and_then(|r| r.outset(2., 2.))
                .and_then(|r| r.round_out())
                .and_then(|r| r.intersect(&screen));
            self.backdrop = area.and_then(|bounds| {
                Some(Backdrop {
                    bounds,
                    pixels: canvas.as_ref().clone_rect(bounds)?,
                    transform: tf,
                    lift,
                })
            });
        }
        composite(canvas, frame, tf, shadow.map(|(mask, _)| mask), lift);
    }
}
