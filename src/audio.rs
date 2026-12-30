//! System-audio analysis: captures whatever the PC is playing (WASAPI loopback),
//! and derives a 16-band spectrum, loudness, beats and tempo.
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use std::f32::consts::PI;
use std::sync::{Mutex, Once, OnceLock};
use std::time::Instant;

pub const BANDS: usize = 16;
/// Rhythm ranges: sub-bass, bass, low-mid, mid, upper-mid, presence, treble, air.
pub const RANGES: usize = 8;
const N: usize = 1024;
const HOP: usize = 512;

#[derive(Clone, Copy)]
pub struct Snapshot {
    /// Per-band level, 0..1 (auto-gained), low to high frequency.
    pub bands: [f32; BANDS],
    /// Rhythm level of eight ranges from sub-bass to air. Each sits low at its own average
    /// loudness, jumps to the top on a hit in that range and falls back before the next beat.
    pub rhythm: [f32; RANGES],
    /// Overall loudness 0..1.
    pub level: f32,
    /// Bass energy 0..1.
    pub bass: f32,
    /// Counts up by one on every detected hit (drum or strong note).
    pub beats: u64,
    /// Seconds since the last detected hit.
    pub since_hit: f32,
    /// Estimated tempo, 0 when unknown.
    pub bpm: f32,
    /// Length of one beat in seconds once the tempo is locked, else 0.
    pub period: f32,
    /// Beats counted on the locked tempo grid.
    pub grid: u64,
    /// Seconds since the last beat of the tempo grid.
    pub since_beat: f32,
    /// False when nothing is playing (or capture is unavailable).
    pub playing: bool,
}

impl Snapshot {
    /// Beat number and position inside the beat (0..1), `ahead` seconds from now. Follows
    /// the locked tempo when there is one - so lights can be sent early and land on the
    /// beat - and falls back to the raw hits otherwise.
    /// Rhythm level at a point on the spectrum: 0 = deepest bass, 1 = highest treble.
    pub fn range(&self, p: f32) -> f32 {
        let x = p.clamp(0.0, 1.0) * (RANGES - 1) as f32;
        let i = (x as usize).min(RANGES - 2);
        self.rhythm[i] + (self.rhythm[i + 1] - self.rhythm[i]) * (x - i as f32)
    }

    pub fn beat(&self, ahead: f32) -> (u64, f32) {
        if self.period > 0.0 {
            let x = (self.since_beat + ahead) / self.period;
            (self.grid + x.floor() as u64, x.fract())
        } else {
            (self.beats, (self.since_hit / 0.5).min(1.0))
        }
    }
}

struct Shared {
    snap: Snapshot,
    updated: Instant,
    error: Option<String>,
}

static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();
static START: Once = Once::new();

fn shared() -> &'static Mutex<Shared> {
    SHARED.get_or_init(|| {
        Mutex::new(Shared {
            snap: Snapshot { bands: [0.0; BANDS], rhythm: [0.0; RANGES], level: 0.0, bass: 0.0, beats: 0, since_hit: 9.0, bpm: 0.0, period: 0.0, grid: 0, since_beat: 0.0, playing: false },
            updated: Instant::now(),
            error: None,
        })
    })
}

/// Latest analysis. Starts the capture thread on first use.
pub fn snapshot() -> Snapshot {
    START.call_once(|| {
        std::thread::spawn(|| {
            if let Err(e) = capture() {
                shared().lock().unwrap().error = Some(e);
            }
        });
    });
    let s = shared().lock().unwrap();
    let mut snap = s.snap;
    let el = s.updated.elapsed().as_secs_f32();
    snap.since_hit += el;
    snap.since_beat += el;
    // Loopback delivers no data during silence, so stale data means "nothing playing".
    if s.updated.elapsed().as_millis() > 250 {
        snap.bands = [0.0; BANDS];
        snap.rhythm = [0.0; RANGES];
        snap.level = 0.0;
        snap.bass = 0.0;
        snap.playing = false;
        snap.period = 0.0;
        snap.since_hit = 9.0;
    }
    snap
}

pub fn error() -> Option<String> {
    shared().lock().unwrap().error.clone()
}

