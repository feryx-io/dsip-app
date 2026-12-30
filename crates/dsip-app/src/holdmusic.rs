//! What the other side hears while this identity holds a call (§12.8 "Hold" rule 4): nothing, the app's own piece, or a
//! file its user chose. The call's own media leg plays it, from this device, over and over (`dsip-phone`'s
//! `set_hold_audio`); nobody fetches it from anywhere.
//!
//! Impl: a chosen file is made ready once, when it is chosen: its first [`MAX_S`] seconds, mono, its loudness brought to
//! that of speech, as Ogg/Opus in the identity directory. Each identity has its own choice.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::audio::{OggOpus, FRAME_SAMPLES};

/// The choice, kept across restarts, in the identity directory.
pub const CHOICE_FILE: &str = "hold-music.json";
/// The user's file as made ready, beside it.
const CHOSEN_FILE: &str = "hold-music.ogg";
/// The app's own piece, written when it is first wanted; the number changes with the piece.
const OWN_FILE: &str = "hold-music-own-1.ogg";
/// No more of a file is played than this, seconds.
pub const MAX_S: usize = 300;
/// No larger file is read, bytes.
const MAX_BYTES: u64 = 200 * 1024 * 1024;
const RATE: u32 = 48_000;

/// What a held call plays.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "play", rename_all = "snake_case")]
pub enum HoldMusic {
    /// Silence.
    None,
    /// The app's own piece.
    #[default]
    Own,
    /// A file the user chose.
    File {
        /// Its name, to show.
        name: String,
    },
}

/// The choice kept in `dir`; the app's own piece when there is none.
pub(crate) fn load(dir: &Path) -> HoldMusic {
    let kept = std::fs::read(dir.join(CHOICE_FILE)).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    match kept {
        HoldMusic::File { .. } if !dir.join(CHOSEN_FILE).is_file() => HoldMusic::default(),
        kept => kept,
    }
}

/// The file `music` plays, written first if it is the app's own piece and not there yet. Slow then: not on an async thread.
pub(crate) fn file(dir: &Path, music: &HoldMusic) -> Result<Option<PathBuf>, String> {
    match music {
        HoldMusic::None => Ok(None),
        HoldMusic::File { .. } => Ok(Some(dir.join(CHOSEN_FILE))),
        HoldMusic::Own => {
            let path = dir.join(OWN_FILE);
            if !path.is_file() {
                write(&own_piece(), &path)?;
            }
            Ok(Some(path))
        }
    }
}

/// Make the file at `from` ready in `dir`, in place of the one chosen before. An error says what is wrong with it, for the
/// user, and leaves that one. Slow: not on an async thread.
pub(crate) fn choose(dir: &Path, from: &Path) -> Result<HoldMusic, String> {
    let size = std::fs::metadata(from).map_err(|e| format!("the file cannot be read: {e}"))?;
    if !size.is_file() {
        return Err("this is not a file".into());
    }
    if size.len() > MAX_BYTES {
        return Err("the file is too large: 200 MB at most".into());
    }
    let (sound, rate) = decode(from)?;
    let mut sound = resample(&sound, rate);
    sound.truncate(MAX_S * RATE as usize);
    level(&mut sound)?;
    // no click where it starts over
    let edge = (RATE as usize / 20).min(sound.len() / 2);
    let n = sound.len();
    for i in 0..edge {
        let soft = i as f32 / edge as f32;
        sound[i] *= soft;
        sound[n - 1 - i] *= soft;
    }
    write(&sound, &dir.join(CHOSEN_FILE))?;
    Ok(HoldMusic::File { name: from.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default() })
}

