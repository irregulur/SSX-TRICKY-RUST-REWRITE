//! A placed sound's stereo pan (row X6h5). Bevy's `AudioSink` has no pan, so a placed sound plays through
//! [`PannedSound`], our source that scales its two output channels by levels the game's logic sets while it plays:
//! `BankInstance_SetPan` 0x20ac50 (sent only when the angle moved more than 0x1ff), `SndHandle_SetPan` 0x2d3480 (the
//! program's own pan + the angle) and the sound library's levels for that angle
//! (`tricky_game::libsnd_alloc::stereo_pan_levels`, `SndVoice_UpdatePan` 0x2dd560).

use bevy::audio::{AddAudioSource, Decodable, Source};
use bevy::prelude::*;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

/// The two levels the source plays at now (f32 bits), left and right.
#[derive(Default)]
pub struct Levels { l: AtomicU32, r: AtomicU32 }

impl Levels {
    fn set(&self, l: f32, r: f32) {
        self.l.store(l.to_bits(), Ordering::Relaxed);
        self.r.store(r.to_bits(), Ordering::Relaxed);
    }
    fn get(&self) -> (f32, f32) {
        (f32::from_bits(self.l.load(Ordering::Relaxed)), f32::from_bits(self.r.load(Ordering::Relaxed)))
    }
}

/// One play of a sample (a wav's bytes), with its own levels.
#[derive(Asset, TypePath, Clone)]
pub struct PannedSound { bytes: Arc<[u8]>, levels: Arc<Levels> }

/// The pan side of a bank instance: the angle last sent (+0xac, 0xffff after `BankInstance_Reset` 0x20a9d8), the
/// program's pan (the voice's +0x4a, `Snd_MidiPanToPan` 0x2d6910 of the layer's pan byte in
/// `SndVoice_PlayLayer` 0x2d59d8) and the levels its source plays at.
pub struct Pan { sent: u32, base: u16, levels: Arc<Levels> }

impl Pan {
    /// `BankInstance_SetPan` 0x20ac50 (the angle, 0x10000 to a turn): nothing unless it moved more than 0x1ff from
    /// the one last sent; else `SndHandle_SetPan` 0x2d3480 sets the voice's angle to the program's pan + it and
    /// `SndVoice_UpdatePan` 0x2dd560 its levels.
    /// Whether it was sent.
    pub fn set(&mut self, angle: i16) -> bool {
        let pan = angle as u16 as u32;
        if pan.wrapping_sub(self.sent).wrapping_add(0x1ff) < 0x3ff { return false; }
        self.sent = pan;
        self.levels_at(self.base.wrapping_add(pan as u16));
        true
    }
    /// The levels it plays at now, left and right.
    pub fn levels(&self) -> (f32, f32) { self.levels.get() }
    fn levels_at(&self, angle: u16) {
        // channel 0 is the speaker at 0x4000, on the listener's right (`ListenerLocate`'s +x is the camera's
        // right, its angle atan2(x, z)); channel 1 the left: the MIDI pan 0 (hard left) is 0xc000 in
        // `Snd_MidiPanToPan`'s table, and `SndVoice_UpdateVolume` 0x2dc8e8 writes a hardware voice's levels
        // channel 1 then channel 0 (+0x16, +0x17), the SPU2's left then right (inferred).
        let [right, left] = tricky_game::libsnd_alloc::stereo_pan_levels(angle as u32);
        self.levels.set(left as f32 / 32768.0, right as f32 / 32768.0);
    }
}

/// A new play of `src` (its bytes, from `sources`) with the program pan byte `midi_pan` (64 the middle): the asset
/// to play and its pan, the voice's levels at the program's pan until the first [`Pan::set`].
pub fn play(sources: &Assets<AudioSource>, src: &Handle<AudioSource>, midi_pan: u8, panned: &mut Assets<PannedSound>) -> Option<(Handle<PannedSound>, Pan)> {
    let bytes = sources.get(src)?.bytes.clone();
    let levels = Arc::new(Levels::default());
    let pan = Pan { sent: 0xffff, base: tricky_game::sndmidi::midi_pan_to_pan(midi_pan), levels: levels.clone() };
    pan.levels_at(pan.base);
    Some((panned.add(PannedSound { bytes, levels }), pan))
}

/// The sample decoded, each frame's first two channels (a one-channel sample twice) scaled by the levels.
pub struct PannedDecoder { inner: rodio::Decoder<std::io::Cursor<Arc<[u8]>>>, ch: u16, levels: Arc<Levels>, right: Option<i16> }

impl Iterator for PannedDecoder {
    type Item = i16;
    fn next(&mut self) -> Option<i16> {
        if let Some(r) = self.right.take() { return Some(r); }
        let (gl, gr) = self.levels.get();
        let l = self.inner.next()?;
        let r = if self.ch == 1 { l } else { self.inner.next().unwrap_or(0) };
        for _ in 2..self.ch { self.inner.next(); }
        self.right = Some((r as f32 * gr) as i16);
        Some((l as f32 * gl) as i16)
    }
}

impl Source for PannedDecoder {
    fn current_frame_len(&self) -> Option<usize> { None }
    fn channels(&self) -> u16 { 2 }
    fn sample_rate(&self) -> u32 { self.inner.sample_rate() }
    fn total_duration(&self) -> Option<std::time::Duration> { self.inner.total_duration() }
}

impl Decodable for PannedSound {
    type DecoderItem = i16;
    type Decoder = PannedDecoder;
    fn decoder(&self) -> PannedDecoder {
        let inner = rodio::Decoder::new(std::io::Cursor::new(self.bytes.clone())).expect("a wav the app made");
        let ch = inner.channels().max(1);
        PannedDecoder { inner, ch, levels: self.levels.clone(), right: None }
    }
}

pub fn plugin(app: &mut App) { app.add_audio_source::<PannedSound>(); }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pan_is_sent_only_past_0x1ff() {
        let levels = Arc::new(Levels::default());
        let mut p = Pan { sent: 0xffff, base: 0, levels: levels.clone() };
        assert!(p.set(0x4000));
        assert_eq!(levels.get(), (0.0, (0x7f * 0x102) as f32 / 32768.0));
        // within 0x1ff of the last one sent: kept
        assert!(!p.set(0x41ff));
        assert_eq!(p.sent, 0x4000);
        assert!(p.set(-0x4000));
        assert_eq!(levels.get(), ((0x7f * 0x102) as f32 / 32768.0, 0.0));
    }
}
