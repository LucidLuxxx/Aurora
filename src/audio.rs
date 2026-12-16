use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player};
use std::fs::File;
use std::io::BufReader;
use std::path::Path;
use std::time::Duration;

pub struct AudioEngine {
    sink: Option<MixerDeviceSink>,
    player: Option<Player>,
    pub volume: f32,
    pub error: Option<String>,
}

impl AudioEngine {
    pub fn new(volume: f32) -> Self {
        let (sink, error) = match DeviceSinkBuilder::open_default_sink() {
            Ok(mut s) => {
                s.log_on_drop(false);
                (Some(s), None)
            }
            Err(e) => (None, Some(format!("No audio device: {e}"))),
        };
        Self { sink, player: None, volume, error }
    }

    pub fn load(&mut self, path: &Path) -> Result<(), String> {
        let sink = self.sink.as_ref().ok_or_else(|| "No audio device".to_string())?;
        let file = File::open(path).map_err(|e| e.to_string())?;
        let src = Decoder::new(BufReader::new(file)).map_err(|e| e.to_string())?;
        let player = Player::connect_new(sink.mixer());
        player.set_volume(self.volume);
        player.append(src);
        self.player = Some(player); // old player dropped -> stops
        Ok(())
    }

    pub fn stop(&mut self) {
        self.player = None;
    }

    pub fn has_track(&self) -> bool {
        self.player.is_some()
    }

    pub fn is_paused(&self) -> bool {
        self.player.as_ref().map(|p| p.is_paused()).unwrap_or(true)
    }

    pub fn toggle(&self) {
        if let Some(p) = &self.player {
            if p.is_paused() { p.play() } else { p.pause() }
        }
    }

    pub fn finished(&self) -> bool {
        self.player.as_ref().map(|p| p.empty()).unwrap_or(false)
    }

    pub fn position(&self) -> f32 {
        self.player.as_ref().map(|p| p.get_pos().as_secs_f32()).unwrap_or(0.0)
    }

    pub fn seek(&self, secs: f32) {
        if let Some(p) = &self.player {
            let _ = p.try_seek(Duration::from_secs_f32(secs.max(0.0)));
        }
    }

    pub fn set_volume(&mut self, v: f32) {
        self.volume = v.clamp(0.0, 1.0);
        if let Some(p) = &self.player {
            p.set_volume(self.volume);
        }
    }
}