/// The file's sound in one channel, and its rate: Ogg/Opus with the calls' own decoder, else MP3, AAC (M4A), FLAC, WAV or
/// Ogg/Vorbis.
fn decode(path: &Path) -> Result<(Vec<f32>, u32), String> {
    use std::io::Read;
    let mut head = vec![];
    std::fs::File::open(path).and_then(|f| f.take(64).read_to_end(&mut head)).map_err(|e| format!("the file cannot be read: {e}"))?;
    if head.windows(8).any(|w| w == b"OpusHead") {
        return Ok((decode_opus(path)?, RATE));
    }
    decode_other(path)
}

fn decode_opus(path: &Path) -> Result<Vec<f32>, String> {
    let mut source = dsip_media::ogg::FileSource::open(path).map_err(|e| e.to_string())?;
    let mut dec = audiopus::coder::Decoder::new(audiopus::SampleRate::Hz48000, audiopus::Channels::Mono).map_err(|e| e.to_string())?;
    let mut pcm = vec![0f32; FRAME_SAMPLES * 6]; // Opus frames are at most 120 ms
    let mut sound = vec![];
    while let Some(packet) = source.next_frame().filter(|_| sound.len() < MAX_S * RATE as usize) {
        if let (Ok(p), Ok(s)) = (audiopus::packet::Packet::try_from(&packet[..]), audiopus::MutSignals::try_from(&mut pcm[..])) {
            let n = dec.decode_float(Some(p), s, false).unwrap_or(0);
            sound.extend_from_slice(&pcm[..n]);
        }
    }
    Ok(sound)
}

fn decode_other(path: &Path) -> Result<(Vec<f32>, u32), String> {
    use symphonia::core::{audio::SampleBuffer, codecs, errors::Error, formats::FormatOptions, io::MediaSourceStream, meta::MetadataOptions, probe::Hint};
    let not_music = || "this is not a sound file the app can read: MP3, M4A, FLAC, WAV, Ogg or Opus".to_string();
    let file = std::fs::File::open(path).map_err(|e| format!("the file cannot be read: {e}"))?;
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let stream = MediaSourceStream::new(Box::new(file), Default::default());
    let mut format = symphonia::default::get_probe().format(&hint, stream, &FormatOptions::default(), &MetadataOptions::default())
        .map_err(|_| not_music())?.format;
    // the sound, and not a cover picture beside it
    let track = format.tracks().iter().find(|t| t.codec_params.codec != codecs::CODEC_TYPE_NULL && t.codec_params.sample_rate.is_some()).ok_or_else(not_music)?;
    let id = track.id;
    let mut dec = symphonia::default::get_codecs().make(&track.codec_params, &codecs::DecoderOptions::default()).map_err(|_| not_music())?;
    let (mut sound, mut rate) = (vec![], 0u32);
    while rate == 0 || sound.len() < MAX_S * rate as usize {
        let packet = match format.next_packet() {
            Ok(p) if p.track_id() == id => p,
            Ok(_) => continue,
            Err(_) => break, // its end, or as far as it can be read
        };
        match dec.decode(&packet) {
            Ok(frame) => {
                let spec = *frame.spec();
                if rate != 0 && rate != spec.rate {
                    break;
                }
                rate = spec.rate;
                let mut samples = SampleBuffer::<f32>::new(frame.capacity() as u64, spec);
                samples.copy_interleaved_ref(frame);
                let channels = spec.channels.count().max(1);
                sound.extend(samples.samples().chunks(channels).map(|c| c.iter().sum::<f32>() / channels as f32));
            }
            Err(Error::DecodeError(_)) => {} // one bad frame of many
            Err(_) => break,
        }
    }
    if rate == 0 || sound.is_empty() {
        return Err(not_music());
    }
    Ok((sound, rate))
}

