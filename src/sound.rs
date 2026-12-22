//! The sounds of the live wallpapers. They are calculated when they are needed, so there are no sound files.

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;
use std::time::Duration;

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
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

/// A click on the wallpaper that has not been heard yet, from 0 at the left to 1 at the right.
/// How loud a film may be now, from 0 to 1. None if it should be silent.
pub fn loud() -> Option<f64> {
    (ON.load(Relaxed) && FOCUS.load(Relaxed)).then(|| VOLUME.load(Relaxed) as f64 / 10.0)
}

static TOUCH: Mutex<Option<f32>> = Mutex::new(None);

/// How fast the wallpaper is being pulled, in heights of the screen per second, and where.
static PULL: Mutex<(f32, f32)> = Mutex::new((0.0, 0.5));

pub fn touched(side: f32) {
    *TOUCH.lock().unwrap() = Some(side.clamp(0.0, 1.0));
}

pub fn pulled(speed: f32, side: f32) {
    *PULL.lock().unwrap() = (speed, side.clamp(0.0, 1.0));
}

fn wanted() -> bool {
    ON.load(Relaxed) && FOCUS.load(Relaxed)
}

/// Plays in a thread of its own for as long as the process lives. The sound takes no memory while it is quiet.
pub fn start(scene: usize) {
    std::thread::spawn(move || {
        let mut at = 0;
        loop {
            if wanted() && !stream(&make(scene), &answers(scene), &mut at) {
                std::thread::sleep(Duration::from_secs(5)); // no loudspeaker right now
            }
            std::thread::sleep(Duration::from_millis(300));
        }
    });
}

/// Plays what the pointer does on top of the sound of the scene.
struct Play<'a> {
    answers: &'a Answers,
    /// Which of the short sounds, how far it has come, and how loud it is in each ear.
    voices: Vec<(&'a [[f32; 2]], usize, [f32; 2])>,
    filters: [Filter; 2],
    rub: f32,
    /// Samples until the next grain while something is pulled.
    wait: f32,
    count: usize,
}

impl<'a> Play<'a> {
    fn new(answers: &'a Answers) -> Self {
        Play { answers, voices: vec![], filters: Default::default(), rub: 0.0, wait: 0.0, count: 0 }
    }

    fn begin(&mut self, sounds: &'a [Vec<[f32; 2]>], side: f32, gain: f32) {
        self.count += 1;
        if self.voices.len() > 14 {
            self.voices.remove(0);
        }
        let which = (chance(self.count, 71) * sounds.len() as f32) as usize % sounds.len();
        self.voices.push((&sounds[which], 0, [1.0 - 0.6 * side, 0.4 + 0.6 * side].map(|s| s * gain)));
    }

    /// Adds to `part`. `click` and `pull` are what the user has done since the last time.
    fn add(&mut self, part: &mut [[f32; 2]], click: Option<f32>, (speed, side): (f32, f32)) {
        let answers = self.answers;
        if let Some(side) = click {
            self.begin(&answers.hits, side, 0.9);
        }
        if speed > 0.05 {
            self.wait -= part.len() as f32;
            if self.wait <= 0.0 {
                self.begin(&answers.grains, side, 0.25 + 0.30 * (speed / 1.5).min(1.0));
                let each = answers.many * (0.35 + speed).min(1.6);
                self.wait = RATE as f32 / each * (0.6 + 0.8 * chance(self.count, 73));
            }
        } else {
            self.wait = 0.0;
        }
        let (low, high, loud) = answers.rub;
        let goal = (speed / 1.6).min(1.0);
        for (i, sample) in part.iter_mut().enumerate() {
            self.rub += (goal - self.rub) * 0.00025;
            if self.rub > 0.001 {
                for ear in 0..2 {
                    let hiss = chance(i + self.count * 977, 60 + ear) * 2.0 - 1.0;
                    sample[ear] += self.filters[ear].pass(hiss, low + (high - low) * self.rub, 0.9).1 * loud * self.rub * [1.0 - 0.6 * side, 0.4 + 0.6 * side][ear];
                }
            }
        }
        self.count += 1; // also the seed of the noise
        self.voices.retain_mut(|(wave, at, gain)| {
            let left = &wave[*at..];
            for (sample, add) in part.iter_mut().zip(left) {
                *sample = [sample[0] + add[0] * gain[0], sample[1] + add[1] * gain[1]];
            }
            *at += part.len();
            *at < wave.len()
        });
    }
}

