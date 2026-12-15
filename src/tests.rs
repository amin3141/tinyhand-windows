use super::*;
use rodio::{Decoder, Source};
use std::io::Cursor;
use tiny_skia::{Pixmap, Point};

#[test]
fn water_trail_settles_and_fades() {
    let now = Instant::now();
    let mut mark = Mark::water(Point::from_xy(54., 75.), now);
    let mut img = Pixmap::new(360, 150).unwrap();
    mark.draw(&mut img.as_mut(), now + Duration::from_millis(120));
    assert!(img.data().iter().any(|&v| v > 60));
    mark.extend(Point::from_xy(260., 68.));
    mark.ended = Some(now + Duration::from_millis(500));
    mark.arrow = true;
    let settled = now + Duration::from_secs(2);
    assert!(mark.animating(now + Duration::from_secs(1)));
    assert!(!mark.animating(settled));
    img.fill(tiny_skia::Color::TRANSPARENT);
    mark.draw(&mut img.as_mut(), settled);
    assert!(img.pixel(260, 68).unwrap().alpha() > 120);
    // No droplets or extra rings around a settled stroke.
    for y in 0..img.height() {
        for x in 60..225 {
            let center = 75. - (x as f32 - 54.) * 7. / 206.;
            if (y as f32 - center).abs() > 3.5 {
                assert_eq!(img.pixel(x, y).unwrap().alpha(), 0);
            }
        }
    }
    assert!(img
        .data()
        .chunks_exact(4)
        .all(|p| p[..3].iter().all(|v| *v <= p[3])));
    img.fill(tiny_skia::Color::TRANSPARENT);
    mark.draw(&mut img.as_mut(), now + Duration::from_secs(5));
    assert!(img.data().iter().all(|&v| v == 0));
}

impl crate::water::Background for Pixmap {
    fn size(&self) -> (u32, u32) {
        (self.width(), self.height())
    }
    fn read(&mut self, area: tiny_skia::IntRect, pixels: &mut [u8]) -> bool {
        pixels.copy_from_slice(self.as_ref().clone_rect(area).unwrap().data());
        true
    }
}

// A synthetic desktop gives visible contours to refract without ever saving a user's screen.
fn sample_slide() -> Pixmap {
    let mut slide = Pixmap::new(960, 720).unwrap();
    for (i, px) in slide.data_mut().chunks_exact_mut(4).enumerate() {
        let x = (i % 960) as f32;
        let y = (i / 960) as f32;
        let f = (x / 960. + y / 720. * 0.45).min(1.);
        let mut rgb = [23. + f * 58., 33. + f * 29., 55. + f * 30.];
        let ridge = 318. + 66. * (x * 0.0078).sin();
        let circle = ((x - 635.).powi(2) + (y - 265.).powi(2)).sqrt();
        if circle < 135. {
            rgb = [248., 186. - (y - 125.) * 0.21, 117.];
        }
        if y > ridge {
            rgb = [39., 87. - f * 20., 98. - f * 18.];
        }
        let line = (y - ridge + 15. * (x * 0.015 + y * 0.003).cos()).rem_euclid(25.);
        if y > ridge + 15. && line < 2.5 {
            rgb = [154., 185., 177.];
        }
        if y < ridge && circle > 135. && (x % 64. < 1.6 || y % 64. < 1.6) {
            rgb = [93., 101., 124.];
        }
        px.copy_from_slice(&[rgb[2] as u8, rgb[1] as u8, rgb[0] as u8, 255]);
    }
    slide
}