/// `sound` at 48 kHz: a windowed sinc, its steps between samples taken from a table.
fn resample(sound: &[f32], rate: u32) -> Vec<f32> {
    if rate == RATE {
        return sound.to_vec();
    }
    const STEPS: usize = 256;
    let ratio = f64::from(rate) / f64::from(RATE);
    let cutoff = (1.0 / ratio).min(1.0); // going down, what 48 kHz cannot carry is left out
    let half = (16.0 / cutoff).ceil() as usize;
    let kernel: Vec<f32> = (0..=2 * half * STEPS)
        .map(|i| {
            let x = i as f64 / STEPS as f64 - half as f64;
            let window = 0.5 + 0.5 * (std::f64::consts::PI * x / half as f64).cos();
            let t = std::f64::consts::PI * x * cutoff;
            ((if t.abs() < 1e-9 { 1.0 } else { t.sin() / t }) * window * cutoff) as f32
        })
        .collect();
    let out = (sound.len() as f64 / ratio) as usize;
    (0..out)
        .map(|n| {
            let at = n as f64 * ratio;
            let whole = at as usize;
            let step = ((at - whole as f64) * STEPS as f64) as usize;
            // the sample `whole + 1 - half + k` is `k + 1 - half - (at - whole)` away
            (0..2 * half)
                .filter_map(|k| Some(sound.get((whole + 1 + k).checked_sub(half)?)? * kernel.get((k + 1) * STEPS - step)?))
                .sum()
        })
        .collect()
}

/// Bring `sound` to the loudness of speech in a call, its pauses not counted, and no peak over the top.
fn level(sound: &mut [f32]) -> Result<(), String> {
    const WANTED: f32 = 0.1; // −20 dBFS
    let power = |c: &[f32]| c.iter().map(|s| s * s).sum::<f32>() / c.len() as f32;
    let loud: Vec<f32> = sound.chunks(FRAME_SAMPLES).map(power).filter(|p| *p > 1e-5).collect(); // over −50 dBFS
    if loud.is_empty() {
        return Err("there is no sound in this file".into());
    }
    let rms = (loud.iter().sum::<f32>() / loud.len() as f32).sqrt();
    let peak = sound.iter().fold(0f32, |m, s| m.max(s.abs()));
    let gain = (WANTED / rms).min(0.9 / peak);
    sound.iter_mut().for_each(|s| *s *= gain);
    Ok(())
}

/// Write `sound` (48 kHz mono) as Ogg/Opus at `path`, whole or not at all: a call may be playing the one before.
fn write(sound: &[f32], path: &Path) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    let write = || -> Result<(), String> {
        let mut enc = audiopus::coder::Encoder::new(audiopus::SampleRate::Hz48000, audiopus::Channels::Mono, audiopus::Application::Audio)
            .map_err(|e| e.to_string())?;
        enc.set_bitrate(audiopus::Bitrate::BitsPerSecond(40_000)).map_err(|e| e.to_string())?;
        let pre_skip = enc.lookahead().map(|l| l as u16).unwrap_or(312);
        let file = std::fs::File::create(&tmp).map_err(|e| e.to_string())?;
        let mut ogg = OggOpus::new(std::io::BufWriter::new(file), pre_skip).map_err(|e| e.to_string())?;
        let (mut frame, mut out) = (vec![0f32; FRAME_SAMPLES], vec![0u8; 1500]);
        for chunk in sound.chunks(FRAME_SAMPLES) {
            frame.fill(0.0);
            frame[..chunk.len()].copy_from_slice(chunk);
            let n = enc.encode_float(&frame, &mut out).map_err(|e| e.to_string())?;
            ogg.push(&out[..n], FRAME_SAMPLES as u64).map_err(|e| e.to_string())?;
        }
        ogg.finish().map_err(|e| e.to_string())?;
        std::fs::rename(&tmp, path).map_err(|e| e.to_string())
    };
    let r = write();
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r.map_err(|e| format!("the hold music cannot be kept: {e}"))
}

