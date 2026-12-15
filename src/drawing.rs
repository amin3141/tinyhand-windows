use crate::art::{color, line};
use crate::water::wake::Wake;
use std::time::Instant;
use tiny_skia::*;

pub struct Mark {
    points: Vec<Point>,
    ink: u32,
    wake: Option<Wake>,
    pub arrow: bool,
    pub ended: Option<Instant>,
}
impl Mark {
    pub fn new(at: Point, ink: u32) -> Self {
        Self {
            points: vec![at],
            ink,
            wake: None,
            arrow: false,
            ended: None,
        }
    }
    pub fn water(at: Point, now: Instant) -> Self {
        Self {
            wake: Some(Wake::new(now)),
            ..Self::new(at, 0x1597e5)
        }
    }
    pub fn animating(&self, now: Instant) -> bool {
        self.wake
            .as_ref()
            .is_some_and(|w| w.active(now, self.ended))
    }
    pub fn extend(&mut self, pt: Point) {
        if self.tip() != pt {
            self.points.push(pt);
        }
    }
    pub fn tip(&self) -> Point {
        *self.points.last().unwrap()
    }
    pub fn alpha(&self, now: Instant) -> f32 {
        self.ended.map_or(1., |t| {
            ((3.6 - now.duration_since(t).as_secs_f32()) / 0.6).clamp(0., 1.)
        })
    }
    pub fn draw(&self, canvas: &mut PixmapMut, now: Instant) {
        let width = (canvas.height() as f32 * 0.0055).max(3.);
        let alpha = self.alpha(now);
        if self.points.len() == 1 {
            if let Some(wake) = &self.wake {
                wake.ripple(canvas, self.points[0], width, now);
            }
            return;
        }
        let start = self.points[0];
        let mut b = PathBuilder::new();
        b.move_to(start.x, start.y);
        for pair in self.points.windows(2) {
            let (a, z) = (pair[0], pair[1]);
            b.quad_to(a.x, a.y, (a.x + z.x) * 0.5, (a.y + z.y) * 0.5);
        }
        let end = self.tip();
        b.line_to(end.x, end.y);
        if self.arrow {
            let len = (width * 3.2).max(14.);
            let back = self
                .points
                .iter()
                .rev()
                .find(|v| v.distance(end) > len * 1.2)
                .unwrap_or(&start);
            let angle = (back.y - end.y).atan2(back.x - end.x);
            for a in [angle - 0.45, angle + 0.45] {
                b.move_to(end.x, end.y);
                let l = len.min(end.distance(*back) * 0.8);
                b.line_to(end.x + l * a.cos(), end.y + l * a.sin());
            }
        }
        if let Some(path) = b.finish() {
            if let Some(wake) = &self.wake {
                wake.ribbon(canvas, &path, width, alpha, now, self.ended);
                return;
            }
            line(
                canvas,
                &path,
                color(0, (38. * alpha) as u8),
                width + 1.5,
                Transform::from_translate(0., 1.5),
            );
            line(
                canvas,
                &path,
                color(self.ink, (255. * alpha) as u8),
                width,
                Transform::identity(),
            );
        }
    }
}
