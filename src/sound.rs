//! The sounds of the live wallpapers. They are calculated when they are needed, so there are no sound files.

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::time::Duration;

use windows::Win32::Media::Audio::*;
use windows::core::PSTR;

use crate::wallpaper::SCENES;

const RATE: usize = 32_000;
const SECONDS: usize = 40;
/// Every sound is a circle of this many samples: what rings out at the end goes on at the beginning.
const ALL: usize = RATE * SECONDS;

// ---------- playing ----------

/// The user wants sound.
static ON: AtomicBool = AtomicBool::new(false);
/// Something is heard when the user touches the wallpaper.
static EFFECTS: AtomicBool = AtomicBool::new(false);
/// 0 to 10, the way it is felt rather than measured.
static VOLUME: AtomicUsize = AtomicUsize::new(6);
/// The desktop is what the user is at.
pub static FOCUS: AtomicBool = AtomicBool::new(false);

/// See `wallpaper::loudness`.
pub fn set(chosen: usize) {
    ON.store(chosen & 1 != 0, Relaxed);
    EFFECTS.store(chosen & 2 != 0, Relaxed);
    VOLUME.store((chosen >> 2).min(10), Relaxed);
}

fn wanted() -> bool {
    ON.load(Relaxed) && FOCUS.load(Relaxed)
}