#[test]
#[ignore = "requires Direct3D 11 hardware"]
fn water_drawing_preview() {
    let hand = art::hands().iter().find(|h| h.id == "water").unwrap();
    let mut sprite = Sprite::load(hand);
    assert!(sprite.animation.is_some());
    let start = Instant::now();
    let dir = std::env::var_os("WATER_FRAMES");
    let mut mark = None;
    let mut img = Pixmap::new(960, 720).unwrap();
    let mut slide = sample_slide();
    let mut grip = 490.;
    for i in 0..270 {
        let now = start + Duration::from_secs_f32((i + 1) as f32 / 30.);
        let smooth = |t: f32| {
            let f = t.clamp(0., 1.);
            f * f * (3. - 2. * f)
        };
        let f = i as f32;
        let reach = smooth((f - 24.) / 28.);
        let travel = smooth((f - 58.) / 88.);
        // A brisk reversal and hard stop, followed by time for the swell
        // to cross the palm and settle while the pointer stays still.
        let retreat = smooth((f - 154.) / 8.);
        let flick = smooth((f - 170.) / 4.) - smooth((f - 174.) / 5.);
        let tip = Point::from_xy(
            357. - 221. * reach + 553. * travel - 314. * retreat - 236. * flick,
            152. + 75. * reach - 60. * (travel * 7.).sin() + 90. * retreat,
        );
        grip += (tip.x + 237. - grip) * 0.17;
        if i == 52 {
            sprite.animation.as_mut().unwrap().tap(now, tip);
            mark = Some(Mark::water(tip, now));
        }
        if let Some(stroke) = &mut mark {
            if i <= 147 {
                stroke.extend(tip);
            }
            if i == 147 {
                stroke.ended = Some(now);
                sprite.animation.as_mut().unwrap().release(now);
            }
        }
        let press = if i < 52 {
            0.
        } else {
            0.82f32.powi((i - 147).max(0) * 2)
        };
        let pose = sprite.placement(720., hand, tip, grip, press, 0.51);
        sprite.advance(now, 0., true, &pose, Some(&mut slide));
        img.fill(tiny_skia::Color::TRANSPARENT);
        if let Some(stroke) = &mark {
            stroke.draw(&mut img.as_mut(), now);
        }
        sprite.draw_placed(&mut img.as_mut(), hand, pose);
        assert!(
            (0..6).any(|dy| img.pixel(tip.x as u32, tip.y as u32 + dy).unwrap().alpha() > 155),
            "missed tip on frame {i}"
        );
        if let Some(dir) = &dir {
            let mut view = slide.clone();
            art::blit(&mut view.as_mut(), &img, tiny_skia::Transform::identity());
            for px in view.data_mut().chunks_exact_mut(4) {
                px.swap(0, 2);
            }
            view.save_png(std::path::PathBuf::from(dir).join(format!("water-{i:03}.png")))
                .unwrap();
        }
    }
    compare_cached_redraw("water");
}

#[test]
#[ignore = "requires Direct3D 11 hardware"]
fn water_tip_at_all_sizes() {
    let hand = art::hands().iter().find(|h| h.id == "water").unwrap();
    let mut sprite = Sprite::load(hand);
    let start = Instant::now();
    let mut img = Pixmap::new(680, 1080).unwrap();
    for (i, size) in SIZES.iter().enumerate() {
        let tip = Point::from_xy(104. + 185. * i as f32, 208.);
        let now = start + Duration::from_millis(100 * i as u64 + 35);
        let pose = sprite.placement(1080., hand, tip, tip.x + 415., 0., *size);
        assert!(sprite.advance(now, 0., true, &pose, None));
        sprite.draw_placed(&mut img.as_mut(), hand, pose);
        assert!((0..5).any(|dy| img.pixel(tip.x as u32, tip.y as u32 + dy).unwrap().alpha() > 175));
    }
    if let Some(dir) = std::env::var_os("WATER_FRAMES") {
        for px in img.data_mut().chunks_exact_mut(4) {
            px.swap(0, 2);
        }
        img.save_png(std::path::PathBuf::from(dir).join("sizes.png"))
            .unwrap();
    }
}

