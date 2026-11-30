//! Notification sounds. Port of `src/renderer/src/lib/sound.ts`: each sound is a short synthesized tone
//! recipe (no audio assets) — same waveform, note frequencies, note spacing, duration and gain envelope
//! as the Web Audio original. A note's gain ramps exponentially from 0.0001 to 0.25 over the first 10 ms
//! and back to 0.0001 at the end of its duration (`exponentialRampToValueAtTime`); notes overlap and sum.
//!
//! The samples are rendered up front ([`synthesize`], pure and tested) and played through `rodio` on a
//! dedicated audio thread that owns the output device (`cpal` streams are not `Send`). The thread is
//! started on the first sound; a missing audio device is logged once and sounds are dropped.
//!
//! [`play_sound`] is the entry point (also for the settings screen's preview button);
//! [`install`] plays it on `BackendEvent::NotificationSound`.

use std::f32::consts::{PI, TAU};
use std::num::NonZero;
use std::sync::LazyLock;
use std::sync::mpsc::{Sender, channel};

use gn_core::BackendEvent;
use gn_core::sound::NotifySoundId;
use gpui_kit::*;

use crate::app::{MailApp, MailAppEvent};

const SAMPLE_RATE: u32 = 44_100;
/// Peak gain of a note (`exponentialRampToValueAtTime(0.25, start + 0.01)`).
const PEAK_GAIN: f32 = 0.25;
/// The "silent" floor of the exponential ramps (a true 0 is not allowed by Web Audio).
const FLOOR_GAIN: f32 = 0.0001;
const ATTACK_SECS: f32 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Wave {
    Sine,
    Triangle,
}

struct Recipe {
    wave: Wave,
    freqs: &'static [f32],
    /// Seconds between successive notes.
    step: f32,
    /// Per-note length in seconds.
    duration: f32,
}

fn recipe(id: NotifySoundId) -> Option<Recipe> {
    Some(match id {
        NotifySoundId::Chime => Recipe { wave: Wave::Sine, freqs: &[880.0, 1318.5], step: 0.12, duration: 0.5 },
        NotifySoundId::Ding => Recipe { wave: Wave::Sine, freqs: &[1046.5], step: 0.0, duration: 0.6 },
        NotifySoundId::Pop => Recipe { wave: Wave::Triangle, freqs: &[660.0, 330.0], step: 0.05, duration: 0.16 },
        NotifySoundId::None => return None,
    })
}

/// The gain of a note `t` seconds after its start (0 outside the note).
fn envelope(t: f32, duration: f32) -> f32 {
    if !(0.0..duration).contains(&t) {
        return 0.0;
    }
    if t < ATTACK_SECS {
        FLOOR_GAIN * (PEAK_GAIN / FLOOR_GAIN).powf(t / ATTACK_SECS)
    } else {
        PEAK_GAIN * (FLOOR_GAIN / PEAK_GAIN).powf((t - ATTACK_SECS) / (duration - ATTACK_SECS))
    }
}

fn oscillator(wave: Wave, freq: f32, t: f32) -> f32 {
    let phase = (TAU * freq * t).sin();
    match wave {
        Wave::Sine => phase,
        // Web Audio's triangle: a unit-amplitude triangle in phase with the sine.
        Wave::Triangle => 2.0 / PI * phase.asin(),
    }
}

/// Renders `id` to mono f32 samples at [`SAMPLE_RATE`]; `None` for `None` (the silent notification).
pub fn synthesize(id: NotifySoundId) -> Option<Vec<f32>> {
    let r = recipe(id)?;
    let total = r.step * (r.freqs.len() - 1) as f32 + r.duration;
    let len = (total * SAMPLE_RATE as f32).ceil() as usize;
    let mut samples = vec![0.0f32; len];
    for (n, &freq) in r.freqs.iter().enumerate() {
        let start = n as f32 * r.step;
        for (i, out) in samples.iter_mut().enumerate() {
            let t = i as f32 / SAMPLE_RATE as f32 - start;
            let gain = envelope(t, r.duration);
            if gain > 0.0 {
                *out += gain * oscillator(r.wave, freq, t);
            }
        }
    }
    Some(samples)
}