struct Analyzer {
    rate: f32,
    ring: Vec<f32>,
    head: usize,
    fill: usize,
    window: Vec<f32>,
    band_max: f32,
    smooth: [f32; BANDS],
    bass_peak: f32,
    time: f64,
    /// Previous frame's compressed spectrum, for measuring what just got louder.
    prev: Vec<f32>,
    mag_peak: f32,
    /// Onset strength per hop, most recent last (about 6 seconds).
    env: Vec<f32>,
    flux_avg: f32,
    flux_prev: f32,
    flux_prev2: f32,
    last_hit: f64,
    beats: u64,
    hops: u32,
    /// Locked beat length in seconds (0 = none) and the time of a beat on that grid.
    period: f64,
    beat_time: f64,
    grid: u64,
    candidate: (usize, u32),
    quiet: u32,
    r_db: [f32; RANGES],
    r_mean: [f32; RANGES],
    r_peak: [f32; RANGES],
    r_out: [f32; RANGES],
}

const ENV: usize = 560;

impl Analyzer {
    fn new(rate: f32) -> Analyzer {
        Analyzer {
            rate,
            ring: vec![0.0; N],
            head: 0,
            fill: 0,
            window: (0..N).map(|i| 0.5 - 0.5 * (2.0 * PI * i as f32 / N as f32).cos()).collect(),
            band_max: 1e-4,
            smooth: [0.0; BANDS],
            bass_peak: 1e-6,
            time: 0.0,
            prev: vec![0.0; N / 2],
            mag_peak: 1e-4,
            env: vec![0.0; ENV],
            flux_avg: 0.0,
            flux_prev: 0.0,
            flux_prev2: 0.0,
            last_hit: -10.0,
            beats: 0,
            hops: 0,
            period: 0.0,
            beat_time: 0.0,
            grid: 0,
            candidate: (0, 0),
            quiet: 0,
            r_db: [-120.0; RANGES],
            r_mean: [-200.0; RANGES],
            r_peak: [-120.0; RANGES],
            r_out: [0.0; RANGES],
        }
    }

    fn push(&mut self, mono: f32) {
        self.ring[self.head] = mono;
        self.head = (self.head + 1) % N;
        self.fill += 1;
        if self.fill >= HOP {
            self.fill = 0;
            self.analyze();
        }
    }

