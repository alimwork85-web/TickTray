// The completion chime: a two-note bell built as a PCM WAV in memory (no asset files), looped by
// PlaySoundW. Falls back to Windows' Alarm01.wav, then to the system exclamation sound.
use std::{f32::consts::TAU, sync::OnceLock};
use windows::{
    Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_FILENAME, SND_LOOP, SND_MEMORY, SND_NODEFAULT},
    core::{HSTRING, PCWSTR, w},
};

const RATE: u32 = 22050;
/// One loop: two notes, then a pause before the next ring.
const LOOP_SECONDS: f32 = 2.0;

/// Mono 16-bit PCM samples of one ring.
fn samples() -> Vec<i16> {
    // (start s, Hz): a falling major third, like a doorbell.
    let notes = [(0.0f32, 784.0f32), (0.38, 659.3)];
    let n = (RATE as f32 * LOOP_SECONDS) as usize;
    (0..n)
        .map(|i| {
            let t = i as f32 / RATE as f32;
            let mut v = 0.0;
            for (start, hz) in notes {
                let local = t - start;
                if local < 0.0 {
                    continue;
                }
                let attack = (local / 0.005).min(1.0); // 5 ms, so the note starts without a click
                let decay = (-local * 3.5).exp();
                let tone = (TAU * hz * local).sin() + 0.35 * (TAU * 2.0 * hz * local).sin() + 0.12 * (TAU * 3.0 * hz * local).sin();
                v += attack * decay * tone;
            }
            (v * 0.32 * i16::MAX as f32).clamp(i16::MIN as f32, i16::MAX as f32) as i16
        })
        .collect()
}

/// A complete RIFF/WAVE file.
pub fn wav() -> Vec<u8> {
    let data: Vec<u8> = samples().iter().flat_map(|s| s.to_le_bytes()).collect();
    let mut out = Vec::with_capacity(44 + data.len());
    let u32le = |v: u32| v.to_le_bytes();
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&u32le(36 + data.len() as u32));
    out.extend_from_slice(b"WAVEfmt ");
    out.extend_from_slice(&u32le(16));
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&1u16.to_le_bytes()); // mono
    out.extend_from_slice(&u32le(RATE));
    out.extend_from_slice(&u32le(RATE * 2)); // bytes per second
    out.extend_from_slice(&2u16.to_le_bytes()); // block align
    out.extend_from_slice(&16u16.to_le_bytes()); // bits per sample
    out.extend_from_slice(b"data");
    out.extend_from_slice(&u32le(data.len() as u32));
    out.extend_from_slice(&data);
    out
}

/// PlaySoundW keeps reading the buffer while it plays, so it lives for the whole run.
static WAV: OnceLock<Vec<u8>> = OnceLock::new();

/// Rings until `stop` (the caller stops it after 60 s).
pub fn play() {
    let bytes = WAV.get_or_init(wav);
    unsafe {
        if PlaySoundW(PCWSTR(bytes.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_LOOP | SND_NODEFAULT).as_bool() {
            return;
        }
        crate::log::warning("the in-memory chime did not play; trying Alarm01.wav");
        let windir = std::env::var("WINDIR").unwrap_or_else(|_| r"C:\Windows".into());
        let alarm = HSTRING::from(format!(r"{windir}\Media\Alarm01.wav"));
        if PlaySoundW(&alarm, None, SND_FILENAME | SND_ASYNC | SND_LOOP | SND_NODEFAULT).as_bool() {
            return;
        }
        crate::log::warning("Alarm01.wav did not play either; using the system exclamation");
        let _ = PlaySoundW(w!("SystemExclamation"), None, SND_ALIAS | SND_ASYNC);
    }
}

pub fn stop() {
    let _ = unsafe { PlaySoundW(PCWSTR::null(), None, Default::default()) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wav_header_matches_data() {
        let w = wav();
        let le = |at: usize| u32::from_le_bytes(w[at..at + 4].try_into().unwrap());
        assert_eq!(&w[0..4], b"RIFF");
        assert_eq!(&w[8..16], b"WAVEfmt ");
        assert_eq!(le(4) as usize, w.len() - 8);
        assert_eq!(le(24), RATE);
        assert_eq!(&w[36..40], b"data");
        assert_eq!(le(40) as usize, w.len() - 44);
        assert_eq!(le(40), RATE * 2 * LOOP_SECONDS as u32);
        // Audible, and silent by the end of the loop so the repeat does not click.
        let s = samples();
        assert!(s.iter().map(|v| v.unsigned_abs()).max().unwrap() > 5000);
        assert!(s[s.len() - 10..].iter().all(|v| v.unsigned_abs() < 2000));
    }

    #[test]
    fn chime_is_small_and_starts_from_silence() {
        assert!(wav().len() < 200 * 1024, "the chime should stay under 200 KB");
        // The 5 ms attack starts at zero, so the first loop does not click.
        assert!(samples()[0].unsigned_abs() < 100, "the first sample must be near zero");
    }
}
