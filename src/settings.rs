use std::{fs, path::PathBuf};

macro_rules! sounds {
    ($($id:literal),*) => { &[$(($id, include_bytes!(concat!("../assets/sounds/tap_",$id,".wav")) as &'static [u8])),*] };
}
pub const SOUNDS: &[(&str, &[u8])] = sounds!(
    "thock",
    "click",
    "tock",
    "clack",
    "typewriter",
    "snap",
    "wood",
    "pop",
    "boop",
    "blip",
    "coin",
    "pew",
    "squeak",
    "quack",
    "chirp"
);
pub const SIZES: [f32; 3] = [0.09, 0.13, 0.18];
pub struct Settings {
    pub style: usize,
    pub sound: usize,
    pub audible: bool,
    pub size: usize,
    pub pins: [usize; 5],
}
impl Default for Settings {
    fn default() -> Self {
        Self {
            style: 0,
            sound: 0,
            audible: true,
            size: 1,
            pins: [0, 1, 2, 3, 4],
        }
    }
}
impl Settings {
    fn path() -> Option<PathBuf> {
        Some(
            PathBuf::from(std::env::var_os("LOCALAPPDATA")?)
                .join("TinyHand Windows")
                .join("settings.txt"),
        )
    }
    pub fn load() -> Self {
        let mut s = Self::default();
        if let Some(data) = Self::path().and_then(|p| fs::read_to_string(p).ok()) {
            for entry in data.lines() {
                let Some((key, num)) = entry.split_once('=') else {
                    continue;
                };
                if key == "pins" {
                    if let Ok(v) = num
                        .split(',')
                        .map(str::parse)
                        .collect::<Result<Vec<usize>, _>>()
                    {
                        if let Ok(a) = v.try_into() {
                            s.pins = a;
                        }
                    }
                    continue;
                }
                let Ok(n) = num.parse::<usize>() else {
                    continue;
                };
                match key {
                    "style" => s.style = n,
                    "sound" if n < SOUNDS.len() => s.sound = n,
                    "size" if n < SIZES.len() => s.size = n,
                    "audible" => s.audible = n != 0,
                    _ => (),
                }
            }
        }
        s
    }
    pub fn save(&self) {
        if let Some(path) = Self::path() {
            if fs::create_dir_all(path.parent().unwrap()).is_ok() {
                let pins = self.pins.map(|i| i.to_string()).join(",");
                let temporary = path.with_extension("tmp");
                if fs::write(
                    &temporary,
                    format!(
                        "style={}\nsound={}\nsize={}\naudible={}\npins={}\n",
                        self.style, self.sound, self.size, self.audible as u8, pins
                    ),
                )
                .is_ok()
                {
                    let _ = fs::rename(temporary, path);
                }
            }
        }
    }
}