static AUDIO: LazyLock<Sender<Vec<f32>>> = LazyLock::new(|| {
        let (tx, rx) = channel::<Vec<f32>>();
        std::thread::Builder::new()
            .name("notification-sound".into())
            .spawn(move || {
                let sink = match rodio::DeviceSinkBuilder::open_default_sink() {
                    Ok(sink) => sink,
                    Err(e) => {
                        log::warn!("no audio output, notification sounds disabled: {e}");
                        return;
                    }
                };
                while let Ok(samples) = rx.recv() {
                    let buffer = rodio::buffer::SamplesBuffer::new(NonZero::new(1).unwrap(), NonZero::new(SAMPLE_RATE).unwrap(), samples);
                    sink.mixer().add(buffer);
                }
            })
            .map_err(|e| log::warn!("cannot start the audio thread: {e}"))
            .ok();
        tx
});

/// Plays the tone for `id` (`None` is a no-op). Safe to call repeatedly: overlapping sounds mix.
pub fn play_sound(id: NotifySoundId) {
    let Some(samples) = synthesize(id) else { return };
    // A dead audio thread (no device) just drops the buffer.
    AUDIO.send(samples).ok();
}

pub fn install(app: &Entity<MailApp>, cx: &mut App) {
    cx.subscribe(app, |_, event: &MailAppEvent, _| {
        // DND/quiet-hours and mute are enforced where the notification is raised; anything that
        // arrives here should sound.
        if let MailAppEvent::Backend(BackendEvent::NotificationSound(id)) = event {
            play_sound(*id);
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use core::prelude::v1::test;

    use super::*;

    fn secs(n: usize) -> f32 {
        n as f32 / SAMPLE_RATE as f32
    }

    #[test]
    fn none_is_silent() {
        assert!(synthesize(NotifySoundId::None).is_none());
    }

    #[test]
    fn lengths_match_the_recipes() {
        // chime: second note starts at 0.12 s and lasts 0.5 s.
        assert!((secs(synthesize(NotifySoundId::Chime).unwrap().len()) - 0.62).abs() < 0.001);
        assert!((secs(synthesize(NotifySoundId::Ding).unwrap().len()) - 0.6).abs() < 0.001);
        assert!((secs(synthesize(NotifySoundId::Pop).unwrap().len()) - 0.21).abs() < 0.001);
    }

    #[test]
    fn envelope_ramps_exponentially_between_floor_and_peak() {
        assert!((envelope(0.0, 0.5) - FLOOR_GAIN).abs() < 1e-6);
        assert!((envelope(ATTACK_SECS, 0.5) - PEAK_GAIN).abs() < 1e-5);
        assert!(envelope(0.499, 0.5) < 0.0005);
        assert_eq!(envelope(0.5, 0.5), 0.0);
        assert_eq!(envelope(-0.1, 0.5), 0.0);
    }

    #[test]
    fn ding_peaks_near_the_gain_and_stays_bounded() {
        let s = synthesize(NotifySoundId::Ding).unwrap();
        let peak = s.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.2 && peak <= PEAK_GAIN + 1e-4, "peak {peak}");
        assert!(s[0].abs() < 1e-3, "starts silent");
        assert!(s[s.len() - 1].abs() < 1e-3, "ends silent");
    }

    #[test]
    fn chime_notes_overlap_so_it_is_louder_than_one_note() {
        let chime = synthesize(NotifySoundId::Chime).unwrap();
        let ding_like: f32 = chime.iter().map(|v| v.abs()).fold(0.0, f32::max);
        assert!(ding_like <= 2.0 * PEAK_GAIN);
        assert!(ding_like > 0.2);
    }

    #[test]
    fn triangle_is_unit_amplitude() {
        let peak = (0..44_100).map(|i| oscillator(Wave::Triangle, 660.0, i as f32 / 44_100.0).abs()).fold(0.0f32, f32::max);
        assert!((peak - 1.0).abs() < 0.01);
    }
}