/// Plays in a thread of its own for as long as the process lives. The sound takes no memory while it is quiet.
pub fn start(scene: usize) {
    std::thread::spawn(move || {
        let mut at = 0;
        loop {
            if wanted() && !stream(&make(scene), &mut at) {
                std::thread::sleep(Duration::from_secs(5)); // no loudspeaker right now
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    });
}

/// Fades in, plays until it is not wanted, fades out and lets go of the loudspeaker. False if there was none.
fn stream(wave: &[[i16; 2]], at: &mut usize) -> bool {
    const PART: usize = RATE / 10;
    const HEADER: u32 = size_of::<WAVEHDR>() as u32;
    let format = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 2, nSamplesPerSec: RATE as u32, nAvgBytesPerSec: RATE as u32 * 4, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
    let mut out = HWAVEOUT::default();
    if unsafe { waveOutOpen(Some(&mut out), WAVE_MAPPER, &format, None, None, CALLBACK_NULL) } != 0 {
        return false;
    }
    let mut parts = vec![[[0i16; 2]; PART]; 4];
    let mut headers: Vec<WAVEHDR> = parts.iter_mut().map(|part| WAVEHDR { lpData: PSTR(part.as_mut_ptr().cast()), dwBufferLength: PART as u32 * 4, ..Default::default() }).collect();
    let mut fine = headers.iter_mut().all(|header| unsafe { waveOutPrepareHeader(out, header, HEADER) } == 0);
    let (mut volume, mut next, mut used) = (0.0f32, 0, 0);
    while fine && (wanted() || volume > 0.0) {
        let mut patience = 100;
        // The driver writes the flag while this thread waits.
        while used >= headers.len() && unsafe { (&raw const headers[next].dwFlags).read_volatile() } & WHDR_DONE == 0 && patience > 0 {
            patience -= 1;
            std::thread::sleep(Duration::from_millis(25));
        }
        if patience == 0 {
            fine = false; // unplugged
            break;
        }
        let step = if wanted() { 1.0 } else { -1.0 } / (1.2 * RATE as f32);
        for sample in &mut parts[next] {
            volume = (volume + step).clamp(0.0, 1.0);
            *sample = wave[*at].map(|s| (s as f32 * volume * volume) as i16);
            *at = (*at + 1) % wave.len();
        }
        fine = unsafe { waveOutWrite(out, &mut headers[next], HEADER) } == 0;
        (next, used) = ((next + 1) % headers.len(), used + 1);
    }
    if fine {
        std::thread::sleep(Duration::from_millis(450)); // the last parts of the fade
    }
    unsafe {
        waveOutReset(out);
        headers.iter_mut().for_each(|header| _ = waveOutUnprepareHeader(out, header, HEADER));
        waveOutClose(out);
    }
    fine
}

// ---------- building blocks ----------

/// The same number between 0 and 1 for the same question every time.
fn chance(a: usize, b: usize) -> f32 {
    let mut x = (a as u32).wrapping_mul(0x9E37_79B1) ^ (b as u32).wrapping_mul(0x85EB_CA77);
    x = (x ^ x >> 15).wrapping_mul(0x2C1B_3C6D);
    x = (x ^ x >> 12).wrapping_mul(0x297A_2D39);
    (x ^ x >> 15) as f32 / u32::MAX as f32
}

/// Between 0 and 1, slow and uneven, and the same at the end as at the beginning.
fn swell(i: usize, seed: usize) -> f32 {
    let wave = |turns: usize, part: f32| (TAU * ((i * turns % ALL) as f32 / ALL as f32 + chance(seed, turns))).sin() * part;
    (0.5 + wave(2 + seed % 3, 0.22) + wave(5 + seed % 2, 0.17) + wave(11, 0.11)).clamp(0.0, 1.0)
}

fn hertz(note: i32) -> f32 {
    440.0 * 2f32.powf((note - 69) as f32 / 12.0)
}

/// A filter that can be moved while it sounds.
#[derive(Default)]
struct Filter(f32, f32);

impl Filter {
    /// What is below and around `hertz`. A high `sharp` makes it whistle.
    fn pass(&mut self, sound: f32, hertz: f32, sharp: f32) -> (f32, f32) {
        let g = (std::f32::consts::PI * hertz / RATE as f32).tan();
        let k = 1.0 / sharp;
        let band = (self.0 + g * (sound - self.1)) / (1.0 + g * (g + k));
        let low = self.1 + g * band;
        (self.0, self.1) = (2.0 * band - self.0, 2.0 * low - self.1);
        (low, band * k)
    }
}

struct Mix([Vec<f32>; 2]);

impl Mix {
    fn new() -> Mix {
        Mix([vec![0.0; ALL], vec![0.0; ALL]])
    }

    /// Something that begins at `at` seconds. `side` is 0 for left and 1 for right.
    fn add(&mut self, at: f32, long: f32, side: f32, mut sound: impl FnMut(f32) -> f32) {
        let first = (at * RATE as f32) as usize;
        let (left, right) = ((side * TAU / 4.0).cos(), (side * TAU / 4.0).sin());
        for i in 0..(long * RATE as f32) as usize {
            // The last moment always fades, so that nothing clicks.
            let t = i as f32 / RATE as f32;
            let sample = sound(t) * ((long - t) * 200.0).min(1.0);
            self.0[0][(first + i) % ALL] += sample * left;
            self.0[1][(first + i) % ALL] += sample * right;
        }
    }

    /// Wind, water and rain: noise between two pitches that comes and goes. `calm` is how much is left in between.
    fn noise(&mut self, seed: usize, hertz: (f32, f32), sharp: f32, calm: f32, gain: f32) {
        for (side, channel) in self.0.iter_mut().enumerate() {
            let mut filter = Filter::default();
            // A second in advance, so that the filter is in the same state at both ends.
            for i in ALL - RATE..2 * ALL {
                let i = (i, i % ALL);
                let now = swell(i.1, seed) * 0.8 + swell(i.1, seed + 7 + side) * 0.2;
                let sample = filter.pass(chance(i.1, seed * 2 + side) * 2.0 - 1.0, hertz.0 + (hertz.1 - hertz.0) * now, sharp).1;
                if i.0 >= ALL {
                    channel[i.1] += sample * gain * (calm + (1.0 - calm) * now * now);
                }
            }
        }
    }

    /// A tone that never stops, with its own slow breath.
    fn drone(&mut self, hertz: f32, seed: usize, calm: f32, gain: f32) {
        for (side, channel) in self.0.iter_mut().enumerate() {
            // A whole number of waves in the circle, and not the same in both ears.
            let turns = (hertz * SECONDS as f32).round() as usize + side * (1 + seed % 2);
            for (i, sample) in channel.iter_mut().enumerate() {
                let phase = TAU * ((i * turns % ALL) as f32 / ALL as f32);
                *sample += (phase.sin() + 0.28 * (2.0 * phase).sin() + 0.10 * (3.0 * phase).sin()) * gain * (calm + (1.0 - calm) * swell(i, seed));
            }
        }
    }

    /// A soft chord note that comes and goes slowly.
    fn pad(&mut self, at: f32, long: f32, hertz: f32, side: f32, gain: f32) {
        self.add(at, long, side, |t| {
            let shape = (t / (long * 0.35)).min(1.0).min((long - t) / (long * 0.45));
            let shape = shape * shape * (3.0 - 2.0 * shape);
            let voice = |tune: f32| (1..6).map(|k| (TAU * hertz * tune * k as f32 * t).sin() / (k * k) as f32).sum::<f32>();
            (voice(0.9985) + voice(1.0015)) * shape * gain
        });
    }

    /// Something that is struck and rings, such as a bell or a glass.
    fn bell(&mut self, at: f32, hertz: f32, rings: f32, side: f32, gain: f32) {
        self.add(at, rings * 5.0, side, |t| {
            let part = |times: f32, loud: f32, fade: f32| (TAU * hertz * times * t).sin() * loud * (-t * fade / rings).exp();
            (part(1.0, 1.0, 1.0) + part(2.76, 0.30, 2.4) + part(5.40, 0.10, 5.0)) * (t * 400.0).min(1.0) * gain
        });
    }

    /// The sound of a room around everything so far.
    fn room(&mut self, size: f32, wet: f32) {
        for (side, channel) in self.0.iter_mut().enumerate() {
            let mut lines: Vec<(Vec<f32>, f32)> = [809, 862, 926, 983, 1031, 1081].map(|long| (vec![0.0; long + side * 17], 0.0)).into();
            let mut smooth = [vec![0.0; 403 + side * 17], vec![0.0; 320 + side * 17]];
            let dry = channel.clone();
            for i in ALL - 5 * RATE..2 * ALL {
                let mut sum = 0.0;
                for (line, dull) in &mut lines {
                    let at = i % line.len();
                    sum += line[at];
                    *dull = line[at] * 0.7 + *dull * 0.3;
                    line[at] = dry[i % ALL] * 0.12 + *dull * size;
                }
                for line in &mut smooth {
                    let at = i % line.len();
                    let old = line[at];
                    line[at] = sum + old * 0.5;
                    sum = old - sum * 0.5;
                }
                if i >= ALL {
                    channel[i % ALL] += sum * wet;
                }
            }
        }
    }

    /// Adds something that is repeated more and more quietly, on the other side every time.
    fn echo(&mut self, what: &Mix, wait: f32, left_over: f32) {
        for turn in 0..5usize {
            let (late, gain) = ((turn as f32 * wait * RATE as f32) as usize, left_over.powi(turn as i32));
            for side in 0..2 {
                let gain = gain * if turn == 0 { 1.0 } else if turn % 2 == side { 1.3 } else { 0.5 };
                for i in 0..ALL {
                    self.0[side][(i + late) % ALL] += what.0[side][i] * gain;
                }
            }
        }
    }

    /// A string that is plucked: bright at first and then softer.
    fn pluck(&mut self, at: f32, hertz: f32, rings: f32, side: f32, gain: f32) {
        self.add(at, rings * 4.0, side, |t| (1..9).map(|k| (TAU * hertz * k as f32 * t).sin() / k as f32 * (-t * (0.6 + 0.55 * k as f32) / rings * 1.6).exp()).sum::<f32>() * (t * 900.0).min(1.0) * gain);
    }

    /// Short dry cracks, as from a fire.
    fn crackle(&mut self, many: usize, seed: usize, gain: f32) {
        for i in 0..many {
            let (at, pitch, loud) = (chance(i, seed) * SECONDS as f32, 700.0 + 2600.0 * chance(i, seed + 1), chance(i, seed + 2).powi(5).min(0.5));
            let mut filter = Filter::default();
            self.add(at, 0.03, 0.2 + 0.6 * chance(i, seed + 3), |t| filter.pass(chance((t * RATE as f32) as usize, seed + i) * 2.0 - 1.0, pitch, 1.4).1 * (-t * 260.0).exp() * gain * (0.10 + loud));
        }
    }

    /// The same loudness for every scene. Hard tops are rounded.
    fn finish(self) -> Vec<[i16; 2]> {
        const LOUD: f32 = 0.06;
        let [left, right] = self.0;
        let mean = (left.iter().chain(&right).map(|s| (s * s) as f64).sum::<f64>() / (2 * ALL) as f64).sqrt() as f32;
        let gain = LOUD / mean.max(1e-6);
        left.iter().zip(&right).map(|(l, r)| [*l, *r].map(|s| ((s * gain).tanh() * 32_000.0) as i16)).collect()
    }
}

// ---------- the scenes ----------

fn make(scene: usize) -> Vec<[i16; 2]> {
    let mut m = Mix::new();
    let some = |i: usize, what: usize| chance(i, 1000 + what);
    let anywhere = |i: usize| chance(i, 999) * SECONDS as f32;
    match SCENES[scene] {
        // A cold wind, and notes as slow as the light.
        "Norrsken" => {
            m.noise(1, (350.0, 1100.0), 2.2, 0.15, 0.22);
            for (i, note) in [38, 45, 50, 57, 64, 66].into_iter().enumerate() {
                m.drone(hertz(note), i + 2, 0.15, [0.016, 0.026, 0.036, 0.034, 0.028, 0.018][i]);
            }
            for (i, note) in [81, 86, 88, 93].into_iter().enumerate() {
                m.drone(hertz(note), i + 11, 0.0, 0.009);
            }
            m.room(0.91, 0.9);
        }
        // A breeze, and wind chimes when it is stronger.
        "Horisont" => {
            m.noise(3, (220.0, 750.0), 0.7, 0.25, 0.35);
            for i in 0..44 {
                let at = anywhere(i);
                if swell((at * RATE as f32) as usize, 3) > 0.42 {
                    let note = [69, 72, 74, 76, 79, 81, 84][(some(i, 1) * 6.99) as usize];
                    m.bell(at, hertz(note), 1.3, some(i, 2), 0.02 + 0.06 * some(i, 3));
                }
            }
            m.room(0.86, 0.7);
        }
        // Four soft chords.
        "Silke" => {
            for (i, chord) in [[38, 57, 61, 64, 66], [35, 54, 57, 62, 66], [43, 55, 59, 62, 66], [45, 57, 61, 64, 71]].into_iter().enumerate() {
                for (k, note) in chord.into_iter().enumerate() {
                    m.pad(i as f32 * 10.0, 15.0, hertz(note), 0.2 + 0.15 * k as f32, if k == 0 { 0.035 } else { 0.05 });
                }
                for k in 0..5 {
                    let note = chord[1 + (some(i * 9 + k, 1) * 3.99) as usize] + 12;
                    m.bell(i as f32 * 10.0 + 1.25 * (1.0 + (some(i * 9 + k, 2) * 6.99).floor()), hertz(note), 0.9, 0.3 + 0.4 * some(i * 9 + k, 3), 0.10);
                }
            }
            m.room(0.89, 0.8);
        }
        // Under water, with bubbles and something large far away.
        "Hajen" => {
            m.noise(4, (70.0, 160.0), 0.8, 0.4, 0.9);
            m.noise(9, (250.0, 520.0), 0.9, 0.1, 0.16);
            for group in 0..15 {
                let (at, side) = (anywhere(group), some(group, 1));
                for k in 0..4 + (some(group, 2) * 10.0) as usize {
                    let i = group * 20 + k;
                    let (pitch, rise) = (380.0 + 900.0 * some(i, 3) * some(i, 4), 3.0 + 6.0 * some(i, 5));
                    m.add(at + 1.4 * some(i, 6), 0.16, side * 0.7 + 0.3 * some(i, 7), |t| (TAU * pitch * t * (1.0 + rise * t * 0.5)).sin() * (t * 300.0).min(1.0) * (-t * 32.0).exp() * (0.07 + 0.16 * some(i, 8)));
                }
            }
            for (at, pitch, side) in [(6.0, 150.0, 0.25), (27.0, 190.0, 0.7)] {
                let mut phase = 0.0;
                m.add(at, 4.0, side, |t| {
                    phase += TAU * pitch * (1.0 + 0.45 * (t * 0.9).sin() + 0.012 * (t * 31.0).sin()) / RATE as f32;
                    (phase.sin() + 0.3 * (2.0 * phase).sin()) * (t / 4.0 * TAU / 2.0).sin().powi(2) * 0.05
                });
            }
            m.room(0.92, 1.1);
        }
        // Crickets on a summer night, and an owl.
        "Eldflugor" => {
            m.noise(5, (260.0, 620.0), 0.7, 0.3, 0.07);
            for (who, (pitch, times, side, gain)) in [(4300.0, 58, 0.2, 0.030), (4650.0, 71, 0.8, 0.022), (4050.0, 47, 0.55, 0.012), (4900.0, 83, 0.05, 0.008)].into_iter().enumerate() {
                for n in (0..times).filter(|n| swell(n * ALL / times, 20 + who) > 0.28) {
                    let at = (n as f32 + 0.12 * some(n, who)) * SECONDS as f32 / times as f32;
                    m.add(at, 0.13, side, |t| {
                        let beat = t / 0.032;
                        (TAU * pitch * t).sin() * (beat.fract() * TAU / 2.0).sin().powi(2) * if beat < 4.0 { 0.55 + 0.15 * beat.floor() } else { 0.0 } * gain
                    });
                }
            }
            for (at, gain) in [(11.0, 0.035), (31.0, 0.022)] {
                for (later, long, pitch) in [(0.0, 0.35, 385.0), (0.65, 0.22, 375.0), (0.95, 0.80, 390.0)] {
                    m.add(at + later, long, 0.68, |t| (TAU * (pitch - 22.0 * t / long) * t).sin() * (t / long * TAU / 2.0).sin() * gain);
                }
            }
            m.room(0.80, 0.45);
        }
        // Wide and deep, with a spark now and then.
        "Rymden" => {
            for (i, note) in [33, 40, 45, 52, 59].into_iter().enumerate() {
                m.drone(hertz(note), i + 3, 0.25, [0.030, 0.042, 0.046, 0.034, 0.022][i]);
            }
            m.noise(6, (300.0, 1500.0), 3.0, 0.0, 0.10);
            for i in 0..14 {
                m.bell((i as f32 + some(i, 1)) * SECONDS as f32 / 14.0, hertz([76, 81, 83, 88, 93][(some(i, 2) * 4.99) as usize]), 1.6, some(i, 3), 0.02 + 0.03 * some(i, 4));
            }
            m.room(0.93, 1.2);
        }
        // A dark hum, and the disk that rushes past.
        "Svart hål" => {
            for (i, note) in [26, 33, 38, 39, 50].into_iter().enumerate() {
                m.drone(hertz(note), i + 5, 0.35, [0.05, 0.06, 0.07, 0.016, 0.05][i]);
            }
            m.noise(8, (60.0, 130.0), 0.8, 0.4, 0.45);
            for (side, channel) in m.0.iter_mut().enumerate() {
                let mut filter = Filter::default();
                for i in ALL - RATE..2 * ALL {
                    let turn = (i % (ALL / 5)) as f32 / (ALL / 5) as f32; // once around in eight seconds
                    let near = 0.5 + 0.5 * (TAU * turn + side as f32 * 1.3).cos();
                    let sample = filter.pass(chance(i % ALL, 77 + side) * 2.0 - 1.0, 160.0 + 420.0 * near, 1.6).1;
                    if i >= ALL {
                        channel[i % ALL] += sample * 0.55 * near * near;
                    }
                }
            }
            m.room(0.92, 0.9);
        }
        // An evening drive in 96 beats a minute: bass, chords and a machine that plays the notes one by one.
        "Neonstad" => {
            const BEAT: f32 = 0.625;
            let chords = [[45, 60, 64, 69], [41, 57, 60, 65], [48, 60, 64, 67], [43, 59, 62, 67]];
            for (step, chord) in (0..16).map(|bar| (bar, chords[bar % 4])) {
                let at = step as f32 * 4.0 * BEAT;
                for (k, note) in chord[1..].iter().enumerate() {
                    m.pad(at, 4.0, hertz(*note), 0.2 + 0.3 * k as f32, 0.018);
                }
                for eighth in 0..8 {
                    let pitch = hertz(chord[0] - if eighth == 6 { 0 } else { 12 });
                    m.add(at + eighth as f32 * BEAT / 2.0, 0.32, 0.5, |t| (1..7).map(|k| (TAU * pitch * k as f32 * t).sin() / k as f32 * (-t * (2.0 + 2.5 * k as f32)).exp()).sum::<f32>() * (t * 250.0).min(1.0) * 0.085);
                }
            }
            let mut notes = Mix::new();
            for step in 0..256usize {
                let chord = chords[step / 16 % 4];
                let pitch = hertz(chord[1 + [0, 1, 2, 1][step % 4]] + if step % 8 > 3 { 24 } else { 12 });
                // It opens and closes again over the whole circle.
                let bright = 3.0 + 9.0 * (1.0 - swell(step * ALL / 256, 14));
                notes.add(step as f32 * BEAT / 4.0, 0.30, 0.5, |t| (1..8).step_by(2).map(|k| (TAU * pitch * k as f32 * t).sin() / k as f32 * (-t * (7.0 + bright * k as f32)).exp()).sum::<f32>() * (t * 500.0).min(1.0) * 0.075);
            }
            m.echo(&notes, 0.75 * BEAT, 0.55); // three sixteenths
            m.noise(10, (130.0, 300.0), 0.7, 0.4, 0.05);
            m.room(0.86, 0.5);
        }
        // A koto by the lake, in the old Japanese scale.
        "Sakura" => {
            m.noise(17, (240.0, 620.0), 0.7, 0.25, 0.07);
            m.noise(19, (1500.0, 2300.0), 0.8, 0.5, 0.010);
            let scale = [50, 57, 58, 62, 63, 67, 69, 70, 74];
            let tune = [(0.0, 4), (0.5, 6), (1.0, 7), (2.0, 6), (3.5, 4), (4.0, 3), (6.0, 1), (6.5, 3), (7.0, 4), (8.5, 3)];
            for turn in 0..4usize {
                for (k, (beat, note)) in tune.into_iter().enumerate() {
                    let note = scale[(note + [0, 1, 0, 2][turn]).min(8)];
                    m.pluck(turn as f32 * 10.0 + beat + 0.02 * some(turn * 10 + k, 1), hertz(note), 0.9, 0.35 + 0.3 * some(k, 2), 0.07 + 0.03 * some(turn * 10 + k, 3));
                }
                m.pluck(turn as f32 * 10.0, hertz(38), 1.6, 0.5, 0.08);
                m.pluck(turn as f32 * 10.0 + 6.0, hertz([45, 43, 45, 46][turn]), 1.6, 0.5, 0.06);
            }
            m.room(0.88, 0.75);
        }
        // Waves that roll in, in time with the picture.
        "Paradis" => {
            for (side, channel) in m.0.iter_mut().enumerate() {
                let (mut body, mut foam) = (Filter::default(), Filter::default());
                for i in ALL - RATE..2 * ALL {
                    let turn = (i % (ALL / 5)) as f32 / (ALL / 5) as f32 + side as f32 * 0.02;
                    let wave = (0.5 + 0.5 * (TAU * (turn - 0.42)).cos()).powi(3);
                    let back = (0.5 + 0.5 * (TAU * (turn - 0.66)).cos()).powi(4);
                    let other = swell(i % ALL, 31 + side);
                    let hiss = chance(i % ALL, 81 + side) * 2.0 - 1.0;
                    let sample = body.pass(hiss, 180.0 + 520.0 * wave, 0.6).1 * (0.10 + 0.62 * wave * (0.6 + 0.4 * other)) + foam.pass(hiss, 2300.0 + 900.0 * other, 0.6).1 * (0.010 + 0.10 * back + 0.05 * wave);
                    if i >= ALL {
                        channel[i % ALL] += sample;
                    }
                }
            }
            m.room(0.78, 0.25);
        }
        // Stone that melts: a deep roar, slow bubbles and sparks.
        "Lava" => {
            m.noise(21, (55.0, 150.0), 0.8, 0.45, 0.75);
            m.noise(23, (260.0, 560.0), 0.8, 0.15, 0.13);
            for i in 0..70 {
                let (pitch, loud) = (75.0 + 130.0 * some(i, 1), 0.05 + 0.16 * some(i, 2) * some(i, 2));
                m.add(anywhere(i), 0.30, some(i, 3), |t| (TAU * pitch * t * (1.0 + 2.2 * t)).sin() * (t * 60.0).min(1.0) * (-t * 13.0).exp() * loud);
            }
            m.crackle(420, 300, 0.55);
            m.room(0.86, 0.5);
        }
        // Inside by the fire while the wind goes around the house, and a music box far away.
        "Snöstuga" => {
            m.noise(25, (170.0, 420.0), 1.6, 0.1, 0.16);
            m.noise(27, (90.0, 190.0), 0.7, 0.7, 0.16);
            m.crackle(900, 400, 0.50);
            for (k, note) in [76, 79, 83, 81, 79, 76, 74, 71, 72, 76, 79, 78, 76, 74, 71, 76].into_iter().enumerate() {
                m.bell(2.5 * k as f32 + 0.625 * (k % 2) as f32, hertz(note), 0.9, 0.6, 0.016);
            }
            m.room(0.80, 0.35);
        }
        // Liquid and electronic.
        "Krom" => {
            for (i, chord) in [[41, 56, 60, 63, 67], [37, 56, 60, 65, 68], [44, 55, 60, 63, 67], [39, 55, 58, 62, 67]].into_iter().enumerate() {
                for (k, note) in chord.into_iter().enumerate() {
                    m.pad(i as f32 * 10.0, 13.0, hertz(note), 0.15 + 0.17 * k as f32, if k == 0 { 0.040 } else { 0.030 });
                }
            }
            let mut drops = Mix::new();
            for i in 0..30 {
                let step = (some(i, 1) * 127.99).floor();
                let pitch = hertz([72, 75, 79, 80, 84, 87][(some(i, 2) * 5.99) as usize]);
                drops.add(step * 0.3125, 0.25, 0.5, |t| (TAU * pitch * (t + 0.004 * (1.0 - (-t * 60.0).exp()))).sin() * (t * 500.0).min(1.0) * (-t * 22.0).exp() * (0.05 + 0.07 * some(i, 3)));
            }
            m.echo(&drops, 0.46875, 0.6);
            m.room(0.91, 0.8);
        }
        // Slow chords on an electric piano.
        "Pastell" => {
            for (bar, chord) in [[48, 60, 64, 67, 71], [45, 60, 64, 67, 72], [41, 57, 60, 64, 69], [43, 57, 59, 62, 65]].into_iter().cycle().take(8).enumerate() {
                for (k, note) in chord.into_iter().enumerate() {
                    for (later, soft) in [(0.0, 1.0), (2.5, 0.55)] {
                        let pitch = hertz(note);
                        m.add(bar as f32 * 5.0 + later + 0.035 * k as f32, 4.5, 0.3 + 0.1 * k as f32, |t| {
                            let tine = (TAU * pitch * t + 1.1 * (-t * 3.5).exp() * (TAU * pitch * t).sin()).sin() + 0.10 * (TAU * pitch * 7.0 * t).sin() * (-t * 14.0).exp();
                            tine * (1.0 + 0.14 * (TAU * 4.6 * t).sin()) * (t * 260.0).min(1.0) * (-t * 0.95).exp() * 0.055 * soft
                        });
                    }
                }
                let high = chord[2 + bar % 3] + 12;
                m.bell(bar as f32 * 5.0 + 1.25 + 0.625 * (bar % 3) as f32, hertz(high), 0.8, 0.65, 0.030);
            }
            m.room(0.84, 0.5);
        }
        // Machines in the dark.
        "Kod" => {
            for (i, note) in [33, 40, 45, 57].into_iter().enumerate() {
                m.drone(hertz(note), i + 7, 0.4, [0.010, 0.016, 0.026, 0.020][i]);
            }
            m.noise(29, (500.0, 1100.0), 2.5, 0.3, 0.10);
            for step in 0..128usize {
                let pitch = hertz([57, 57, 69, 57, 60, 57, 64, 57][step % 8] - if step / 32 == 2 { 4 } else { 0 });
                let open = 2.0 + 10.0 * (1.0 - swell(step * ALL / 128, 33));
                m.add(step as f32 * 0.3125, 0.28, 0.5, |t| (1..8).map(|k| (TAU * pitch * k as f32 * t).sin() / k as f32 * (-t * (6.0 + open * k as f32)).exp()).sum::<f32>() * (t * 400.0).min(1.0) * 0.060);
            }
            let mut signals = Mix::new();
            for i in 0..26 {
                let start = (some(i, 1) * 127.99).floor() * 0.3125;
                for k in 0..2 + (some(i, 2) * 5.0) as usize {
                    let pitch = 1100.0 + 1700.0 * some(i * 8 + k, 3);
                    signals.add(start + 0.06 * k as f32, 0.035, some(i, 4), |t| (TAU * pitch * t).sin() * (t * 700.0).min(1.0) * 0.050);
                }
            }
            m.echo(&signals, 0.234375, 0.5);
            m.room(0.86, 0.5);
        }
        // Rain on the window, drops on the sill and thunder far away.
        _ => {
            m.noise(11, (700.0, 1000.0), 0.5, 0.7, 0.18);
            m.noise(13, (3200.0, 4000.0), 0.5, 0.6, 0.028);
            m.noise(15, (180.0, 260.0), 0.7, 0.6, 0.26);
            for i in 0..1500 {
                let (loud, deep) = (some(i, 1).powi(4), some(i, 2) < 0.25);
                let pitch = if deep { 320.0 + 420.0 * some(i, 3) } else { 1300.0 + 2600.0 * some(i, 3) };
                let fade = if deep { 55.0 } else { 170.0 };
                m.add(anywhere(i), if deep { 0.09 } else { 0.035 }, some(i, 4), |t| (TAU * pitch * t * (1.0 - t * 2.0)).sin() * (t * 1500.0).min(1.0) * (-t * fade).exp() * (0.008 + 0.16 * loud));
            }
            for (n, (at, gain, side)) in [(9.0, 1.5, 0.3), (28.0, 0.9, 0.75)].into_iter().enumerate() {
                let mut filter = Filter::default();
                m.add(at, 8.0, side, |t| {
                    let i = (t * RATE as f32) as usize;
                    let roll = 0.35 + 0.65 * (0.5 + 0.5 * (t * 5.1 + n as f32).sin() * (t * 2.3).cos());
                    filter.pass(chance(i, 60 + n) * 2.0 - 1.0, 60.0 + 110.0 * (-t * 0.6).exp(), 0.7).0 * (t * 2.2).min(1.0) * (-t * 0.5).exp() * roll * gain
                });
            }
            m.room(0.78, 0.4);
        }
    }
    m.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Writes glimt-ljud-*.wav, to listen to.
    #[test]
    fn every_scene_has_a_sound() {
        let all: Vec<_> = std::thread::scope(|s| (0..SCENES.len()).map(|scene| s.spawn(move || make(scene))).collect::<Vec<_>>().into_iter().map(|t| t.join().unwrap()).collect());
        for (scene, wave) in all.iter().enumerate() {
            let name = SCENES[scene];
            let top = wave.iter().flatten().map(|s| s.unsigned_abs()).max().unwrap();
            assert!((3_000..32_000).contains(&top), "{name}: {top}");
            // Where the circle closes there must be no larger step than anywhere else.
            let step = |a: usize, b: usize| (0..2).map(|side| wave[a][side].abs_diff(wave[b][side])).max().unwrap();
            let largest = (1..wave.len()).map(|i| step(i - 1, i)).max().unwrap();
            assert!(step(wave.len() - 1, 0) <= largest, "{name} clicks when it starts over");
            assert!(wave.chunks(RATE).all(|second| second.iter().flatten().any(|s| s.unsigned_abs() > 150)), "{name} is never silent");
            assert!(all[..scene].iter().all(|other| other != wave), "{name} has its own sound");
            let bytes = wave.len() as u32 * 4;
            let mut file = [b"RIFF", &(bytes + 36).to_le_bytes()[..], b"WAVEfmt ", &16u32.to_le_bytes(), &1u16.to_le_bytes(), &2u16.to_le_bytes(), &(RATE as u32).to_le_bytes(), &(RATE as u32 * 4).to_le_bytes(), &4u16.to_le_bytes(), &16u16.to_le_bytes(), b"data", &bytes.to_le_bytes()].concat();
            file.extend(wave.iter().flatten().flat_map(|s| s.to_le_bytes()));
            std::fs::write(format!("glimt-ljud-{scene}.wav"), file).unwrap();
        }
    }
}
