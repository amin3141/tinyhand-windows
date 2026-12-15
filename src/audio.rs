use crate::settings::SOUNDS;
use rodio::{buffer::SamplesBuffer, Decoder, OutputStream, Source};
use std::{
    io::Cursor,
    sync::mpsc::{sync_channel, SyncSender},
    time::Duration,
};

pub struct Audio(SyncSender<Option<usize>>);
impl Audio {
    pub fn new() -> Self {
        let (tx, rx) = sync_channel::<Option<usize>>(8);
        std::thread::spawn(move || {
            let sounds: Vec<_> = SOUNDS
                .iter()
                .map(|(_, bytes)| {
                    let wav = Decoder::new(Cursor::new(*bytes)).expect("bundled WAV");
                    SamplesBuffer::new(
                        wav.channels(),
                        wav.sample_rate(),
                        wav.convert_samples::<f32>().collect::<Vec<_>>(),
                    )
                })
                .collect();
            let mut device = None;
            loop {
                let i = match rx.recv_timeout(Duration::from_secs(10)) {
                    Ok(i) => i,
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                        device = None;
                        continue;
                    }
                    Err(_) => break,
                };
                if device.is_none() {
                    device = OutputStream::try_default().ok();
                }
                if let (Some(i), Some((_, output))) = (i, &device) {
                    if output.play_raw(sounds[i].clone()).is_err() {
                        device = None;
                    }
                }
            }
        });
        Self(tx)
    }
    pub fn warm(&self) {
        let _ = self.0.try_send(None);
    }
    pub fn tap(&self, index: usize) {
        let _ = self.0.try_send(Some(index));
    }
}
