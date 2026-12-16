//! The four UI sounds of `ux.md` 1.7 (move, select, back, launch): short, quiet tones made at start,
//! so no sound files ship.

use std::f32::consts::TAU;

use crate::{Action, Display, SoundId};

/// A UI sound.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Sound {
    Move,
    Select,
    Back,
    Launch,
}

impl Sound {
    const ALL: [Sound; 4] = [Sound::Move, Sound::Select, Sound::Back, Sound::Launch];

    /// The sound of an action, if it has one.
    pub fn of(action: &Action) -> Option<Sound> {
        match action {
            Action::Up
            | Action::Down
            | Action::Left
            | Action::Right
            | Action::PreviousSection
            | Action::NextSection
            | Action::PageUp
            | Action::PageDown
            | Action::First
            | Action::Last
            | Action::Wheel(_) => Some(Sound::Move),
            Action::Accept | Action::Click => Some(Sound::Select),
            Action::Back => Some(Sound::Back),
            _ => None,
        }
    }

    /// A tone gliding from one pitch to another while it fades out, as a WAV file: 16-bit PCM, mono.
    fn wav(self) -> Vec<u8> {
        const RATE: u32 = 22_050;
        // From and to in Hz, milliseconds, volume.
        let (from, to, ms, volume) = match self {
            Sound::Move => (1320.0, 1320.0, 30, 0.10),
            Sound::Select => (880.0, 1320.0, 70, 0.16),
            Sound::Back => (660.0, 440.0, 70, 0.16),
            Sound::Launch => (330.0, 1320.0, 400, 0.18),
        };
        let count = RATE * ms / 1000;
        let mut data = Vec::with_capacity(count as usize * 2);
        let mut phase = 0.0f32;
        for n in 0..count {
            let t = n as f32 / count as f32;
            phase += TAU * (from + (to - from) * t) / RATE as f32;
            // A quick rise against clicks, then an exponential fade.
            let envelope = (n as f32 / 64.0).min(1.0) * (-4.0 * t).exp();
            let sample = (phase.sin() * envelope * volume * f32::from(i16::MAX)) as i16;
            data.extend_from_slice(&sample.to_le_bytes());
        }
        let mut wav = Vec::with_capacity(44 + data.len());
        wav.extend_from_slice(b"RIFF");
        wav.extend_from_slice(&(36 + data.len() as u32).to_le_bytes());
        wav.extend_from_slice(b"WAVEfmt ");
        wav.extend_from_slice(&16u32.to_le_bytes());
        // PCM, one channel, the rate, bytes per second, bytes per frame, bits per sample.
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&1u16.to_le_bytes());
        wav.extend_from_slice(&RATE.to_le_bytes());
        wav.extend_from_slice(&(RATE * 2).to_le_bytes());
        wav.extend_from_slice(&2u16.to_le_bytes());
        wav.extend_from_slice(&16u16.to_le_bytes());
        wav.extend_from_slice(b"data");
        wav.extend_from_slice(&(data.len() as u32).to_le_bytes());
        wav.extend_from_slice(&data);
        wav
    }
}

/// The UI sounds loaded into a display; the display keeps them across `release` and `acquire`.
pub struct Sounds {
    /// In the order of `Sound::ALL`; none where the display could not load one.
    ids: [Option<SoundId>; 4],
}

impl Sounds {
    pub fn new(display: &mut dyn Display) -> Sounds {
        Sounds {
            ids: Sound::ALL.map(|sound| match display.load_sound(&sound.wav()) {
                Ok(id) => Some(id),
                Err(error) => {
                    log::warn!("the UI sound {sound:?} cannot be loaded: {error}");
                    None
                }
            }),
        }
    }

    pub fn play(&self, display: &mut dyn Display, sound: Sound) {
        if let Some(id) = self.ids[sound as usize] {
            display.play(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::HeadlessDisplay;

    #[test]
    fn each_sound_is_a_short_wav_and_plays() {
        for sound in Sound::ALL {
            let wav = sound.wav();
            assert_eq!(&wav[..4], b"RIFF");
            assert_eq!(&wav[8..16], b"WAVEfmt ");
            let data = u32::from_le_bytes(wav[40..44].try_into().unwrap()) as usize;
            assert_eq!(wav.len(), 44 + data);
            assert!(data < 22_050, "{sound:?} lasts less than half a second");
        }
        let mut display = HeadlessDisplay::new(1280, 720);
        let probe = display.probe();
        let sounds = Sounds::new(&mut display);
        sounds.play(&mut display, Sound::Select);
        sounds.play(&mut display, Sound::Back);
        let played = probe.played();
        assert_eq!(played.len(), 2);
        assert_ne!(played[0], played[1]);
        assert_eq!(Sound::of(&Action::Down), Some(Sound::Move));
        assert_eq!(Sound::of(&Action::Point(1.0, 1.0)), None);
    }
}