#[test]
fn lava_moves_at_rest_and_responds_immediately_to_a_tap() {
    let hand = art::hands().iter().find(|h| h.id == "lava").unwrap();
    let mut sprite = Sprite::load(hand);
    let render = |sprite: &mut Sprite| {
        let mut img = Pixmap::new(420, 540).unwrap();
        sprite.draw(
            &mut img.as_mut(),
            hand,
            Point::from_xy(150., 110.),
            355.,
            0.,
            0.26,
        );
        assert!(img
            .data()
            .chunks_exact(4)
            .all(|p| p[..3].iter().all(|v| *v <= p[3])));
        img
    };
    let start = Instant::now();
    let before = render(&mut sprite);
    let now = start + Duration::from_millis(700);
    let lava = sprite.animation.as_mut().unwrap();
    assert!(lava.advance(now, 0., [0., 1.], None).unwrap());
    assert!(!lava.advance(now, 0., [0., 1.], None).unwrap());
    let moving = render(&mut sprite);
    let changed = |a: &Pixmap, b: &Pixmap| {
        a.data()
            .iter()
            .zip(b.data())
            .filter(|(x, y)| x.abs_diff(**y) > 18)
            .count()
    };
    assert!(changed(&before, &moving) > 600);
    let lava = sprite.animation.as_mut().unwrap();
    lava.tap(now, Point::from_xy(150., 110.));
    assert!(lava.advance(now, 0., [0., 1.], None).unwrap());
    assert!(changed(&moving, &render(&mut sprite)) > 90);
}

#[test]
fn cached_lava_matches_a_full_redraw_at_the_screen_edge() {
    compare_cached_redraw("lava");
}

#[test]
#[ignore = "requires Direct3D 11 hardware"]
fn cached_monster_and_shadow_match_full_redraw() {
    compare_cached_redraw("monster");
}

#[test]
#[ignore = "requires Direct3D 11 hardware"]
fn monster_tap_at_presentation_size() {
    let hand = art::hands().iter().find(|h| h.id == "monster").unwrap();
    let mut sprite = Sprite::load(hand);
    assert!(sprite.animation.is_some());
    let start = Instant::now();
    let tip = Point::from_xy(210., 245.);
    let mut img = Pixmap::new(600, 1080).unwrap();
    for ms in [0, 120, 500, 5000, 5300] {
        let now = start + Duration::from_millis(ms);
        if ms == 0 {
            sprite.animation.as_mut().unwrap().tap(now, tip);
        }
        if ms == 5000 {
            sprite.animation.as_mut().unwrap().release(now);
        }
        let pose = sprite.placement(
            1080.,
            hand,
            tip,
            540.,
            if ms <= 5000 { 1. } else { 0. },
            SIZES[2],
        );
        sprite.advance(now, 0., true, &pose, None);
        img.fill(tiny_skia::Color::TRANSPARENT);
        sprite.draw_placed(&mut img.as_mut(), hand, pose);
        assert!(img
            .data()
            .chunks_exact(4)
            .all(|p| p[..3].iter().all(|v| *v <= p[3])));
        assert!((243..250).any(|y| (206..215).any(|x| img.pixel(x, y).unwrap().alpha() > 145)));
        if let Some(dir) = std::env::var_os("MONSTER_FRAMES") {
            for px in img.data_mut().chunks_exact_mut(4) {
                px.swap(0, 2);
            }
            img.save_png(std::path::PathBuf::from(dir).join(format!("pointer-{ms}.png")))
                .unwrap();
        }
    }
}