    fn analyze(&mut self) {
        let hop_s = HOP as f64 / self.rate as f64;
        self.time += hop_s;
        let mut re: Vec<f32> = (0..N).map(|i| self.ring[(self.head + i) % N] * self.window[i]).collect();
        let mut im = vec![0.0f32; N];
        fft(&mut re, &mut im);
        let mag: Vec<f32> = (0..N / 2).map(|i| (re[i] * re[i] + im[i] * im[i]).sqrt()).collect();
        let bin_hz = self.rate / N as f32;

        // Log-spaced bands from 45 Hz to 12 kHz.
        let (lo, hi) = (45.0f32, 12_000.0f32);
        let mut raw = [0.0f32; BANDS];
        for (b, r) in raw.iter_mut().enumerate() {
            let f0 = lo * (hi / lo).powf(b as f32 / BANDS as f32);
            let f1 = lo * (hi / lo).powf((b + 1) as f32 / BANDS as f32);
            let i0 = ((f0 / bin_hz) as usize).max(1);
            let i1 = ((f1 / bin_hz) as usize).max(i0 + 1).min(N / 2);
            let sum: f32 = mag[i0..i1].iter().sum();
            // Tilt upward so treble is as visible as bass.
            *r = sum / (i1 - i0) as f32 * (1.0 + b as f32 * 0.35);
        }
        let peak = raw.iter().cloned().fold(0.0f32, f32::max);
        self.band_max = (self.band_max * 0.995).max(peak).max(1e-4);
        let mut level = 0.0;
        for b in 0..BANDS {
            let v = (raw[b] / self.band_max).clamp(0.0, 1.0).sqrt();
            self.smooth[b] = if v > self.smooth[b] { v } else { self.smooth[b] * 0.82 + v * 0.18 };
            level += self.smooth[b];
        }
        level /= BANDS as f32;

        let bass_bins = ((160.0 / bin_hz) as usize).max(2);
        let bass: f32 = mag[1..=bass_bins].iter().map(|m| m * m).sum::<f32>() / bass_bins as f32;
        self.bass_peak = (self.bass_peak * 0.998).max(bass).max(1e-6);

        // Onset strength: how much the spectrum grew since the last hop, bass counted triple.
        let top = ((5000.0 / bin_hz) as usize).min(N / 2 - 1);
        let mx = mag[1..=top].iter().cloned().fold(0.0f32, f32::max);
        self.mag_peak = (self.mag_peak * 0.9995).max(mx).max(1e-4);
        let mut flux = 0.0f32;
        for i in 1..=top {
            let v = (1.0 + 60.0 * mag[i] / self.mag_peak).ln();
            let d = v - self.prev[i];
            if d > 0.0 {
                flux += if i <= bass_bins + 1 { d * 3.0 } else { d };
            }
            self.prev[i] = v;
        }
        flux /= top as f32;
        self.env.remove(0);
        self.env.push(flux);
        // A hit is a local peak of that strength standing clear of the recent average.
        let (f1, f2) = (self.flux_prev, self.flux_prev2);
        if f1 > f2 && f1 >= flux && f1 > self.flux_avg * 1.7 + 0.004 && self.time - self.last_hit > 0.17 {
            self.last_hit = self.time - hop_s;
            self.beats += 1;
        }
        self.flux_avg = self.flux_avg * 0.92 + flux * 0.08;
        self.flux_prev2 = f1;
        self.flux_prev = flux;

        // Rhythm bars (same recipe as the KeyGlow visualiser): each range is compared with its
        // own average of the last second, rises at once and falls over a third of a beat.
        let ranges = [
            (30.0, 70.0),
            (70.0, 150.0),
            (150.0, 320.0),
            (320.0, 700.0),
            (700.0, 1500.0),
            (1500.0, 3200.0),
            (3200.0, 6500.0),
            (6500.0, 16000.0),
        ];
        let fall_tau = if self.period > 0.0 { (self.period as f32 * 0.33).clamp(0.07, 0.32) } else { 0.15 };
        let rise = 1.0 - (-(hop_s as f32) / 0.008).exp();
        let fall = 1.0 - (-(hop_s as f32) / fall_tau).exp();
        for (b, (f0, f1)) in ranges.iter().enumerate() {
            let i0 = ((f0 / bin_hz) as usize).max(1);
            let i1 = ((f1 / bin_hz) as usize).clamp(i0 + 1, N / 2);
            let e: f32 = mag[i0..i1].iter().map(|m| m * m).sum::<f32>();
            let db = 10.0 * (e / (N as f32 * N as f32 / 16.0)).max(1e-12).log10();
            self.r_db[b] += (db - self.r_db[b]) * 0.5;
            if self.r_mean[b] < -150.0 {
                self.r_mean[b] = self.r_db[b];
            }
            self.r_mean[b] += (self.r_db[b] - self.r_mean[b]) * 0.0107;
            self.r_peak[b] = self.r_db[b].max(self.r_peak[b] - 0.026);
            let range = (self.r_peak[b] - self.r_mean[b]).max(4.0);
            let mut v = (self.r_db[b] - self.r_mean[b] + 1.5) / (range + 1.5);
            if self.r_db[b] < -70.0 {
                v = 0.0;
            }
            let v = v.clamp(0.0, 1.0);
            self.r_out[b] += (v - self.r_out[b]) * if v > self.r_out[b] { rise } else { fall };
        }

        self.hops += 1;
        if self.hops % 24 == 0 {
            self.track_tempo(hop_s);
        }
        if self.period > 0.0 {
            while self.time >= self.beat_time + self.period {
                self.beat_time += self.period;
                self.grid += 1;
            }
        }
        let playing = peak > 1e-5;
        self.quiet = if playing { 0 } else { self.quiet + 1 };
        if self.quiet > 150 {
            self.period = 0.0;
        }

        let mut s = shared().lock().unwrap();
        s.snap = Snapshot {
            bands: self.smooth,
            rhythm: self.r_out,
            level,
            bass: (bass / self.bass_peak).sqrt().clamp(0.0, 1.0),
            beats: self.beats,
            since_hit: (self.time - self.last_hit) as f32,
            bpm: if self.period > 0.0 { (60.0 / self.period) as f32 } else { 0.0 },
            period: self.period as f32,
            grid: self.grid,
            since_beat: (self.time - self.beat_time).max(0.0) as f32,
            playing,
        };
        s.updated = Instant::now();
    }

