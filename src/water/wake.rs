//! A single contact ripple and a translucent stroke. Keep reflections
//! inside the line so small annotations and arrowheads stay legible.
use crate::art::{color, line};
use std::time::Instant;
use tiny_skia::{
    GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path, PathBuilder, PixmapMut, Point,
    SpreadMode, Stroke, Transform,
};

pub struct Wake {
    start: Instant,
}
const RIPPLE: f32 = 0.5;
fn age(t: Instant, now: Instant) -> f32 {
    now.saturating_duration_since(t).as_secs_f32()
}
impl Wake {
    pub fn new(start: Instant) -> Self {
        Self { start }
    }
    pub fn active(&self, now: Instant, end: Option<Instant>) -> bool {
        age(self.start, now) < RIPPLE || end.is_some_and(|t| age(t, now) < 0.6)
    }
    pub fn ripple(&self, canvas: &mut PixmapMut, at: Point, w: f32, now: Instant) {
        let f = age(self.start, now) / RIPPLE;
        if f >= 1. {
            return;
        }
        let radius = w * (0.6 + 4.6 * f * (2. - f));
        let a = (1. - f).powi(2);
        if let Some(ring) = PathBuilder::from_circle(at.x, at.y, radius) {
            line(
                canvas,
                &ring,
                color(0x2188b9, (114. * a) as u8),
                w * 0.48,
                Transform::identity(),
            );
            line(
                canvas,
                &ring,
                color(0xa4e3ef, (134. * a) as u8),
                w * 0.28,
                Transform::from_translate(0., -0.16 * w),
            );
        }
    }

    pub fn ribbon(
        &self,
        canvas: &mut PixmapMut,
        path: &Path,
        w: f32,
        opacity: f32,
        now: Instant,
        end: Option<Instant>,
    ) {
        let remaining = end.map_or(1., |t| (1. - age(t, now) / 0.6).max(0.).powi(2));
        let shift = remaining * w * 4.;
        let origin = path.bounds().left() + shift;
        let stop = |t, hex| GradientStop::new(t, color(hex, (212. * opacity) as u8));
        let Some(shader) = LinearGradient::new(
            Point::from_xy(origin, 0.),
            Point::from_xy(origin + 24. * w, 13. * w),
            vec![
                stop(0., 0x0874ae),
                stop(0.29, 0x159ec6),
                stop(0.46, 0x1186bc),
                stop(0.73, 0x29bbd3),
                stop(1., 0x1289be),
            ],
            SpreadMode::Reflect,
            Transform::identity(),
        ) else {
            return;
        };
        let brush = Paint {
            shader,
            ..Default::default()
        };
        let stroke = Stroke {
            width: w * 1.08,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Default::default()
        };
        line(
            canvas,
            path,
            color(0x044272, (80. * opacity) as u8),
            w * 1.2,
            Transform::from_translate(0., 0.08 * w),
        );
        canvas.stroke_path(path, &brush, &stroke, Transform::identity(), None);
        line(
            canvas,
            path,
            color(0xa7edfa, ((53. + 22. * remaining) * opacity) as u8),
            w * 0.36,
            Transform::from_translate(-0.06 * w, -0.15 * w),
        );
    }
}
