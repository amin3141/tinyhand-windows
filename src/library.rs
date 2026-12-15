use crate::art::{self, Hand, LASER};
use image::{imageops, GrayImage, ImageFormat, Rgba, RgbaImage};
use std::{
    borrow::Cow,
    fs,
    io::{self, Cursor},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
use tiny_skia::{Pixmap, Point};

pub struct Library {
    custom: Vec<Hand>,
    pub thumbs: Vec<Pixmap>,
}
impl Library {
    fn folder() -> io::Result<PathBuf> {
        Ok(PathBuf::from(
            std::env::var_os("LOCALAPPDATA")
                .ok_or_else(|| io::Error::other("Local app data is unavailable"))?,
        )
        .join("TinyHand Windows")
        .join("hands"))
    }
    pub fn load() -> Self {
        let mut thumbs: Vec<_> = art::hands().iter().map(|h| art::decode(&h.thumb)).collect();
        let mut laser = Pixmap::new(64, 64).unwrap();
        art::laser(&mut laser.as_mut(), Point::from_xy(32., 32.), 7.);
        thumbs.push(laser);
        let mut lib = Self {
            custom: vec![],
            thumbs,
        };
        if let Some(files) = Self::folder().ok().and_then(|p| fs::read_dir(p).ok()) {
            let mut paths: Vec<_> = files
                .flatten()
                .map(|e| e.path())
                .filter(|p| p.extension().is_some_and(|e| e == "png"))
                .collect();
            paths.sort();
            for p in paths {
                let stem = p.file_stem().unwrap_or_default().to_string_lossy();
                if let Ok(hand) = read_hand(&p, stem.split_once('_').map_or(&stem, |(_, s)| s)) {
                    lib.push(hand);
                }
            }
        }
        lib
    }
    fn push(&mut self, h: Hand) -> usize {
        self.thumbs.push(art::decode(&h.thumb));
        self.custom.push(h);
        self.thumbs.len() - 1
    }
    pub fn get(&self, i: usize) -> Option<&Hand> {
        art::hands()
            .get(i)
            .or_else(|| i.checked_sub(LASER + 1).and_then(|n| self.custom.get(n)))
    }
    pub fn title(&self, i: usize) -> &str {
        self.get(i).map_or("Laser dot", |h| h.title.as_ref())
    }
    pub fn import(&mut self, path: &Path) -> io::Result<usize> {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        let hand = read_hand(path, &name)?;
        let dir = Self::folder()?;
        fs::create_dir_all(&dir)?;
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_micros();
        let dest = dir.join(format!(
            "{stamp:020}_{}.png",
            name.chars().take(80).collect::<String>()
        ));
        let tmp = dest.with_extension("tmp");
        fs::copy(path, &tmp)?;
        fs::rename(&tmp, &dest)?;
        Ok(self.push(hand))
    }
}
fn png(img: RgbaImage) -> io::Result<Cow<'static, [u8]>> {
    let mut data = Cursor::new(Vec::new());
    img.write_to(&mut data, ImageFormat::Png)
        .map_err(io::Error::other)?;
    Ok(data.into_inner().into())
}
fn read_hand(path: &Path, name: &str) -> io::Result<Hand> {
    let reader = image::ImageReader::open(path)?.with_guessed_format()?;
    if reader.format() != Some(ImageFormat::Png) {
        return Err(io::Error::other("Choose a transparent PNG image."));
    }
    let (w, h) = reader.into_dimensions().map_err(io::Error::other)?;
    if w < 4 || h < 12 || w.max(h) > 4096 {
        return Err(io::Error::other(
            "Choose a PNG between 4 × 12 and 4096 × 4096 pixels.",
        ));
    }
    let mut img = image::open(path).map_err(io::Error::other)?.into_rgba8();
    if img.pixels().all(|p| p[3] > 128) {
        return Err(io::Error::other(
            "Use an image with a transparent background and the fingertip pointing up.",
        ));
    }
    if h.max(w) > 1024 {
        img = imageops::thumbnail(&img, w * 1024 / w.max(h), h * 1024 / w.max(h));
    }
    let (w, h) = img.dimensions();
    let mut rows = Vec::with_capacity(h as usize);
    for y in 0..h {
        let (mut left, mut right, mut n) = (w, 0, 0);
        for x in 0..w {
            if img.get_pixel(x, y)[3] > 128 {
                left = left.min(x);
                right = right.max(x);
                n += 1;
            }
        }
        rows.push((n, (left + right) as f32 / 2.));
    }
    let error = || io::Error::other("The PNG needs a visible hand pointing upward.");
    let top = rows.iter().position(|r| r.0 > 0).ok_or_else(error)?;
    let end = rows.iter().rposition(|r| r.0 > 0).unwrap();
    if end < top + 8 {
        return Err(error());
    }
    let max = rows[top..=end].iter().map(|r| r.0).max().unwrap() as f32;
    let fist = rows.iter().position(|r| r.0 as f32 > max * 0.6).unwrap();
    let wrist = (fist..end)
        .find(|&y| (rows[y].0 as f32) < max * 0.35 && end - y > (end - top) / 6)
        .unwrap_or(end);
    let start = top.saturating_sub(4);
    let body = imageops::crop_imm(&img, 0, start as u32, w, (wrist - start + 1) as u32).to_image();
    let bh = body.height();
    let pad = (bh as f32 * 0.39).ceil() as u32;
    let mut mask = GrayImage::new(w + 2 * pad, bh + 2 * pad);
    for (x, y, p) in body.enumerate_pixels() {
        mask.put_pixel(x + pad, y + pad, image::Luma([p[3]]));
    }
    let small = imageops::thumbnail(&mask, 192, 192);
    let blur = imageops::blur(
        &small,
        (bh as f32 * 0.13 * small.width() as f32 / mask.width() as f32).max(1.),
    );
    let shade = RgbaImage::from_fn(blur.width(), blur.height(), |x, y| {
        Rgba([0, 0, 0, blur.get_pixel(x, y)[0] / 4])
    });
    let (shaft, shaft_x, wrist_x) = if wrist < end {
        let y = (wrist + end) / 2;
        let rod = imageops::crop_imm(&img, 0, wrist as u32, w, (end - wrist + 1) as u32).to_image();
        (png(rod)?, rows[y].1, rows[y].1)
    } else {
        // Supply a shaded rod when the imported artwork contains only a hand.
        let width = (bh / 23).max(2);
        let shaft = RgbaImage::from_fn(width, 2, |x, _| {
            let t = x as f32 / width as f32;
            let v = (24. + 56. * (-(t - 0.32).powi(2) / 0.023).exp()) as u8;
            Rgba([v, v, v + 2, 255])
        });
        (
            png(shaft)?,
            width as f32 / 2.,
            rows[wrist.saturating_sub(2)].1,
        )
    };
    let thumb = imageops::thumbnail(
        &body,
        (96 * w / w.max(bh)).max(1),
        (96 * bh / w.max(bh)).max(1),
    );
    Ok(Hand {
        id: "custom",
        title: name.to_owned().into(),
        ink: 0x8754f2,
        body: png(body)?,
        shaft,
        shadow: png(shade)?,
        thumb: png(thumb)?,
        tip: Point::from_xy(rows[(top + 2).min(end)].1, (top - start) as f32),
        wrist_x,
        shaft_x,
        pad: pad as f32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_png_import_produces_renderable_hand_and_rod() {
        let input = Path::new(env!("CARGO_MANIFEST_DIR")).join("assets/glove/hand.png");
        let hand = read_hand(&input, "Demo glove").unwrap();
        assert_eq!(hand.title, "Demo glove");
        let mut sprite = art::Sprite::load(&hand);
        let mut scene = Pixmap::new(640, 480).unwrap();
        sprite.draw(
            &mut scene.as_mut(),
            &hand,
            Point::from_xy(220., 110.),
            411.,
            0.,
            0.13,
        );
        assert!((0..640).any(|x| scene.pixel(x, 479).unwrap().alpha() > 160));
        assert!(art::decode(&hand.thumb).height() <= 96);
    }
}