    /// Finds the tempo by matching the recent onset pattern against itself one beat later,
    /// then lines the beat grid up with where the hits actually fall.
    fn track_tempo(&mut self, hop_s: f64) {
        let n = ENV;
        let mean = self.env.iter().sum::<f32>() / n as f32;
        let e: Vec<f32> = self.env.iter().map(|v| (v - mean).max(-mean)).collect();
        let energy: f32 = e.iter().map(|v| v * v).sum::<f32>().max(1e-9);
        let ac = |lag: usize| -> f32 { (0..n - lag).map(|i| e[i] * e[i + lag]).sum::<f32>() / energy };
        // 75..185 beats a minute.
        let (lo, hi) = ((60.0 / 185.0 / hop_s) as usize, (60.0 / 75.0 / hop_s) as usize);
        let mut best = (0.0f32, 0usize);
        for lag in lo..=hi.min(n / 3) {
            let bpm = 60.0 / (lag as f64 * hop_s);
            let prior = (-((bpm / 125.0).ln() / 0.45).powi(2)).exp() as f32;
            let score = (ac(lag) + 0.5 * ac(lag * 2)) * (0.6 + 0.4 * prior);
            if score > best.0 {
                best = (score, lag);
            }
        }
        let (score, lag) = best;
        if score < 0.12 || lag == 0 {
            self.candidate = (0, 0);
            if score < 0.05 {
                self.period = 0.0;
            }
            return;
        }
        // Refine the lag between neighbours for a steadier tempo.
        let (a, b, c) = (ac(lag - 1), ac(lag), ac(lag + 1));
        let den = a - 2.0 * b + c;
        let frac = if den.abs() > 1e-6 { (0.5 * (a - c) / den).clamp(-0.5, 0.5) } else { 0.0 };
        let period = (lag as f64 + frac as f64) * hop_s;
        let near = self.period > 0.0 && (period / self.period - 1.0).abs() < 0.05;
        if near {
            self.period = self.period * 0.8 + period * 0.2;
        } else {
            // A different tempo has to show up a few times running before it is believed.
            self.candidate = if self.candidate.0.abs_diff(lag) <= 1 { (lag, self.candidate.1 + 1) } else { (lag, 1) };
            if self.period > 0.0 && self.candidate.1 < 4 {
                // keep the current tempo for now
            } else if self.candidate.1 >= 2 {
                self.period = period;
                self.beat_time = self.time;
            } else {
                return;
            }
        }
        // Phase: which offset puts the most onset energy on the beats.
        let l = (self.period / hop_s).round().max(1.0) as usize;
        let mut bestp = (f32::MIN, 0usize);
        for off in 0..l {
            let mut sum = 0.0;
            let mut i = n as isize - 1 - off as isize;
            let mut w = 1.0f32;
            while i >= 1 {
                let i0 = i as usize;
                sum += w * (e[i0] + 0.5 * (e[i0 - 1] + e[(i0 + 1).min(n - 1)]));
                w *= 0.93;
                i -= l as isize;
            }
            if sum > bestp.0 {
                bestp = (sum, off);
            }
        }
        // The spectrum frame lags the sound by about half a window.
        let seen = self.time - bestp.1 as f64 * hop_s - hop_s;
        let mut err = (seen - self.beat_time) % self.period;
        if err > self.period / 2.0 {
            err -= self.period;
        }
        if err < -self.period / 2.0 {
            err += self.period;
        }
        self.beat_time += err * if near { 0.35 } else { 1.0 };
    }
}

/// In-place radix-2 FFT.
fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = -2.0 * PI / len as f32;
        let (ws, wc) = ang.sin_cos();
        for start in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in 0..len / 2 {
                let (a, b) = (start + k, start + k + len / 2);
                let (tr, ti) = (re[b] * cr - im[b] * ci, re[b] * ci + im[b] * cr);
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
                let ncr = cr * wc - ci * ws;
                ci = cr * ws + ci * wc;
                cr = ncr;
            }
        }
        len <<= 1;
    }
}

fn capture() -> Result<(), String> {
    let host = cpal::default_host();
    // An input stream on the default *output* device is a WASAPI loopback capture.
    let device = host.default_output_device().ok_or("No audio output device")?;
    let cfg = device.default_output_config().map_err(|e| e.to_string())?;
    let channels = cfg.channels() as usize;
    let rate = cfg.sample_rate() as f32;
    let an = Mutex::new(Analyzer::new(rate));
    let err = |e| eprintln!("audio stream error: {e}");
    let fmt = cfg.sample_format();
    let sc: cpal::StreamConfig = cfg.into();
    let stream = match fmt {
        cpal::SampleFormat::F32 => device.build_input_stream(
            sc.clone(),
            move |data: &[f32], _: &_| {
                let mut a = an.lock().unwrap();
                for f in data.chunks(channels) {
                    a.push(f.iter().sum::<f32>() / channels as f32);
                }
            },
            err,
            None,
        ),
        cpal::SampleFormat::I16 => device.build_input_stream(
            sc.clone(),
            move |data: &[i16], _: &_| {
                let mut a = an.lock().unwrap();
                for f in data.chunks(channels) {
                    a.push(f.iter().map(|&s| s as f32 / 32768.0).sum::<f32>() / channels as f32);
                }
            },
            err,
            None,
        ),
        other => return Err(format!("Unsupported audio format {other:?}")),
    }
    .map_err(|e| e.to_string())?;
    stream.play().map_err(|e| e.to_string())?;
    loop {
        std::thread::park();
    }
}