/// The app's own piece, 48 kHz mono: eight bars of slow broken chords on a soft bell, over a bass note each. Made here, so
/// nobody's rights are in it. Its last notes ring on into its beginning, so that it goes round without a seam.
fn own_piece() -> Vec<f32> {
    // each bar: its bass note and the eight notes over it, MIDI numbers
    const BARS: [(u8, [u8; 8]); 8] = [
        (48, [64, 67, 71, 74, 71, 67, 64, 67]),
        (45, [60, 64, 67, 71, 67, 64, 72, 71]),
        (41, [60, 64, 69, 72, 69, 64, 60, 64]),
        (43, [59, 62, 67, 71, 69, 67, 62, 67]),
        (48, [64, 71, 74, 76, 74, 71, 67, 71]),
        (45, [64, 67, 72, 76, 72, 67, 64, 67]),
        (41, [57, 64, 69, 72, 76, 72, 69, 64]),
        (43, [59, 62, 69, 74, 71, 67, 62, 59]),
    ];
    let eighth = RATE as usize * 2 / 5; // 75 quarter notes a minute
    let mut out = vec![0f32; BARS.len() * 8 * eighth];
    let mut strike = |at: usize, note: u8, loud: f32, fade: f32| {
        let hz = 440.0 * 2f32.powf((f32::from(note) - 69.0) / 12.0);
        let len = out.len();
        for i in 0..(RATE as f32 * 6.0 / fade) as usize {
            let t = i as f32 / RATE as f32;
            let turn = (hz * t).fract() * 2.0 * std::f32::consts::PI;
            let soft = (t / 0.012).min(1.0) * (-fade * t).exp();
            out[(at + i) % len] += loud * soft * (turn.sin() + 0.25 * (2.0 * turn).sin() * (-fade * t).exp());
        }
    };
    for (bar, (bass, notes)) in BARS.iter().enumerate() {
        strike(bar * 8 * eighth, *bass, 0.16, 0.9);
        for (n, note) in notes.iter().enumerate() {
            strike((bar * 8 + n) * eighth, *note, if n == 0 { 0.13 } else { 0.1 }, 2.0);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("dsip-app-hold-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A 16-bit WAV of a tone: `hz`, `seconds`, `rate`, `channels`, `loud` (0 to 1).
    fn wav(path: &Path, hz: f32, seconds: f32, rate: u32, channels: u16, loud: f32) {
        let mut data = vec![];
        for i in 0..(seconds * rate as f32) as u32 {
            let v = ((2.0 * std::f32::consts::PI * hz * i as f32 / rate as f32).sin() * loud * 32_767.0) as i16;
            (0..channels).for_each(|_| data.extend(v.to_le_bytes()));
        }
        let mut f = b"RIFF".to_vec();
        f.extend((36 + data.len() as u32).to_le_bytes());
        f.extend(b"WAVEfmt \x10\0\0\0\x01\0");
        f.extend(channels.to_le_bytes());
        f.extend(rate.to_le_bytes());
        f.extend((rate * u32::from(channels) * 2).to_le_bytes());
        f.extend((channels * 2).to_le_bytes());
        f.extend(16u16.to_le_bytes());
        f.extend(b"data");
        f.extend((data.len() as u32).to_le_bytes());
        f.extend(data);
        std::fs::write(path, f).unwrap();
    }

    fn rms(s: &[f32]) -> f32 {
        (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
    }

    /// The pitch of `s`, by its upward crossings a second.
    fn hz(s: &[f32]) -> f32 {
        s.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count() as f32 * RATE as f32 / s.len() as f32
    }

    #[test]
    fn a_chosen_file_keeps_its_pitch_and_length_and_is_brought_to_one_loudness() {
        let d = dir("choose");
        for (rate, channels, loud) in [(44_100, 2, 0.02), (48_000, 1, 0.9), (96_000, 2, 0.5), (22_050, 1, 0.3)] {
            let from = d.join("tone.wav");
            wav(&from, 440.0, 2.0, rate, channels, loud);
            assert_eq!(choose(&d, &from).unwrap(), HoldMusic::File { name: "tone.wav".into() });
            let sound = decode_opus(&d.join(CHOSEN_FILE)).unwrap();
            assert!((sound.len() as f32 / RATE as f32 - 2.0).abs() < 0.05, "{rate}: {} samples", sound.len());
            let middle = &sound[RATE as usize / 2..RATE as usize * 3 / 2];
            assert!((hz(middle) - 440.0).abs() < 3.0, "{rate}: {} Hz", hz(middle));
            assert!((rms(middle) - 0.1).abs() < 0.02, "{rate}: {}", rms(middle));
        }
        // what was chosen may be chosen again as it was kept: an Opus file
        let kept = d.join("kept.opus");
        std::fs::copy(d.join(CHOSEN_FILE), &kept).unwrap();
        assert_eq!(choose(&d, &kept).unwrap(), HoldMusic::File { name: "kept.opus".into() });
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn what_48_khz_cannot_carry_is_left_out() {
        let tone = |f: f32| (0..96_000).map(|i| (2.0 * std::f32::consts::PI * f * i as f32 / 96_000.0).sin()).collect::<Vec<f32>>();
        let inside = |s: Vec<f32>| rms(&s[2_000..s.len() - 2_000]);
        assert!(inside(resample(&tone(30_000.0), 96_000)) < 0.02, "no 18 kHz whistle in its place");
        assert!((inside(resample(&tone(1_000.0), 96_000)) - 0.707).abs() < 0.01);
    }

    #[test]
    fn a_file_with_no_sound_in_it_is_refused_and_the_one_before_kept() {
        let d = dir("refuse");
        let good = d.join("good.wav");
        wav(&good, 440.0, 0.5, 48_000, 1, 0.5);
        choose(&d, &good).unwrap();
        let before = std::fs::read(d.join(CHOSEN_FILE)).unwrap();
        wav(&d.join("silent.wav"), 440.0, 0.5, 48_000, 1, 0.0);
        std::fs::write(d.join("words.mp3"), "not music, only words, over and over. ".repeat(400)).unwrap();
        std::fs::write(d.join("empty.mp3"), "").unwrap();
        for bad in ["silent.wav", "words.mp3", "empty.mp3", "missing.mp3", "."] {
            assert!(choose(&d, &d.join(bad)).is_err(), "{bad}");
        }
        assert_eq!(std::fs::read(d.join(CHOSEN_FILE)).unwrap(), before);
        assert!(!d.join("hold-music.tmp").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn the_apps_own_piece_goes_round_without_a_seam_or_a_clipped_peak() {
        let piece = own_piece();
        assert_eq!(piece.len() % FRAME_SAMPLES, 0, "whole frames: no gap where it starts over");
        assert!(piece.iter().all(|s| s.abs() < 0.9));
        let step = |a: f32, b: f32| (a - b).abs();
        let most = piece.windows(2).map(|w| step(w[0], w[1])).fold(0f32, f32::max);
        assert!(step(piece[piece.len() - 1], piece[0]) <= most);
        assert!((0.05..0.2).contains(&rms(&piece)), "{}", rms(&piece));
        let d = dir("own");
        let path = file(&d, &HoldMusic::Own).unwrap().unwrap();
        assert_eq!(crate::audio::duration_ms(&path), Some(piece.len() as u64 / 48));
        assert_eq!(file(&d, &HoldMusic::None).unwrap(), None);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn a_choice_whose_file_is_gone_is_the_apps_own_piece() {
        let d = dir("gone");
        assert_eq!(load(&d), HoldMusic::Own);
        std::fs::write(d.join(CHOICE_FILE), r#"{"play":"file","name":"a.mp3"}"#).unwrap();
        assert_eq!(load(&d), HoldMusic::Own);
        std::fs::write(d.join(CHOSEN_FILE), "x").unwrap();
        assert_eq!(load(&d), HoldMusic::File { name: "a.mp3".into() });
        std::fs::write(d.join(CHOICE_FILE), r#"{"play":"none"}"#).unwrap();
        assert_eq!(load(&d), HoldMusic::None);
        let _ = std::fs::remove_dir_all(d);
    }
}