#[test]
#[ignore = "requires Direct3D 11 hardware"]
fn monster_steam_rises_at_opposite_tilts() {
    let hand = art::hands().iter().find(|h| h.id == "monster").unwrap();
    let mut sprite = Sprite::load(hand);
    let mut img = Pixmap::new(800, 680).unwrap();
    let start = Instant::now();
    let dir = std::env::var_os("MONSTER_TILT_FRAMES");
    let count: i32 = 240;
    let mut stroke = None;
    for i in 0..count {
        let now = start + Duration::from_secs_f32((i + 1) as f32 / 30.);
        let angle = 0.88 * (std::f32::consts::PI * i as f32 / (count - 1) as f32).cos();
        let tip = Point::from_xy(370. + 174. * angle.sin(), 370. - 180. * angle.cos());
        let grip = tip.x - (680. * 1.12 - tip.y) * angle.tan();
        if i == 36 {
            sprite.animation.as_mut().unwrap().tap(now, tip);
            stroke = Some(Mark::new(tip, hand.ink));
        }
        if let Some(mark) = &mut stroke {
            if i <= 196 {
                mark.extend(tip);
            }
            if i == 196 {
                mark.ended = Some(now);
            }
        }
        if i == 196 {
            sprite.animation.as_mut().unwrap().release(now);
        }
        let press = if i < 36 {
            0.
        } else {
            0.82f32.powi(2 * (i - 196).max(0))
        };
        let pose = sprite.placement(680., hand, tip, grip, press, 0.57);
        assert!(sprite.advance(now, 0., true, &pose, None));
        img.fill(tiny_skia::Color::TRANSPARENT);
        if let Some(mark) = &stroke {
            mark.draw(&mut img.as_mut(), now);
        }
        sprite.draw_placed(&mut img.as_mut(), hand, pose);
        if (36..=196).contains(&i) {
            let end = stroke.as_ref().unwrap().tip();
            let (x, y) = (end.x.round() as u32, end.y.round() as u32);
            let amber = (x - 3..=x + 3).any(|u| {
                (y - 3..=y + 3).any(|v| {
                    let pixel = img.pixel(u, v).unwrap();
                    pixel.blue() > 180 && pixel.green() < 230 && pixel.red() < 145
                })
            });
            assert!(amber, "no visible nail at ink endpoint in frame {i}");
        }
        if i == 0 || i == count - 1 {
            // Above the palm, vapor has low alpha and a green tint. Exclude
            // the dark shadow, solid fingers and opaque edges.
            let vapor = |a: u32, b: u32| {
                (a..b)
                    .map(|y| {
                        (150..650)
                            .filter(|&x| {
                                let p = img.pixel(x, y).unwrap();
                                (12..120).contains(&p.alpha())
                                    && p.green() > p.blue()
                                    && p.blue() > p.red()
                            })
                            .count()
                    })
                    .sum::<usize>()
            };
            let above = vapor(30, 245);
            let below = vapor(485, 680);
            assert!(
                above > 1000 && above > below * 3,
                "tilt {angle}: {above} above, {below} below"
            );
        }
        if let Some(dir) = &dir {
            for px in img.data_mut().chunks_exact_mut(4) {
                px.swap(0, 2);
            }
            img.save_png(std::path::PathBuf::from(dir).join(format!("tilt-{i:03}.png")))
                .unwrap();
        }
    }
}

