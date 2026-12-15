use super::*;
use rodio::{Decoder, Source};
use std::io::Cursor;
use tiny_skia::{Pixmap, Point};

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
    let lava = sprite.lava.as_mut().unwrap();
    assert!(lava.advance(now));
    assert!(!lava.advance(now));
    let moving = render(&mut sprite);
    let changed = |a: &Pixmap, b: &Pixmap| {
        a.data()
            .iter()
            .zip(b.data())
            .filter(|(x, y)| x.abs_diff(**y) > 18)
            .count()
    };
    assert!(changed(&before, &moving) > 600);
    let lava = sprite.lava.as_mut().unwrap();
    lava.tap(now, Point::from_xy(150., 110.));
    assert!(lava.advance(now));
    assert!(changed(&moving, &render(&mut sprite)) > 90);
}

#[test]
fn cached_lava_matches_a_full_redraw_at_the_screen_edge() {
    let hand = art::hands().iter().find(|h| h.id == "lava").unwrap();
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
        .lava
        .as_mut()
        .unwrap()
        .refresh(&mut cached.as_mut())
        .is_none());
    draw(&mut sprite, &mut cached);
    let lava = sprite.lava.as_mut().unwrap();
    lava.advance(Instant::now() + Duration::from_millis(660));
    let rect = lava.refresh(&mut cached.as_mut()).unwrap();
    assert!(rect.width() < 200 && rect.height() < 200);
    lava.invalidate();
    draw(&mut sprite, &mut full);
    assert_eq!(cached.data(), full.data());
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