/// Fades in, plays until it is not wanted, fades out and lets go of the loudspeaker. False if there was none.
fn stream(wave: &[[i16; 2]], answers: &Answers, at: &mut usize) -> bool {
    // Short parts, so that an answer is heard at once.
    const PART: usize = RATE / 50;
    const PARTS: usize = 5;
    const HEADER: u32 = size_of::<WAVEHDR>() as u32;
    let format = WAVEFORMATEX { wFormatTag: WAVE_FORMAT_PCM as u16, nChannels: 2, nSamplesPerSec: RATE as u32, nAvgBytesPerSec: RATE as u32 * 4, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
    let mut out = HWAVEOUT::default();
    let Ok(played) = (unsafe { CreateEventW(None, false, false, None) }) else { return false };
    if unsafe { waveOutOpen(Some(&mut out), WAVE_MAPPER, &format, Some(played.0 as usize), None, CALLBACK_EVENT) } != 0 {
        _ = unsafe { CloseHandle(played) };
        return false;
    }
    let mut parts = vec![[[0i16; 2]; PART]; PARTS];
    let mut headers: Vec<WAVEHDR> = parts.iter_mut().map(|part| WAVEHDR { lpData: PSTR(part.as_mut_ptr().cast()), dwBufferLength: PART as u32 * 4, ..Default::default() }).collect();
    let mut fine = headers.iter_mut().all(|header| unsafe { waveOutPrepareHeader(out, header, HEADER) } == 0);
    let (mut fade, mut loud, mut next, mut used) = (0.0f32, loudness(), 0, 0);
    let mut play = Play::new(answers);
    *TOUCH.lock().unwrap() = None; // not one from long ago
    while fine && (wanted() || fade > 0.0) {
        let mut patience = 25;
        // The driver writes the flag while this thread waits.
        while used >= headers.len() && unsafe { (&raw const headers[next].dwFlags).read_volatile() } & WHDR_DONE == 0 && patience > 0 {
            patience -= 1;
            unsafe { WaitForSingleObject(played, 100) };
        }
        if patience == 0 {
            fine = false; // unplugged
            break;
        }
        let mut mix: Vec<[f32; 2]> = (0..PART).map(|i| wave[(*at + i) % wave.len()].map(|s| s as f32 / 32_000.0)).collect();
        *at = (*at + PART) % wave.len();
        let click = TOUCH.lock().unwrap().take();
        if EFFECTS.load(Relaxed) {
            play.add(&mut mix, click, *PULL.lock().unwrap());
        }
        let step = if wanted() { 1.0 } else { -1.0 } / (1.2 * RATE as f32);
        for (sample, mixed) in parts[next].iter_mut().zip(mix) {
            fade = (fade + step).clamp(0.0, 1.0);
            loud += (loudness() - loud) * 0.001;
            *sample = mixed.map(|s| (soft(s * loud) * fade * fade * 32_000.0) as i16);
        }
        fine = unsafe { waveOutWrite(out, &mut headers[next], HEADER) } == 0;
        (next, used) = ((next + 1) % headers.len(), used + 1);
    }
    if fine {
        std::thread::sleep(Duration::from_millis(120)); // the last parts of the fade
    }
    unsafe {
        waveOutReset(out);
        headers.iter_mut().for_each(|header| _ = waveOutUnprepareHeader(out, header, HEADER));
        waveOutClose(out);
        _ = CloseHandle(played);
    }
    fine
}

/// 60 percent is what the scenes are made for, and 100 is a good deal louder.
fn loudness() -> f32 {
    (VOLUME.load(Relaxed) as f32 / 6.0).powf(1.7)
}

/// Leaves quiet sounds alone and rounds hard tops, so that nothing cracks at a high volume.
fn soft(s: f32) -> f32 {
    if s.abs() < 0.5 { s } else { s.signum() * (0.5 + 0.5 * ((s.abs() - 0.5) / 0.5).tanh()) }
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

    /// Open air, rain and surf: everything between two pitches at once, not a whistle at one of them.
    fn wide(&mut self, seed: usize, (low, high): (f32, f32), calm: f32, gain: f32) {
        for (side, channel) in self.0.iter_mut().enumerate() {
            let (mut top, mut rest, mut slope) = (Filter::default(), Filter::default(), 0.0);
            for i in ALL - RATE..2 * ALL {
                let at = i % ALL;
                let now = swell(at, seed) * 0.7 + swell(at, seed + 5 + side) * 0.3;
                let hiss = chance(at, seed * 2 + side + 500) * 2.0 - 1.0;
                slope += (hiss - slope) * 0.22; // less of the highest, as in nature
                let sample = top.pass(hiss * 0.45 + slope, high * (0.65 + 0.35 * now), 0.6).0;
                let sample = sample - rest.pass(sample, low, 0.6).0;
                if i >= ALL {
                    channel[at] += sample * gain * (calm + (1.0 - calm) * now * now);
                }
            }
        }
    }

    /// People who sing "ah" far away.
    fn choir(&mut self, at: f32, long: f32, hertz: f32, side: f32, gain: f32) {
        let many = (2800.0 / hertz).clamp(2.0, 14.0) as usize;
        let vowel = |h: f32| (-((h - 640.0) / 260.0).powi(2)).exp() + 0.55 * (-((h - 1080.0) / 240.0).powi(2)).exp() + 0.16 * (-((h - 2500.0) / 400.0).powi(2)).exp() + 0.10;
        let parts: Vec<(f32, f32)> = (1..=many).map(|k| (k as f32, vowel(hertz * k as f32) / (k as f32).sqrt())).collect();
        for (who, tune) in [0.9965f32, 1.0, 1.0042].into_iter().enumerate() {
            self.add(at, long, (side + 0.22 * (who as f32 - 1.0)).clamp(0.0, 1.0), |t| {
                let shape = (t / (long * 0.35)).min(1.0).min((long - t) / (long * 0.40));
                let turn = TAU * hertz * tune * (t + 0.00055 * (TAU * (4.3 + 0.4 * who as f32) * t).sin() / (hertz / 220.0));
                parts.iter().map(|(k, loud)| (turn * k).sin() * loud).sum::<f32>() * shape * shape * (3.0 - 2.0 * shape) * gain * 0.4
            });
        }
    }

    /// A church organ.
    fn organ(&mut self, at: f32, long: f32, hertz: f32, side: f32, gain: f32) {
        self.add(at, long, side, |t| {
            let shape = (t / 0.5).min(1.0).min((long - t) / 1.6);
            let pipes = [(0.5, 0.35), (1.0, 1.0), (2.0, 0.55), (3.0, 0.16), (4.0, 0.26), (6.0, 0.07), (8.0, 0.06)];
            pipes.into_iter().map(|(times, loud)| (TAU * hertz * times * t + 0.5 * times * (TAU * 0.31 * t).sin()).sin() * loud).sum::<f32>() * shape * shape * gain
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

/// What is heard when the user touches a scene.
struct Answers {
    /// For a click.
    hits: Vec<Vec<[f32; 2]>>,
    /// Small ones while something is pulled, and how many in a second.
    grains: Vec<Vec<[f32; 2]>>,
    many: f32,
    /// What rubs underneath: lowest and highest pitch, and how loud.
    rub: (f32, f32, f32),
}

fn answers(scene: usize) -> Answers {
    const HITS: usize = 4;
    const GRAINS: usize = 6;
    let mut m = Mix::new();
    let some = |i: usize, what: usize| chance(i, 2000 + what);
    // Every sound has some seconds of its own in the circle, and is cut out afterwards.
    let hits: Vec<(f32, usize)> = (0..HITS).map(|k| (k as f32 * 6.0, k)).collect();
    let grains: Vec<(f32, usize)> = (0..GRAINS).map(|k| (24.0 + k as f32 * 2.5, k)).collect();
    let pentatonic = |k: usize| [0, 2, 4, 7, 9, 12, 14, 16][k % 8];
    let bubble = |m: &mut Mix, at: f32, pitch: f32, side: f32, gain: f32| m.add(at, 0.18, side, |t| (TAU * pitch * t * (1.0 + 3.0 * t)).sin() * (t * 260.0).min(1.0) * (-t * 26.0).exp() * gain);
    // Something that falls into water.
    let splash = |m: &mut Mix, at: f32, pitch: f32, seed: usize, gain: f32| {
        let mut filter = Filter::default();
        m.add(at, 0.9, 0.5, |t| filter.pass(chance((t * RATE as f32) as usize, seed) * 2.0 - 1.0, pitch * (1.0 + 2.0 * (-t * 7.0).exp()), 0.7).1 * (t * 120.0).min(1.0) * (-t * 6.5).exp() * gain);
    };
    let thunder = |m: &mut Mix, at: f32, seed: usize, gain: f32| {
        let (mut body, mut crack) = (Filter::default(), Filter::default());
        m.add(at, 5.0, 0.5, |t| {
            let hiss = chance((t * RATE as f32) as usize, seed) * 2.0 - 1.0;
            let roll = 0.35 + 0.65 * (0.5 + 0.5 * (t * 6.3 + seed as f32).sin() * (t * 2.7).cos());
            body.pass(hiss, 70.0 + 190.0 * (-t * 1.1).exp(), 0.7).0 * (t * 9.0).min(1.0) * (-t * 0.75).exp() * roll * 4.5 * gain + crack.pass(hiss, 1900.0, 0.6).1 * (t * 300.0).min(1.0) * (-t * 13.0).exp() * 0.55 * gain
        });
    };
    let (room, many, rub) = match SCENES[scene] {
        "Norrsken" | "Splittrad ring" => {
            hits.iter().for_each(|&(at, k)| (0..4).for_each(|n| m.bell(at + 0.07 * n as f32, hertz(74 + pentatonic(k + n * 2)), 1.1, 0.2 + 0.2 * n as f32, 0.10)));
            grains.iter().for_each(|&(at, k)| m.bell(at, hertz(86 + pentatonic(k)), 0.5, 0.5, 0.08));
            ((0.92, 1.3), 7.0, (900.0, 3600.0, 0.10))
        }
        "Horisont" | "Dimskog" | "Dalen" | "Djungel" | "Toppar" => {
            hits.iter().for_each(|&(at, k)| (0..3).for_each(|n| m.bell(at + 0.11 * n as f32, hertz(69 + pentatonic(k * 2 + n)), 1.3, 0.3 + 0.2 * n as f32, 0.12)));
            grains.iter().for_each(|&(at, k)| m.bell(at, hertz(81 + pentatonic(k)), 0.45, 0.5, 0.06));
            ((0.88, 0.8), 4.0, (250.0, 1500.0, 0.50))
        }
        "Silke" | "Band" | "Veck" | "Pappersvågor" | "Impasto" | "Glaskulor" | "Räfflat ljus" => {
            hits.iter().for_each(|&(at, k)| [50, 57, 62, 66].into_iter().enumerate().for_each(|(n, note)| m.pluck(at + 0.05 * n as f32, hertz(note + [0, 5, -3, 7][k]), 0.8, 0.3 + 0.13 * n as f32, 0.09)));
            grains.iter().for_each(|&(at, k)| m.pluck(at, hertz(74 + pentatonic(k)), 0.35, 0.5, 0.06));
            ((0.88, 0.8), 4.0, (500.0, 2600.0, 0.42))
        }
        "Eldflugor" | "Sommaräng" | "Blomman" | "Drömträdet" | "Pixelträdgård" | "Höstdal" | "Pixelfall" | "Årstider" => {
            hits.iter().for_each(|&(at, k)| (0..5).for_each(|n| m.bell(at + 0.085 * n as f32, hertz(79 + pentatonic(k + n)), 0.35, 0.2 + 0.15 * n as f32, 0.09)));
            grains.iter().for_each(|&(at, k)| m.bell(at, hertz(91 + pentatonic(k)), 0.2, 0.5, 0.07));
            ((0.84, 0.6), 9.0, (700.0, 2400.0, 0.16))
        }
        "Rymden" | "Planeten" | "Rymdfönster" | "Pixelrymd" => {
            // A shooting star.
            for &(at, k) in &hits {
                let (top, mut filter) = (2600.0 + 500.0 * k as f32, Filter::default());
                m.add(at, 1.6, 0.5, |t| ((TAU * top * (t - 0.22 * t * t)).sin() * 0.05 + filter.pass(chance((t * RATE as f32) as usize, 90 + k) * 2.0 - 1.0, 3800.0 * (-t * 1.3).exp() + 300.0, 2.2).1 * 0.30) * (t * 30.0).min(1.0) * (-t * 2.6).exp());
            }
            grains.iter().for_each(|&(at, k)| m.bell(at, hertz(88 + pentatonic(k)), 0.6, 0.5, 0.05));
            ((0.94, 1.5), 6.0, (200.0, 1500.0, 0.28))
        }
        "Svart hål" | "Skuggan" => {
            // Space itself that gives way.
            for &(at, k) in &hits {
                m.add(at, 3.4, 0.5, |t| (TAU * (34.0 + 4.0 * k as f32) * t + 20.0 * (1.0 - (-t * 5.0).exp())).sin() * (t * 90.0).min(1.0) * (-t * 1.3).exp() * 0.60);
                m.add(at, 2.4, 0.5, |t| (1..6).map(|n| (TAU * 110.0 * n as f32 * (t + 0.03 * (-t * 4.0).exp())).sin() / n as f32).sum::<f32>() * (t * 20.0).min(1.0) * (-t * 2.4).exp() * 0.07);
            }
            grains.iter().for_each(|&(at, k)| m.organ(at, 1.8, hertz(69 + [0, 3, 7, 10, 12, 15][k]), 0.5, 0.035));
            ((0.94, 1.4), 2.6, (50.0, 380.0, 1.10))
        }
        "Neonstad" | "Stad från ovan" | "Solnedgång" => {
            for &(at, k) in &hits {
                [57, 60, 64, 69].into_iter().for_each(|note| {
                    let pitch = hertz(note + [0, -4, 3, -2][k]);
                    m.add(at, 1.4, 0.5, |t| (1..9).map(|n| (TAU * pitch * n as f32 * t).sin() / n as f32 * (-t * (2.0 + 1.5 * n as f32)).exp()).sum::<f32>() * (t * 400.0).min(1.0) * 0.08);
                });
            }
            for &(at, k) in &grains {
                let pitch = hertz(81 + [0, 3, 7, 10, 12, 15][k]);
                m.add(at, 0.4, 0.5, |t| (1..7).step_by(2).map(|n| (TAU * pitch * n as f32 * t).sin() / n as f32).sum::<f32>() * (t * 500.0).min(1.0) * (-t * 12.0).exp() * 0.08);
            }
            ((0.88, 0.9), 9.6, (300.0, 4200.0, 0.16))
        }
        "Sakura" | "Svärdet" => {
            let scale = [62, 63, 67, 69, 70, 74, 75, 79];
            hits.iter().for_each(|&(at, k)| [0, 2, 4].into_iter().enumerate().for_each(|(n, step)| m.pluck(at + 0.09 * n as f32, hertz(scale[(k + step) % 8]), 0.9, 0.35 + 0.15 * n as f32, 0.13)));
            grains.iter().for_each(|&(at, k)| m.pluck(at, hertz(scale[k] + 12), 0.4, 0.5, 0.08));
            ((0.88, 0.8), 6.0, (500.0, 1900.0, 0.22))
        }
        "Paradis" | "Bladverk" | "Pixelhav" | "Hajen" => {
            hits.iter().for_each(|&(at, k)| {
                splash(&mut m, at, 900.0 + 250.0 * k as f32, 110 + k, 0.65);
                (0..6).for_each(|n| bubble(&mut m, at + 0.12 + 0.5 * some(n + k * 9, 6), 500.0 + 900.0 * some(n + k * 9, 7), some(n, 8), 0.10));
            });
            grains.iter().for_each(|&(at, k)| splash(&mut m, at, 1500.0 + 300.0 * k as f32, 130 + k, 0.20));
            ((0.80, 0.4), 5.0, (350.0, 1900.0, 0.80))
        }
        "Lava" | "Röd skog" => {
            for &(at, k) in &hits {
                m.add(at, 0.8, 0.5, |t| (TAU * (58.0 + 9.0 * k as f32) * t * (1.0 + 1.1 * t)).sin() * (t * 70.0).min(1.0) * (-t * 5.0).exp() * 0.75);
                let mut filter = Filter::default();
                m.add(at, 1.2, 0.5, |t| filter.pass(chance((t * RATE as f32) as usize, 150 + k) * 2.0 - 1.0, 500.0, 0.6).1 * (t * 50.0).min(1.0) * (-t * 4.0).exp() * 0.45);
            }
            grains.iter().for_each(|&(at, k)| (0..4).for_each(|n| {
                let mut filter = Filter::default();
                m.add(at + 0.16 * some(k * 7 + n, 9), 0.03, some(k * 7 + n, 10), |t| filter.pass(chance((t * RATE as f32) as usize, k * 7 + n) * 2.0 - 1.0, 900.0 + 2500.0 * some(k * 7 + n, 11), 1.4).1 * (-t * 230.0).exp() * 0.9);
            }));
            ((0.84, 0.5), 9.0, (70.0, 420.0, 1.20))
        }
        "Snöstuga" | "Pixelvinter" | "Julgran" => {
            // Sleigh bells, and steps in the snow.
            hits.iter().for_each(|&(at, k)| (0..7).for_each(|n| m.bell(at + 0.055 * n as f32 + 0.02 * some(n + k * 9, 12), 2600.0 + 1500.0 * some(n + k * 9, 13), 0.12, some(n, 14), 0.06)));
            grains.iter().for_each(|&(at, k)| {
                let mut filter = Filter::default();
                m.add(at, 0.16, 0.5, |t| filter.pass(chance((t * 5200.0) as usize, 170 + k) * 2.0 - 1.0, 1500.0 + 160.0 * k as f32, 0.9).1 * (t / 0.16 * TAU / 2.0).sin() * 0.55);
            });
            ((0.80, 0.45), 6.0, (900.0, 2400.0, 0.12))
        }
        "Krom" | "Flytande guld" => {
            let drop = |m: &mut Mix, at: f32, pitch: f32, gain: f32| m.add(at, 0.6, 0.5, |t| (TAU * pitch * (t + 0.012 * (1.0 - (-t * 30.0).exp()))).sin() * (t * 300.0).min(1.0) * (-t * 9.0).exp() * gain);
            hits.iter().for_each(|&(at, k)| (0..3).for_each(|n| drop(&mut m, at + 0.13 * n as f32, hertz([68, 72, 75, 79, 80, 84][k + n % 3]), 0.28 / (n + 1) as f32)));
            grains.iter().for_each(|&(at, k)| drop(&mut m, at, hertz([80, 84, 87, 91, 92, 96][k]), 0.11));
            ((0.92, 1.1), 7.0, (200.0, 1300.0, 0.25))
        }
        "Pastell" => {
            let key = |m: &mut Mix, at: f32, pitch: f32, gain: f32| m.add(at, 2.6, 0.5, |t| ((TAU * pitch * t + 1.2 * (-t * 4.0).exp() * (TAU * pitch * t).sin()).sin() + 0.12 * (TAU * pitch * 7.0 * t).sin() * (-t * 14.0).exp()) * (t * 300.0).min(1.0) * (-t * 1.7).exp() * gain);
            hits.iter().for_each(|&(at, k)| [60, 64, 67, 71].into_iter().enumerate().for_each(|(n, note)| key(&mut m, at + 0.03 * n as f32, hertz(note + [0, 5, -3, 7][k]), 0.11)));
            grains.iter().for_each(|&(at, k)| key(&mut m, at, hertz(79 + pentatonic(k)), 0.07));
            ((0.86, 0.7), 5.0, (400.0, 1500.0, 0.14))
        }
        "Kod" | "Ögat" | "Glastangenter" | "Pixelstad" => {
            let beep = |m: &mut Mix, at: f32, pitch: f32, gain: f32| m.add(at, 0.06, 0.5, |t| ((TAU * pitch * t).sin() + 0.3 * (TAU * pitch * 3.0 * t).sin()) * (t * 900.0).min(1.0) * gain);
            hits.iter().for_each(|&(at, k)| (0..7).for_each(|n| beep(&mut m, at + 0.065 * n as f32, 700.0 + 1700.0 * some(n + k * 11, 15), 0.14)));
            grains.iter().for_each(|&(at, k)| beep(&mut m, at, 900.0 + 1900.0 * some(k, 16), 0.11));
            ((0.84, 0.5), 14.0, (1200.0, 3800.0, 0.10))
        }
        "Bläck" => {
            // A single drop in a deep bowl.
            let drop = |m: &mut Mix, at: f32, pitch: f32, gain: f32| m.add(at, 0.5, 0.5, |t| (TAU * pitch * t * (1.0 + 1.6 * t)).sin() * (t * 500.0).min(1.0) * (-t * 13.0).exp() * gain);
            hits.iter().for_each(|&(at, k)| {
                drop(&mut m, at, [420.0, 505.0, 565.0, 630.0][k], 0.40);
                drop(&mut m, at + 0.14, [840.0, 1010.0, 1130.0, 1260.0][k], 0.14);
            });
            grains.iter().for_each(|&(at, k)| drop(&mut m, at, 620.0 + 190.0 * k as f32, 0.11));
            ((0.94, 1.5), 4.0, (120.0, 640.0, 0.70))
        }
        // Lightning where you click, and wet fingers on the window.
        _ => {
            hits.iter().for_each(|&(at, k)| thunder(&mut m, at, 210 + k, 0.65));
            for &(at, k) in &grains {
                (0..3).for_each(|n| {
                    let pitch = 900.0 + 1500.0 * some(k * 5 + n, 17);
                    m.add(at + 0.07 * some(k * 5 + n, 18), 0.07, some(k * 5 + n, 19), |t| (TAU * pitch * t * (1.0 + 2.5 * t)).sin() * (t * 900.0).min(1.0) * (-t * 70.0).exp() * 0.22);
                });
            }
            ((0.78, 0.4), 13.0, (700.0, 2100.0, 0.42))
        }
    };
    m.room(room.0, room.1);
    // Cut out, with an end that fades, and made about equally loud.
    let cut = |&(at, _): &(f32, usize), long: f32, top: f32| {
        let (first, many) = ((at * RATE as f32) as usize, (long * RATE as f32) as usize);
        let wave: Vec<[f32; 2]> = (0..many).map(|i| [0, 1].map(|side| m.0[side][first + i] * (4.0 * (1.0 - i as f32 / many as f32)).min(1.0))).collect();
        let peak = wave.iter().flatten().fold(0.0f32, |top, s| top.max(s.abs())).max(1e-6);
        wave.into_iter().map(|s| s.map(|s| s * top / peak)).collect::<Vec<_>>()
    };
    Answers { hits: hits.iter().map(|h| cut(h, 5.0, 0.42)).collect(), grains: grains.iter().map(|g| cut(g, 1.6, 0.20)).collect(), many, rub }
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
                m.drone(hertz(note), i + 11, 0.0, 0.006);
            }
            m.wide(41, (500.0, 5200.0), 0.25, 0.030);
            for (i, chord) in [[62, 66, 69], [59, 66, 71], [61, 64, 69], [62, 67, 71]].into_iter().enumerate() {
                for (k, note) in chord.into_iter().enumerate() {
                    m.choir(i as f32 * 10.0, 14.0, hertz(note), 0.2 + 0.3 * k as f32, 0.030);
                }
            }
            m.room(0.91, 0.9);
        }
        // A breeze, and wind chimes when it is stronger.
        "Horisont" => {
            m.noise(3, (220.0, 750.0), 0.7, 0.25, 0.20);
            m.wide(43, (180.0, 4200.0), 0.20, 0.16);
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
            m.noise(6, (300.0, 1500.0), 3.0, 0.0, 0.06);
            for (i, chord) in [[57, 64, 71], [53, 60, 69], [55, 62, 71], [52, 59, 67]].into_iter().enumerate() {
                for (k, note) in chord.into_iter().enumerate() {
                    m.choir(i as f32 * 10.0, 15.0, hertz(note), 0.15 + 0.35 * k as f32, 0.034);
                }
            }
            for i in 0..14 {
                m.bell((i as f32 + some(i, 1)) * SECONDS as f32 / 14.0, hertz([76, 81, 83, 88, 93][(some(i, 2) * 4.99) as usize]), 1.6, some(i, 3), 0.02 + 0.03 * some(i, 4));
            }
            m.room(0.93, 1.2);
        }
        // A dark hum, and the disk that rushes past.
        "Svart hål" => {
            for (i, note) in [26, 33, 38, 39, 50].into_iter().enumerate() {
                m.drone(hertz(note), i + 5, 0.35, [0.03, 0.035, 0.04, 0.008, 0.02][i]);
            }
            // An organ in the distance that climbs as slowly as time passes there.
            for (i, chord) in [[45, 52, 57, 60, 64], [41, 53, 57, 60, 65], [48, 52, 55, 60, 67], [43, 50, 55, 59, 62]].into_iter().enumerate() {
                for (k, note) in chord.into_iter().enumerate() {
                    m.organ(i as f32 * 10.0 + 0.04 * k as f32, 11.5, hertz(note), 0.2 + 0.15 * k as f32, if k == 0 { 0.030 } else { 0.017 });
                }
                for step in 0..8 {
                    let note = chord[[2, 3, 4, 3, 2, 4, 3, 4][step]] + 12;
                    m.organ(i as f32 * 10.0 + step as f32 * 1.25, 2.6, hertz(note), 0.35 + 0.3 * (step % 2) as f32, 0.013);
                }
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
            m.wide(47, (2500.0, 7500.0), 0.2, 0.020);
            // Gulls far out.
            for i in 0..7 {
                let (at, side, pitch) = (anywhere(i), some(i, 2), 1150.0 + 350.0 * some(i, 3));
                for k in 0..2 + i % 3 {
                    let mut phase = 0.0;
                    m.add(at + 0.42 * k as f32, 0.34, side, |t| {
                        phase += TAU * pitch * (1.0 + 0.35 * (t / 0.34 * TAU / 2.0).sin() - 0.25 * t) / RATE as f32;
                        (phase.sin() + 0.5 * (2.0 * phase).sin() + 0.25 * (3.0 * phase).sin()) * (t / 0.34 * TAU / 2.0).sin().powi(2) * 0.012
                    });
                }
            }
            m.room(0.82, 0.35);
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
        // Snow that falls in a still night, and a music box with the refrain of Jingle Bells (James Pierpont, 1857). Sixteen bars are exactly as long as the sound.
        "Julgran" => {
            const BEAT: f32 = SECONDS as f32 / 64.0;
            const TUNE: [(i32, f32); 49] = [(76, 1.0), (76, 1.0), (76, 2.0), (76, 1.0), (76, 1.0), (76, 2.0), (76, 1.0), (79, 1.0), (72, 1.5), (74, 0.5), (76, 4.0), (77, 1.0), (77, 1.0), (77, 1.5), (77, 0.5), (77, 1.0), (76, 1.0), (76, 1.5), (76, 0.5), (76, 1.0), (74, 1.0), (74, 1.0), (76, 1.0), (74, 2.0), (79, 2.0),
                (76, 1.0), (76, 1.0), (76, 2.0), (76, 1.0), (76, 1.0), (76, 2.0), (76, 1.0), (79, 1.0), (72, 1.5), (74, 0.5), (76, 4.0), (77, 1.0), (77, 1.0), (77, 1.5), (77, 0.5), (77, 1.0), (76, 1.0), (76, 1.0), (76, 1.0), (79, 1.0), (79, 1.0), (77, 1.0), (74, 1.0), (72, 4.0)];
            m.noise(161, (160.0, 520.0), 1.2, 0.2, 0.10);
            let mut at = 0.0;
            for (note, long) in TUNE {
                m.bell(at * BEAT, hertz(note), 0.9, 0.45, 0.030);
                at += long;
            }
            for (bar, low) in [48, 48, 48, 48, 53, 48, 50, 43, 48, 48, 48, 48, 53, 48, 43, 48].into_iter().enumerate() {
                m.bell(bar as f32 * 4.0 * BEAT, hertz(low + 12), 1.4, 0.3, 0.018);
                m.bell((bar as f32 * 4.0 + 2.0) * BEAT, hertz(low + 19), 1.1, 0.7, 0.012);
            }
            for i in 0..128 { // sleigh bells far away
                m.bell(i as f32 * BEAT / 2.0, 3100.0 + 900.0 * some(i, 162), 0.06, 0.6, if i % 2 == 0 { 0.006 } else { 0.003 });
            }
            m.room(0.86, 0.5);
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
        // A wind that has never met anyone, and something that hums in the crystals.
        "Planeten" => {
            m.noise(55, (160.0, 520.0), 1.8, 0.2, 0.16);
            m.wide(57, (200.0, 2600.0), 0.25, 0.050);
            for (i, chord) in [[40, 52, 59, 64, 66], [36, 52, 55, 64, 67], [45, 52, 57, 60, 64], [43, 50, 59, 62, 66]].into_iter().enumerate() {
                for (k, note) in chord.into_iter().enumerate() {
                    m.pad(i as f32 * 10.0, 14.5, hertz(note), 0.15 + 0.17 * k as f32, if k == 0 { 0.045 } else { 0.026 });
                }
            }
            for i in 0..22 {
                m.bell(anywhere(i), hertz([76, 78, 83, 88, 90, 95][(some(i, 1) * 5.99) as usize]), 2.2, some(i, 2), 0.008 + 0.018 * some(i, 3));
            }
            m.room(0.94, 1.3);
        }
        // A day in July: the wind in the grass, birds, a bumblebee and a guitar.
        "Sommaräng" => {
            m.wide(67, (500.0, 6500.0), 0.15, 0.055);
            for i in 0..34 {
                let (kind, side, at) = (i % 4, some(i / 3, 2), anywhere(i / 3) + 0.9 * (i % 3) as f32);
                for k in 0..3 + kind {
                    let mut phase = 0.0;
                    let (pitch, long) = ([3400.0, 4300.0, 2700.0, 5000.0][kind] * (1.0 + 0.08 * some(i, 3)), [0.10, 0.07, 0.17, 0.05][kind]);
                    m.add(at + k as f32 * (long + 0.05), long, side, |t| {
                        phase += TAU * pitch * (1.0 + [0.20, -0.25, 0.12, 0.35][kind] * (t / long * TAU / 2.0).sin() + 0.05 * k as f32 * [1.0, -1.0, -1.5, 0.5][kind]) / RATE as f32;
                        phase.sin() * (t / long * TAU / 2.0).sin().powi(2) * (0.010 + 0.012 * some(i, 4))
                    });
                }
            }
            for (at, side) in [(5.0, 0.0), (24.0, 1.0)] {
                for ear in [0.0f32, 1.0] {
                    m.add(at, 6.0, ear, |t| {
                        let near = (-((t - 3.0) / 1.1).powi(2)).exp() * if (ear - side).abs() < 0.5 { (1.0 - t / 6.0).max(0.1) } else { (t / 6.0).max(0.1) };
                        (1..7).map(|k| (TAU * 172.0 * k as f32 * (t - 0.004 * (t - 3.0).tanh()) + 0.3 * (t * 23.0).sin()).sin() / k as f32).sum::<f32>() * near * 0.030
                    });
                }
            }
            for (bar, chord) in [[43, 50, 55, 59, 62, 67], [40, 47, 55, 59, 64, 67], [36, 48, 55, 60, 64, 67], [38, 50, 57, 62, 66, 69]].into_iter().cycle().take(8).enumerate() {
                for (k, string) in [0, 2, 3, 4, 5, 3, 4, 2].into_iter().enumerate() {
                    m.pluck(bar as f32 * 5.0 + k as f32 * 0.625 + 0.015 * some(bar * 8 + k, 5), hertz(chord[string]), 0.9, 0.42 + 0.03 * string as f32, if k == 0 { 0.060 } else { 0.040 });
                }
            }
            m.room(0.80, 0.35);
        }
        // Drops that fall into a deep bowl, and long tones under them.
        "Bläck" => {
            for (i, chord) in [[38, 53, 57, 60, 65], [34, 53, 58, 62, 65], [41, 53, 57, 60, 67], [36, 52, 55, 60, 64]].into_iter().enumerate() {
                for (k, note) in chord.into_iter().enumerate() {
                    m.pad(i as f32 * 10.0, 14.0, hertz(note), 0.2 + 0.15 * k as f32, if k == 0 { 0.045 } else { 0.030 });
                }
            }
            m.noise(71, (120.0, 330.0), 0.8, 0.3, 0.16);
            let mut drops = Mix::new();
            for i in 0..26 {
                let pitch = hertz([65, 69, 72, 74, 77, 81][(some(i, 1) * 5.99) as usize]);
                drops.add(anywhere(i), 0.5, 0.5, |t| (TAU * pitch * t * (1.0 + 0.9 * t)).sin() * (t * 500.0).min(1.0) * (-t * 12.0).exp() * (0.04 + 0.08 * some(i, 2)));
            }
            m.echo(&drops, 0.42, 0.55);
            m.room(0.94, 1.2);
        }
        // A slow heart, a low hum, and a machine that thinks far away.
        "Ögat" => {
            for (i, note) in [29, 36, 41, 48, 55].into_iter().enumerate() {
                m.drone(hertz(note), i + 5, 0.3, [0.040, 0.040, 0.032, 0.018, 0.010][i]);
            }
            for beat in 0..32 {
                for (later, gain) in [(0.0, 0.30), (0.27, 0.20)] {
                    m.add(beat as f32 * 1.25 + later, 0.35, 0.5, |t| (TAU * (44.0 + 34.0 * (-t * 26.0).exp()) * t).sin() * (t * 160.0).min(1.0) * (-t * 13.0).exp() * gain);
                }
            }
            let mut signals = Mix::new();
            for i in 0..18 {
                let (at, pitch) = (anywhere(i), hertz([77, 80, 84, 89][(some(i, 1) * 3.99) as usize]));
                (0..3).for_each(|k| signals.add(at + 0.09 * k as f32, 0.07, some(i, 2), |t| (TAU * pitch * t).sin() * (t * 500.0).min(1.0) * (-t * 30.0).exp() * 0.045));
            }
            m.echo(&signals, 0.42, 0.6);
            m.room(0.92, 1.0);
        }
        // A music box that opens with the petals, over soft voices and a breeze.
        "Blomman" => {
            m.wide(77, (300.0, 3400.0), 0.22, 0.06);
            for (i, chord) in [[53, 60, 65, 69], [50, 57, 65, 69], [46, 58, 65, 70], [48, 60, 64, 70]].into_iter().enumerate() {
                for (k, note) in chord.into_iter().enumerate() {
                    m.choir(i as f32 * 10.0, 14.0, hertz(note), 0.2 + 0.2 * k as f32, 0.026);
                }
                for k in 0..10 {
                    let note = chord[1 + (some(i * 13 + k, 1) * 2.99) as usize] + if some(i * 13 + k, 2) > 0.5 { 24 } else { 12 };
                    m.bell(i as f32 * 10.0 + k as f32 + 0.5 * (some(i * 13 + k, 3) > 0.7) as u8 as f32, hertz(note), 0.8, 0.25 + 0.5 * some(i * 13 + k, 4), 0.050);
                }
            }
            m.room(0.91, 0.9);
        }
        // Morning among the spruces: a faint wind high up, a cuckoo, and a woodpecker now and then.
        "Dimskog" => {
            m.wide(73, (260.0, 3000.0), 0.20, 0.12);
            for (at, gain) in [(4.0, 0.030), (5.7, 0.030), (7.4, 0.028), (25.0, 0.016), (26.7, 0.016)] {
                for (later, pitch, long) in [(0.0, 660.0, 0.22), (0.42, 524.0, 0.34)] {
                    m.add(at + later, long, 0.30, |t| ((TAU * pitch * t).sin() + 0.12 * (TAU * 2.0 * pitch * t).sin()) * (t / long * TAU / 2.0).sin().powf(0.7) * gain);
                }
            }
            for at in [14.0, 33.0] {
                for k in 0..13 {
                    m.add(at + 0.052 * k as f32, 0.05, 0.78, |t| ((TAU * 1150.0 * t).sin() + 0.6 * (TAU * 1870.0 * t).sin()) * (t * 2000.0).min(1.0) * (-t * 95.0).exp() * 0.055 * (1.0 - 0.05 * k as f32));
                }
            }
            for i in 0..18 {
                let (at, side) = (anywhere(i), some(i, 2));
                for k in 0..2 + i % 4 {
                    let (mut phase, pitch) = (0.0, 2900.0 + 1500.0 * some(i, 3) - 130.0 * k as f32);
                    m.add(at + 0.17 * k as f32, 0.12, side, |t| {
                        phase += TAU * pitch * (1.0 - 0.18 * (t / 0.12 * TAU / 2.0).sin()) / RATE as f32;
                        phase.sin() * (t / 0.12 * TAU / 2.0).sin().powi(2) * 0.012
                    });
                }
            }
            for (i, chord) in [[50, 57, 64], [47, 54, 62], [43, 55, 62], [45, 57, 61]].into_iter().enumerate() {
                for (k, note) in chord.into_iter().enumerate() {
                    m.pad(i as f32 * 10.0, 14.0, hertz(note), 0.25 + 0.25 * k as f32, 0.016);
                }
            }
            m.room(0.90, 0.9);
        }
        // Keys that somebody presses far away, and a hum from the glass.
        "Glastangenter" => {
            for (i, note) in [40, 47, 52, 59].into_iter().enumerate() {
                m.drone(hertz(note), i + 31, 0.3, [0.030, 0.026, 0.020, 0.012][i]);
            }
            for i in 0..120 {
                let mut filter = Filter::default();
                m.add(anywhere(i), 0.05, some(i, 1), |t| filter.pass(chance((t * RATE as f32) as usize, 300 + i) * 2.0 - 1.0, 1400.0 + 1200.0 * some(i, 2), 1.2).1 * (-t * 130.0).exp() * 0.20);
            }
            for i in 0..22 {
                m.bell(anywhere(i + 200), hertz([76, 78, 83, 85, 88, 90][(some(i, 3) * 5.99) as usize]), 1.0, some(i, 4), 0.045);
            }
            m.room(0.90, 0.9);
        }
        // Slow chords that fold into each other, deep and soft.
        "Veck" => {
            for (i, chord) in [[36, 55, 60, 63, 67], [32, 51, 56, 60, 63], [39, 55, 58, 63, 67], [34, 53, 58, 62, 65]].into_iter().enumerate() {
                for (k, note) in chord.into_iter().enumerate() {
                    m.pad(i as f32 * 10.0, 16.0, hertz(note), 0.15 + 0.17 * k as f32, if k == 0 { 0.040 } else { 0.045 });
                }
            }
            m.drone(hertz(24), 71, 0.5, 0.025);
            m.room(0.92, 0.9);
        }
        // Wind through a valley in the evening, and a bird far off.
        "Dalen" => {
            m.wide(81, (250.0, 2200.0), 0.35, 0.18);
            m.noise(82, (90.0, 400.0), 0.6, 0.4, 0.16);
            for (i, chord) in [[41, 60, 65, 69], [38, 57, 62, 69], [43, 59, 62, 67], [41, 60, 64, 67]].into_iter().enumerate() {
                chord.into_iter().enumerate().for_each(|(k, note)| m.pad(i as f32 * 10.0, 14.0, hertz(note), 0.2 + 0.2 * k as f32, 0.028));
            }
            for i in 0..9 {
                let at = anywhere(i + 400);
                for n in 0..3 {
                    m.bell(at + n as f32 * 0.18, hertz([84, 86, 88][n]), 0.4, some(i, 5), 0.025);
                }
            }
            m.room(0.88, 0.7);
        }
        // Paper that rustles, and a slow warm tune.
        "Pappersvågor" => {
            m.noise(91, (1500.0, 7000.0), 0.8, 0.5, 0.05);
            for (i, chord) in [[45, 64, 69, 72], [41, 60, 65, 69], [43, 62, 67, 71], [40, 59, 64, 67]].into_iter().enumerate() {
                chord.into_iter().enumerate().for_each(|(k, note)| m.pad(i as f32 * 10.0, 13.0, hertz(note), 0.2 + 0.2 * k as f32, 0.034));
            }
            m.room(0.86, 0.7);
        }
        // A small tune in square notes over crickets at night.
        "Pixelträdgård" => {
            m.noise(92, (4000.0, 9000.0), 0.9, 0.2, 0.05);
            for i in 0..40 {
                let note = [72, 74, 76, 79, 81, 84][(some(i, 7) * 5.99) as usize];
                m.add(i as f32 * SECONDS as f32 / 40.0, 0.5, some(i, 8), move |t| (TAU * hertz(note) * t).sin().signum() * (-t * 7.0).exp() * 0.035);
            }
            m.drone(hertz(48), 93, 0.6, 0.02);
            m.room(0.7, 0.4);
        }
        // The city far below: traffic, and a slow tune in soft square notes.
        "Pixelstad" => {
            m.noise(111, (90.0, 420.0), 0.8, 0.45, 0.30);
            for (i, chord) in [[45, 60, 64, 67], [41, 57, 60, 64], [48, 55, 60, 64], [43, 55, 59, 62]].into_iter().enumerate() {
                chord.into_iter().enumerate().for_each(|(k, note)| m.pad(i as f32 * 10.0, 14.0, hertz(note), 0.2 + 0.2 * k as f32, 0.030));
                for step in 0..16 {
                    let (note, gain) = (chord[1 + (step * 5 + i) % 3] + 12, 0.016 + 0.012 * some(i * 16 + step, 112));
                    m.add(i as f32 * 10.0 + step as f32 * 0.625, 0.5, 0.2 + 0.6 * some(step, 113), move |t| ((TAU * hertz(note) * t).sin() * 4.0).clamp(-1.0, 1.0) * (t * 200.0).min(1.0) * (-t * 6.0).exp() * gain);
                }
            }
            m.room(0.85, 0.6);
        }
        // Waves that roll in and out, with a few high square notes over them.
        "Pixelhav" => {
            for i in 0..8 {
                let mut wave = Filter::default();
                m.add((i as f32 + 0.3 * some(i, 121)) * SECONDS as f32 / 8.0, 6.5, 0.3 + 0.4 * some(i, 122), |t| {
                    let rise = (t / 2.6).min(1.0).powi(2) * (-(t - 2.6).max(0.0) * 0.9).exp();
                    wave.pass(chance((t * RATE as f32) as usize, 410 + i) * 2.0 - 1.0, 260.0 + 900.0 * rise, 0.6).0 * rise * 0.62
                });
            }
            m.wide(123, (300.0, 2400.0), 0.3, 0.05);
            for i in 0..20 {
                let note = [69, 72, 74, 76, 79, 81][(some(i, 124) * 5.99) as usize];
                m.add(i as f32 * SECONDS as f32 / 20.0 + 0.25, 0.9, some(i, 125), move |t| (TAU * hertz(note) * t).sin().signum() * (t * 90.0).min(1.0) * (-t * 4.5).exp() * 0.018);
            }
            m.room(0.86, 0.6);
        }
        // Deep water that hums, and bubbles that rise now and then.
        "Hajen" => {
            for (i, note) in [31, 38, 43].into_iter().enumerate() {
                m.drone(hertz(note), i + 141, 0.8, [0.05, 0.03, 0.02][i]);
            }
            m.wide(142, (120.0, 700.0), 0.6, 0.04);
            for i in 0..24 {
                let (at, side, low) = (anywhere(i + 760), some(i, 143), 380.0 + 500.0 * some(i, 144));
                (0..1 + (some(i, 145) * 3.0) as usize).for_each(|n| m.add(at + 0.11 * n as f32, 0.2, side, move |t| (TAU * (low * t + 2600.0 * t * t)).sin() * (t * 400.0).min(1.0) * (-t * 26.0).exp() * 0.05));
            }
            m.room(0.92, 0.9);
        }
        // A hum from far away, and signals that nobody has answered yet.
        "Pixelrymd" => {
            for (i, note) in [33, 45, 52, 59, 64].into_iter().enumerate() {
                m.drone(hertz(note), i + 131, 0.35, [0.045, 0.030, 0.022, 0.016, 0.010][i]);
            }
            for i in 0..14 {
                let (at, side, note) = (anywhere(i + 700), some(i, 132), [76, 81, 83, 88, 93][(some(i, 133) * 4.99) as usize]);
                (0..3).for_each(|n| m.add(at + 0.16 * n as f32, 0.12, side, move |t| (TAU * hertz(note + 5 * n) * t).sin().signum() * (t * 300.0).min(1.0) * (-t * 22.0).exp() * 0.022));
            }
            m.room(0.95, 1.3);
        }
        // Wind over the snow, and a music box.
        "Pixelvinter" => {
            m.noise(141, (260.0, 900.0), 1.6, 0.2, 0.20);
            m.wide(142, (500.0, 4200.0), 0.3, 0.035);
            for i in 0..32 {
                let note = [72, 76, 79, 83, 79, 76, 74, 77, 81, 84, 81, 77, 71, 74, 79, 83][i % 16];
                m.add(i as f32 * SECONDS as f32 / 32.0, 1.1, 0.25 + 0.5 * some(i, 143), move |t| ((TAU * hertz(note) * t).sin() + 0.4 * (TAU * hertz(note) * t).sin().signum()) * (t * 400.0).min(1.0) * (-t * 3.4).exp() * 0.026);
            }
            m.room(0.90, 0.9);
        }
        // Falling water, birds, and a bright tune.
        "Pixelfall" => {
            m.noise(151, (500.0, 2600.0), 0.6, 0.65, 0.24);
            m.wide(152, (250.0, 6000.0), 0.6, 0.10);
            for i in 0..26 {
                let (at, high) = (anywhere(i + 900), 2300.0 + 1500.0 * some(i, 153));
                (0..3).for_each(|n| m.add(at + 0.11 * n as f32, 0.09, some(i, 154), move |t| (TAU * (high + 2600.0 * t * (n as f32 - 1.0)) * t).sin() * (t * 12.0).min(1.0) * (1.0 - t / 0.09).max(0.0) * 0.030));
            }
            for i in 0..32 {
                let note = [67, 71, 74, 79, 76, 74, 71, 69][(i * 3 + i / 8) % 8] + 12 * (i as i32 / 16 % 2);
                m.add(i as f32 * SECONDS as f32 / 32.0, 0.6, some(i, 155), move |t| (TAU * hertz(note) * t).sin().signum() * (t * 200.0).min(1.0) * (-t * 6.5).exp() * 0.016);
            }
            m.room(0.8, 0.5);
        }
        // A quiet room with glass in the windows: soft, cold chords and a light hum.
        "Räfflat ljus" => {
            m.noise(161, (120.0, 380.0), 1.2, 0.6, 0.10);
            for (i, chord) in [[45, 57, 64, 71], [43, 55, 62, 69], [41, 57, 60, 67], [40, 55, 62, 67]].into_iter().enumerate() {
                chord.into_iter().enumerate().for_each(|(k, note)| m.pad(i as f32 * 10.0, 15.0, hertz(note), 0.15 + 0.22 * k as f32, if k == 0 { 0.030 } else { 0.040 }));
                (0..3).for_each(|k| m.bell(i as f32 * 10.0 + 2.5 + 2.8 * k as f32, hertz(chord[1 + k] + 12), 1.6, 0.3 + 0.2 * k as f32, 0.030));
            }
            m.room(0.92, 1.0);
        }
        // Birds, insects and dripping leaves in the morning mist.
        "Djungel" => {
            m.wide(94, (400.0, 3000.0), 0.4, 0.10);
            m.noise(95, (3000.0, 8000.0), 0.85, 0.3, 0.06);
            for i in 0..30 {
                let at = anywhere(i + 500);
                (0..2).for_each(|n| m.bell(at + n as f32 * 0.09, hertz([86, 89, 91, 93][(some(i, 9) * 3.99) as usize] + 2 * n as i32), 0.25, some(i, 10), 0.03));
            }
            m.room(0.9, 0.8);
        }
        // A cello-like pad that moves like the paint.
        "Impasto" => {
            for (i, chord) in [[38, 57, 62, 65], [43, 55, 62, 67], [41, 57, 60, 65], [36, 55, 60, 64]].into_iter().enumerate() {
                chord.into_iter().enumerate().for_each(|(k, note)| m.pad(i as f32 * 10.0, 15.0, hertz(note), 0.15 + 0.22 * k as f32, 0.040));
            }
            m.drone(hertz(26), 96, 0.5, 0.02);
            m.room(0.9, 0.85);
        }
        // Wind through dry leaves, and a soft guitar.
        "Höstdal" => {
            m.wide(97, (300.0, 4000.0), 0.45, 0.20);
            for i in 0..24 {
                m.pluck(anywhere(i + 600), hertz([52, 55, 57, 59, 62, 64][(some(i, 11) * 5.99) as usize]), 1.2, some(i, 12), 0.06);
            }
            m.room(0.85, 0.6);
        }
        // The year in forty seconds: birds, crickets, leaves that blow along the ground, and frost that rings.
        "Årstider" => {
            m.wide(171, (260.0, 3600.0), 0.35, 0.10);
            for (season, chord) in [[43, 59, 62, 67], [48, 60, 64, 67], [45, 57, 60, 64], [40, 55, 59, 64]].into_iter().enumerate() {
                for (k, note) in chord.into_iter().enumerate() {
                    m.pad(season as f32 * 10.0, 12.5, hertz(note), 0.15 + 0.23 * k as f32, if k == 0 { 0.040 } else { 0.028 });
                }
            }
            for i in 0..14 {
                let (at, side, pitch) = (0.5 + 8.5 * some(i, 1), some(i, 2), 2900.0 + 1900.0 * some(i, 3));
                for k in 0..2 + i % 3 {
                    let mut phase = 0.0;
                    m.add(at + 0.14 * k as f32, 0.09, side, |t| {
                        let bow = (t / 0.09 * TAU / 2.0).sin();
                        phase += TAU * pitch * (1.0 + 0.18 * bow) / RATE as f32;
                        phase.sin() * bow * bow * 0.020
                    });
                }
            }
            for (who, (pitch, side)) in [(4300.0, 0.25), (4650.0, 0.75)].into_iter().enumerate() {
                for n in 0..13 {
                    m.add(10.4 + 0.72 * n as f32 + 0.1 * some(n, 20 + who), 0.128, side, |t| (TAU * pitch * t).sin() * ((t / 0.032).fract() * TAU / 2.0).sin().powi(2) * 0.024);
                }
            }
            for i in 0..90 {
                let mut filter = Filter::default();
                m.add(20.0 + 9.5 * some(i, 30), 0.05 + 0.05 * some(i, 31), some(i, 32), |t| filter.pass(chance((t * RATE as f32) as usize, 700 + i) * 2.0 - 1.0, 1500.0 + 2600.0 * some(i, 33), 0.9).1 * (-t * 60.0).exp() * 0.16);
            }
            for i in 0..12 {
                m.bell(30.4 + 9.0 * some(i, 40), hertz([88, 91, 95, 100, 103][(some(i, 41) * 4.99) as usize]), 1.1, some(i, 42), 0.022);
            }
            m.room(0.86, 0.6);
        }
        // A slow synth line under the setting sun.
        "Solnedgång" => {
            for (i, chord) in [[33, 57, 60, 64], [29, 57, 60, 65], [31, 55, 59, 62], [28, 55, 59, 64]].into_iter().enumerate() {
                chord.into_iter().enumerate().for_each(|(k, note)| m.pad(i as f32 * 10.0, 11.0, hertz(note), 0.1 + 0.25 * k as f32, 0.042));
            }
            m.drone(hertz(45), 98, 0.4, 0.02);
            m.room(0.8, 0.6);
        }
        // Cold wind high up, and the snow that creaks.
        "Toppar" => {
            m.wide(99, (150.0, 1800.0), 0.3, 0.26);
            m.noise(100, (60.0, 300.0), 0.5, 0.5, 0.16);
            for i in 0..8 {
                m.bell(anywhere(i + 700), hertz([79, 83, 86][(some(i, 13) * 2.99) as usize]), 2.0, some(i, 14), 0.03);
            }
            m.room(0.95, 0.9);
        }
        // Glass that sings softly, and lights that hum.
        "Glaskulor" => {
            for (i, note) in [43, 50, 55, 62].into_iter().enumerate() {
                m.drone(hertz(note), i + 101, 0.4, [0.028, 0.022, 0.016, 0.010][i]);
            }
            for i in 0..18 {
                m.bell(anywhere(i + 800), hertz([79, 81, 86, 88, 91][(some(i, 15) * 4.99) as usize]), 1.6, some(i, 16), 0.04);
            }
            m.room(0.92, 0.9);
        }
        // Rain on asphalt, and a car that passes in the wet.
        "Regnväg" => {
            m.wide(61, (900.0, 9000.0), 0.75, 0.30);
            m.noise(62, (120.0, 300.0), 0.7, 0.5, 0.35);
            for (n, at) in [4.0, 19.0, 31.0].into_iter().enumerate() {
                let mut filter = Filter::default();
                m.add(at, 7.0, [0.3, 0.7, 0.5][n], |t| filter.pass(chance((t * RATE as f32) as usize, 320 + n) * 2.0 - 1.0, 700.0 + 900.0 * (t / 7.0 * TAU / 2.0).sin(), 0.7).1 * (t / 7.0 * TAU / 2.0).sin().powi(4) * 0.42);
            }
            for (i, chord) in [[45, 60, 64], [41, 57, 64], [43, 59, 62], [45, 60, 67]].into_iter().enumerate() {
                chord.into_iter().enumerate().for_each(|(k, note)| m.pad(i as f32 * 10.0, 14.0, hertz(note), 0.2 + 0.3 * k as f32, 0.030));
            }
            m.room(0.84, 0.5);
        }
        // The traffic from the thirtieth floor.
        "Stad från ovan" => {
            m.noise(63, (70.0, 210.0), 0.7, 0.55, 0.70);
            m.wide(64, (200.0, 2600.0), 0.35, 0.14);
            for (i, chord) in [[41, 60, 64, 67], [45, 59, 64, 69], [38, 57, 62, 65], [43, 59, 62, 69]].into_iter().enumerate() {
                chord.into_iter().enumerate().for_each(|(k, note)| m.pad(i as f32 * 10.0, 15.0, hertz(note), 0.15 + 0.23 * k as f32, 0.040));
            }
            for i in 0..7 {
                let pitch = [392.0, 440.0, 349.0][i % 3];
                m.add(anywhere(i + 40), 0.35, some(i, 5), |t| ((TAU * pitch * t).sin() + (TAU * pitch * 1.26 * t).sin()) * (t / 0.35 * TAU / 2.0).sin() * 0.010);
            }
            m.room(0.91, 1.0);
        }
        // A jungle: drops, birds and leaves.
        "Bladverk" => {
            m.wide(65, (400.0, 6000.0), 0.25, 0.13);
            m.noise(66, (300.0, 800.0), 0.7, 0.3, 0.10);
            for i in 0..90 {
                let pitch = 700.0 + 1500.0 * some(i, 6);
                m.add(anywhere(i + 60), 0.12, some(i, 7), |t| (TAU * pitch * t * (1.0 + 2.5 * t)).sin() * (t * 500.0).min(1.0) * (-t * 45.0).exp() * 0.09);
            }
            for i in 0..16 {
                let (at, pitch, side) = (anywhere(i + 160), 1900.0 + 1600.0 * some(i, 8), some(i, 9));
                for n in 0..2 + (some(i, 10) * 4.0) as usize {
                    m.add(at + 0.19 * n as f32, 0.13, side, |t| (TAU * (pitch * t + 900.0 * t * t)).sin() * (t / 0.13 * TAU / 2.0).sin().powi(2) * 0.030);
                }
            }
            m.room(0.86, 0.8);
        }
        // Inside a space ship, with the machines in the wall.
        "Rymdfönster" => {
            m.noise(67, (90.0, 170.0), 0.9, 0.7, 0.60);
            for (i, note) in [31, 43, 50, 55].into_iter().enumerate() {
                m.drone(hertz(note), i + 41, 0.5, [0.050, 0.030, 0.018, 0.012][i]);
            }
            for (i, chord) in [[55, 62, 69], [52, 59, 67], [48, 60, 67], [50, 57, 66]].into_iter().enumerate() {
                chord.into_iter().enumerate().for_each(|(k, note)| m.choir(i as f32 * 10.0, 15.0, hertz(note), 0.2 + 0.3 * k as f32, 0.026));
            }
            for i in 0..8 {
                m.add(2.5 + 5.0 * i as f32, 0.09, 0.8, |t| (TAU * 1318.0 * t).sin() * (t * 400.0).min(1.0) * 0.016);
            }
            m.room(0.92, 1.0);
        }
        // Wind between the trunks, and something low that waits.
        "Röd skog" => {
            m.noise(68, (140.0, 520.0), 1.4, 0.2, 0.36);
            m.wide(69, (300.0, 3200.0), 0.2, 0.10);
            for (i, note) in [28, 35, 40, 43].into_iter().enumerate() {
                m.drone(hertz(note), i + 51, 0.15, [0.050, 0.034, 0.024, 0.014][i]);
            }
            for (i, note) in [64, 63, 59, 60, 64, 67].into_iter().enumerate() {
                m.pad(i as f32 * 6.6, 9.0, hertz(note), 0.3 + 0.08 * i as f32, 0.026);
            }
            m.crackle(60, 330, 0.35);
            m.room(0.92, 1.1);
        }
        // A harp under the tree.
        "Drömträdet" => {
            for (i, chord) in [[48, 60, 64, 67, 71], [45, 57, 64, 67, 72], [41, 57, 60, 65, 69], [43, 59, 62, 67, 74]].into_iter().enumerate() {
                m.pad(i as f32 * 10.0, 15.0, hertz(chord[0]), 0.5, 0.040);
                for step in 0..12 {
                    let note = chord[1 + [0, 1, 2, 3, 2, 1][step % 6]] + if step >= 6 { 12 } else { 0 };
                    m.pluck(i as f32 * 10.0 + step as f32 * 0.8, hertz(note), 1.0, 0.25 + 0.5 * some(i * 12 + step, 11), 0.060);
                }
            }
            m.wide(70, (400.0, 4200.0), 0.2, 0.05);
            for i in 0..18 {
                m.bell(anywhere(i + 80), hertz([84, 86, 88, 91, 93, 96][(some(i, 12) * 5.99) as usize]), 0.8, some(i, 13), 0.022);
            }
            m.room(0.90, 0.9);
        }
        // Long soft strings that cross each other.
        "Band" => {
            for (i, note) in [50, 57, 62, 66, 69, 73, 69, 64].into_iter().enumerate() {
                m.pad(i as f32 * 5.0, 12.0, hertz(note), if i % 2 == 0 { 0.2 } else { 0.8 }, 0.055);
            }
            for (i, note) in [38, 43].into_iter().enumerate() {
                m.drone(hertz(note), i + 61, 0.2, 0.030);
            }
            m.noise(71, (600.0, 1800.0), 1.2, 0.1, 0.045);
            m.room(0.91, 1.0);
        }
        // Slow metal, as from a singing bowl.
        "Flytande guld" => {
            for i in 0..8 {
                m.bell(i as f32 * 5.0, hertz([45, 52, 50, 57, 45, 54, 49, 57][i]), 3.2, 0.3 + 0.4 * some(i, 14), 0.10);
                m.bell(i as f32 * 5.0 + 2.5, hertz([69, 73, 76, 78][i % 4]), 1.8, some(i, 15), 0.030);
            }
            for (i, note) in [33, 45, 52].into_iter().enumerate() {
                m.drone(hertz(note), i + 71, 0.3, [0.034, 0.024, 0.012][i]);
            }
            m.noise(72, (180.0, 420.0), 1.6, 0.2, 0.12);
            m.room(0.94, 1.3);
        }
        // Pieces of glass that float.
        "Splittrad ring" => {
            for i in 0..60 {
                m.bell(anywhere(i + 120), hertz([81, 84, 88, 91, 95, 96, 100][(some(i, 16) * 6.99) as usize]), 0.7 + some(i, 17), some(i, 18), 0.010 + 0.030 * some(i, 19));
            }
            for (i, note) in [36, 48, 55, 59].into_iter().enumerate() {
                m.drone(hertz(note), i + 81, 0.2, [0.044, 0.028, 0.020, 0.010][i]);
            }
            m.noise(73, (1200.0, 3200.0), 2.5, 0.0, 0.05);
            m.room(0.94, 1.4);
        }
        // A flute in the evening, and a drum far away.
        "Svärdet" => {
            m.noise(74, (200.0, 560.0), 0.8, 0.3, 0.12);
            for (at, long, note) in [(1.0, 3.6, 74), (5.0, 2.0, 75), (7.2, 4.2, 70), (14.0, 3.0, 69), (17.4, 4.6, 67), (25.0, 3.2, 74), (28.6, 1.6, 79), (30.4, 4.8, 75)] {
                let mut filter = Filter::default();
                m.add(at, long, 0.45, |t| {
                    let shape = (t * 3.0).min(1.0) * ((long - t) * 1.6).min(1.0);
                    let pitch = hertz(note) * (t - 0.03 * (-t * 9.0).exp()) + 1.1 * (TAU * 5.0 * t).sin() * (t / 1.5).min(1.0);
                    let breath = filter.pass(chance((t * RATE as f32) as usize, 340) * 2.0 - 1.0, hertz(note) * 2.0, 2.0).1;
                    ((TAU * pitch).sin() + 0.25 * (TAU * 2.0 * pitch).sin() + 0.30 * breath) * shape * 0.075
                });
            }
            for at in [0.0, 10.0, 20.0, 30.0, 31.2] {
                m.add(at, 1.8, 0.5, |t| (TAU * (62.0 * t + 1.6 * (1.0 - (-t * 18.0).exp()))).sin() * (t * 300.0).min(1.0) * (-t * 3.2).exp() * 0.40);
            }
            m.drone(hertz(38), 91, 0.4, 0.030);
            m.room(0.92, 1.1);
        }
        // Hardly anything at all, and a heart.
        "Skuggan" => {
            for (i, note) in [24, 31, 36, 37].into_iter().enumerate() {
                m.drone(hertz(note), i + 101, 0.3, [0.060, 0.044, 0.020, 0.007][i]);
            }
            m.noise(75, (80.0, 240.0), 1.0, 0.3, 0.40);
            for beat in 0..25 {
                for (later, gain) in [(0.0, 0.20), (0.28, 0.13)] {
                    m.add(beat as f32 * 1.6 + later, 0.4, 0.5, |t| (TAU * 46.0 * t * (1.0 - 0.3 * t)).sin() * (t * 80.0).min(1.0) * (-t * 11.0).exp() * gain);
                }
            }
            for (i, note) in [60, 59, 55, 56].into_iter().enumerate() {
                m.choir(i as f32 * 10.0, 12.0, hertz(note), 0.3 + 0.13 * i as f32, 0.026);
            }
            m.room(0.94, 1.3);
        }
        // Rain on the window, drops on the sill and thunder far away.
        _ => {
            m.wide(11, (350.0, 9000.0), 0.70, 0.15);
            m.wide(13, (90.0, 900.0), 0.60, 0.16);
            m.noise(15, (180.0, 260.0), 0.7, 0.6, 0.10);
            for i in 0..2600 {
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

    /// Every scene answers a click at once, sounds different while it is pulled, and is quiet again afterwards.
    #[test]
    fn every_scene_answers() {
        std::thread::scope(|s| (0..SCENES.len()).for_each(|scene| _ = s.spawn(move || {
            let (name, answers) = (SCENES[scene], answers(scene));
            let mut play = Play::new(&answers);
            let mut loudest = |parts: usize, click: Option<f32>, pull: (f32, f32)| {
                let mut top = 0.0f32;
                for i in 0..parts {
                    let mut part = [[0.0; 2]; RATE / 50];
                    play.add(&mut part, click.filter(|_| i == 0), pull);
                    top = part.iter().flatten().fold(top, |top, s| top.max(s.abs()));
                }
                top
            };
            assert_eq!(loudest(5, None, (0.0, 0.5)), 0.0);
            let (click, _) = (loudest(8, Some(0.5), (0.0, 0.5)), loudest(400, None, (0.0, 0.5)));
            assert!((0.02..0.9).contains(&click), "{name} answers a click: {click}");
            let pull = loudest(50, None, (1.2, 0.2));
            assert!((0.02..1.0).contains(&pull), "{name} answers when it is pulled: {pull}");
            loudest(400, None, (0.0, 0.5));
            assert!(loudest(5, None, (0.0, 0.5)) < 0.001, "{name} falls silent");
        })));
        assert!(soft(0.3) == 0.3 && soft(5.0) <= 1.0 && soft(-5.0) >= -1.0);
    }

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