// Optional interactive integration check. A second, opaque test window
// provides all pixels. No images from a live display are exported.
#[test]
#[ignore = "requires an interactive Windows desktop and Direct3D 11"]
fn water_live_compositor() {
    if std::env::var_os("TINYHAND_LIVE_CHECK").is_none() {
        return;
    }
    use crate::water::Background;
    use windows_sys::Win32::{
        Foundation::RECT,
        UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE},
    };
    let hand = art::hands().iter().find(|h| h.id == "water").unwrap();
    let mut sprite = Sprite::load(hand);
    let mut slide = sample_slide();
    let area = tiny_skia::IntRect::from_xywh(0, 0, 320, 320).unwrap();
    let mut pixels = vec![0u8; 320 * 320 * 4];
    slide.read(
        tiny_skia::IntRect::from_xywh(410, 180, 320, 320).unwrap(),
        &mut pixels,
    );
    let rect = RECT {
        left: 90,
        top: 90,
        right: 410,
        bottom: 410,
    };
    unsafe {
        crate::native::classes().unwrap();
        let mut base = crate::native::Screen::new(rect).unwrap();
        let mut overlay = crate::native::Screen::new(rect).unwrap();
        base.canvas().data_mut().copy_from_slice(&pixels);
        base.present(None).unwrap();
        ShowWindow(base.hwnd, SW_SHOWNOACTIVATE);
        std::thread::sleep(Duration::from_millis(120));
        let mut recovered = vec![0; pixels.len()];
        let mut errors = 0u64;
        let mut samples = 0u64;
        let mut lost = 0u64;
        let mut worst = 0.;
        let mut read = Duration::ZERO;
        let mut ready = 0;
        for k in 0..42 {
            let now = Instant::now();
            let tip = Point::from_xy(75. + (k as f32 * 0.21).sin() * 42., 33.);
            let pose = sprite.placement(320., hand, tip, tip.x + 97., 0., 0.65);
            assert!(sprite.advance(now, 0., true, &pose, Some(&mut overlay)));
            let mut canvas = overlay.canvas();
            canvas.fill(art::color(0, 1));
            sprite.draw_placed(&mut canvas, hand, pose);
            overlay.present(None).unwrap();
            if k == 0 {
                ShowWindow(overlay.hwnd, SW_SHOWNOACTIVATE);
            }
            std::thread::sleep(Duration::from_millis(if k == 0 { 100 } else { 16 }));
            let clock = Instant::now();
            if !overlay.read(area, &mut recovered) {
                continue;
            }
            ready += 1;
            read += clock.elapsed();
            let canvas = overlay.canvas();
            let mut err = 0;
            let mut n = 0;
            for ((bg, px), fg) in pixels
                .chunks_exact(4)
                .zip(recovered.chunks_exact(4))
                .zip(canvas.as_ref().data().chunks_exact(4))
            {
                if !(75..216).contains(&fg[3]) {
                    continue;
                }
                samples += 1;
                if px[3] == 0 {
                    lost += 1;
                    continue;
                }
                n += 3;
                for i in 0..3 {
                    err += px[i].abs_diff(bg[i]) as u64;
                }
            }
            worst = f64::max(worst, err as f64 / n as f64);
            errors += err;
        }
        let mae = errors as f64 / (3 * (samples - lost)) as f64;
        println!("Live desktop: {samples} samples, {lost} unavailable, average error {mae:.2}/255, worst frame {worst:.2}, read {:?}",read/ready);
        println!("ready {ready}/42");
        assert!(samples > 150000 && lost * 10 < samples && mae < 6.);
    }
}

fn compare_cached_redraw(id: &str) {
    let hand = art::hands().iter().find(|h| h.id == id).unwrap();
    let mut sprite = Sprite::load(hand);
    let mut cached = Pixmap::new(640, 480).unwrap();
    let mut full = cached.clone();
    let draw = |sprite: &mut Sprite, img: &mut Pixmap| {
        img.fill(art::color(0, 1));
        sprite.draw(
            &mut img.as_mut(),
            hand,
            Point::from_xy(612., 4.),
            410.,
            0.,
            0.18,
        );
    };
    assert!(sprite
        .animation
        .as_mut()
        .unwrap()
        .refresh(&mut cached.as_mut())
        .is_none());
    draw(&mut sprite, &mut cached);
    let animation = sprite.animation.as_mut().unwrap();
    animation
        .advance(
            Instant::now() + Duration::from_millis(660),
            0.,
            [0., 1.],
            None,
        )
        .unwrap();
    let rect = animation.refresh(&mut cached.as_mut()).unwrap();
    assert!(rect.width() < 200 && rect.height() < 200);
    animation.invalidate();
    draw(&mut sprite, &mut full);
    assert!(
        cached.data() == full.data(),
        "cached {id} differs from full redraw"
    );
}

#[test]
fn every_hand_reaches_the_target_and_the_rod_reaches_the_edge() {
    let mut canvas = Pixmap::new(960, 540).unwrap();
    for h in art::hands() {
        let mut sprite = Sprite::load(h);
        for tip in [
            Point::from_xy(430., 160.),
            Point::from_xy(40., 450.),
            Point::from_xy(900., 40.),
        ] {
            canvas.fill(tiny_skia::Color::TRANSPARENT);
            sprite.draw(
                &mut canvas.as_mut(),
                h,
                tip,
                (tip.x + 288.).min(1008.),
                0.,
                0.13,
            );
            let visible = (tip.y as u32..tip.y as u32 + 7).any(|y| {
                (tip.x as u32 - 5..tip.x as u32 + 6)
                    .any(|x| canvas.pixel(x, y).unwrap().alpha() > 170)
            });
            assert!(visible, "{} missed {:?}", h.title, tip);
            let reaches_edge = (0..960).any(|x| canvas.pixel(x, 539).unwrap().alpha() > 170)
                || (0..540).any(|y| canvas.pixel(959, y).unwrap().alpha() > 170);
            assert!(reaches_edge, "{} disconnected shaft at {:?}", h.title, tip);
        }
    }
}
#[test]
fn all_taps_decode_with_signal() {
    for (name, bytes) in settings::SOUNDS {
        let wav = Decoder::new(Cursor::new(*bytes)).unwrap();
        assert!(wav.sample_rate() >= 22050);
        assert!(
            wav.convert_samples::<f32>().any(|s| s.abs() > 0.01),
            "{name}"
        );
    }
}
#[test]
fn ink_releases_and_fades() {
    let now = Instant::now();
    let mut mark = Mark::new(Point::from_xy(8., 8.), 0xff0000);
    mark.extend(Point::from_xy(80., 70.));
    mark.arrow = true;
    mark.ended = Some(now);
    let mut p = Pixmap::new(100, 100).unwrap();
    mark.draw(&mut p.as_mut(), now);
    assert!(p.pixel(40, 36).unwrap().alpha() > 150);
    assert!((mark.alpha(now + Duration::from_millis(3300)) - 0.5).abs() < 0.01);
    assert_eq!(mark.alpha(now + Duration::from_secs(4)), 0.);
}
#[test]
#[ignore = "requires a Windows audio endpoint"]
fn output_device_renders_a_tap() {
    let (_stream, handle) = rodio::OutputStream::try_default().unwrap();
    let sink = rodio::Sink::try_new(&handle).unwrap();
    let wav = Decoder::new(Cursor::new(settings::SOUNDS[0].1)).unwrap();
    sink.set_volume(0.1);
    sink.append(wav);
    sink.sleep_until_end();
}
#[test]
#[ignore = "exports the README preview layer to TINYHAND_PREVIEW"]
fn preview() {
    let mut img = Pixmap::new(1200, 675).unwrap();
    let h = &art::hands()[0];
    let tip = Point::from_xy(685., 302.);
    let mut mark = Mark::new(Point::from_xy(395., 366.), h.ink);
    for i in 0..95 {
        let f = i as f32 / 94.;
        mark.extend(Point::from_xy(
            395. + f * 247.,
            366. - 4. * (f * std::f32::consts::PI).sin() + 2. * f,
        ));
    }
    mark.draw(&mut img.as_mut(), Instant::now());
    Sprite::load(h).draw(&mut img.as_mut(), h, tip, 1010., 0., 0.13);
    let lib = Library::load();
    dock::Dock::new(1200., 675., 1.).draw(
        &mut img.as_mut(),
        &lib.thumbs,
        &[0, 1, 2, 3, 4],
        0,
        true,
        None,
    );
    for px in img.data_mut().chunks_exact_mut(4) {
        px.swap(0, 2);
    }
    img.save_png(std::env::var_os("TINYHAND_PREVIEW").unwrap())
        .unwrap();
}
