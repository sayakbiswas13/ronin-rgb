//! Software lighting effects, rendered per key and streamed to the keyboard.
use crate::config::{Effect, Lighting};
use crate::layout::{HEIGHT, KEYS, UNIT, WIDTH};
use std::f32::consts::TAU;

type Rgb = [f32; 3];

#[repr(C)]
#[derive(Default)]
struct Point {
    x: i32,
    y: i32,
}

#[repr(C)]
#[derive(Default)]
struct SystemTime {
    year: u16,
    month: u16,
    dow: u16,
    day: u16,
    hour: u16,
    minute: u16,
    second: u16,
    ms: u16,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetAsyncKeyState(vkey: i32) -> i16;
    fn GetCursorPos(p: *mut Point) -> i32;
    fn GetSystemMetrics(index: i32) -> i32;
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemTimes(idle: *mut u64, kernel: *mut u64, user: *mut u64) -> i32;
    fn GetLocalTime(t: *mut SystemTime);
}

/// Cursor position across all monitors, normalised to 0..1.
fn mouse_pos() -> (f32, f32) {
    let mut p = Point::default();
    unsafe {
        GetCursorPos(&mut p);
        let (x0, y0) = (GetSystemMetrics(76), GetSystemMetrics(77));
        let (w, h) = (GetSystemMetrics(78).max(1), GetSystemMetrics(79).max(1));
        (((p.x - x0) as f32 / w as f32).clamp(0.0, 1.0), ((p.y - y0) as f32 / h as f32).clamp(0.0, 1.0))
    }
}

/// (idle, total) CPU time counters.
fn cpu_times() -> (u64, u64) {
    let (mut i, mut k, mut u) = (0u64, 0u64, 0u64);
    unsafe { GetSystemTimes(&mut i, &mut k, &mut u) };
    (i, k + u)
}

fn hsv(h: f32, s: f32, v: f32) -> Rgb {
    let h = h.rem_euclid(1.0) * 6.0;
    let i = h.floor();
    let f = h - i;
    let (p, q, t) = (v * (1.0 - s), v * (1.0 - s * f), v * (1.0 - s * (1.0 - f)));
    match i as i32 {
        0 => [v, t, p],
        1 => [q, v, p],
        2 => [p, v, t],
        3 => [p, q, v],
        4 => [t, p, v],
        _ => [v, p, q],
    }
}

fn rgb(c: [u8; 3]) -> Rgb {
    [c[0] as f32 / 255.0, c[1] as f32 / 255.0, c[2] as f32 / 255.0]
}

fn lerp(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t]
}

fn add(a: Rgb, b: Rgb, k: f32) -> Rgb {
    [a[0] + b[0] * k, a[1] + b[1] * k, a[2] + b[2] * k]
}

fn hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x & 0xFF_FFFF) as f32 / 16_777_216.0
}

/// Smooth 2D value noise in 0..1.
fn noise(x: f32, y: f32) -> f32 {
    let (xi, yi) = (x.floor(), y.floor());
    let (fx, fy) = (x - xi, y - yi);
    let (sx, sy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let h = |a: f32, b: f32| hash((a as i32 as u32).wrapping_mul(7919) ^ (b as i32 as u32).wrapping_mul(104_729));
    let top = h(xi, yi) + (h(xi + 1.0, yi) - h(xi, yi)) * sx;
    let bot = h(xi, yi + 1.0) + (h(xi + 1.0, yi + 1.0) - h(xi, yi + 1.0)) * sx;
    top + (bot - top) * sy
}

/// Palette lookup: full rainbow, or a smooth blend between the two chosen colours.
fn pal(l: &Lighting, p: f32) -> Rgb {
    if l.rainbow {
        hsv(p, 1.0, 1.0)
    } else {
        let w = 0.5 - 0.5 * (p.rem_euclid(1.0) * TAU).cos();
        lerp(rgb(l.c0), rgb(l.c1), w)
    }
}

struct Ripple {
    x: f32,
    y: f32,
    age: f32,
    hue: f32,
    /// Expansion speed in keys per second.
    speed: f32,
}

struct Rocket {
    x: f32,
    y: f32,
    target: f32,
    hue: f32,
}

const GRID_W: usize = 17;
const GRID_H: usize = 6;

pub struct State {
    t: f32,
    rng: u32,
    pos: Vec<(f32, f32)>,
    /// Keys in snake order (row by row, alternating direction).
    snake: Vec<usize>,
    down: Vec<bool>,
    level: Vec<f32>,
    hue: Vec<f32>,
    heat: Vec<f32>,
    ripples: Vec<Ripple>,
    drops: Vec<(f32, f32)>,
    flashes: Vec<(f32, f32)>,
    last_effect: Option<Effect>,
    trail: Vec<(f32, f32, f32)>,
    mouse_down: bool,
    rockets: Vec<Rocket>,
    balls: Vec<[f32; 4]>,
    grid: [[bool; GRID_W]; GRID_H],
    life_timer: f32,
    life_gen: u32,
    beats_seen: u64,
    pulse: f32,
    beat_hue: f32,
    cpu_prev: (u64, u64),
    cpu: f32,
    cpu_timer: f32,
}

impl State {
    pub fn new() -> State {
        let n = KEYS.len();
        let pos: Vec<(f32, f32)> = KEYS.iter().map(|k| k.pos()).collect();
        let mut snake: Vec<usize> = (0..n).collect();
        snake.sort_by(|&a, &b| {
            let (ra, rb) = (KEYS[a].row, KEYS[b].row);
            ra.cmp(&rb).then_with(|| {
                let o = pos[a].0.partial_cmp(&pos[b].0).unwrap();
                if ra % 2 == 0 { o } else { o.reverse() }
            })
        });
        let cols = (WIDTH / UNIT).ceil() as usize + 1;
        State {
            t: 0.0,
            rng: 0x1234_5678,
            pos,
            snake,
            down: vec![false; n],
            level: vec![0.0; n],
            hue: vec![0.0; n],
            heat: vec![0.0; n],
            ripples: Vec::new(),
            drops: (0..cols).map(|i| (-(hash(i as u32) * 8.0), 3.0 + hash(i as u32 + 50) * 5.0)).collect(),
            flashes: Vec::new(),
            last_effect: None,
            trail: Vec::new(),
            mouse_down: false,
            rockets: Vec::new(),
            balls: vec![[2.0, 1.0, 5.0, 3.1], [9.0, 4.0, -4.0, 2.4], [13.0, 2.0, 3.2, -3.6]],
            grid: [[false; GRID_W]; GRID_H],
            life_timer: 0.0,
            life_gen: 1000,
            beats_seen: 0,
            pulse: 0.0,
            beat_hue: 0.0,
            cpu_prev: cpu_times(),
            cpu: 0.0,
            cpu_timer: 0.0,
        }
    }

    fn rand(&mut self) -> f32 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 17;
        self.rng ^= self.rng << 5;
        (self.rng & 0xFF_FFFF) as f32 / 16_777_216.0
    }

    /// Returns indices of keys pressed since the previous call.
    fn poll_keys(&mut self) -> Vec<usize> {
        let mut pressed = Vec::new();
        for (i, k) in KEYS.iter().enumerate() {
            let d = k.vk != 0 && unsafe { GetAsyncKeyState(k.vk) } < 0;
            if d && !self.down[i] {
                pressed.push(i);
            }
            self.down[i] = d;
        }
        pressed
    }

    /// Ages the ripple list and draws it over `bg` into `out`.
    fn draw_ripples(&mut self, l: &Lighting, dts: f32, bg: Rgb, out: &mut [Rgb]) {
        for r in self.ripples.iter_mut() {
            r.age += dts;
        }
        self.ripples.retain(|r| r.age < 1.8);
        let width = 2.0 * (0.9 * l.scale.max(0.05)).powi(2);
        for (i, o) in out.iter_mut().enumerate() {
            let (x, y) = self.pos[i];
            let mut c = bg;
            for r in &self.ripples {
                let d = ((x - r.x).powi(2) + (y - r.y).powi(2)).sqrt();
                let ring = (-(d - r.age * r.speed).powi(2) / width).exp();
                c = add(c, pal(l, r.hue), ring * (1.0 - r.age / 1.8));
            }
            *o = c;
        }
    }

    pub fn render(&mut self, l: &Lighting, dt: f32) -> Vec<[u8; 3]> {
        let n = KEYS.len();
        if self.last_effect != Some(l.effect) {
            self.last_effect = Some(l.effect);
            self.level.iter_mut().for_each(|v| *v = 0.0);
            self.ripples.clear();
            self.flashes.clear();
        }
        let dts = dt * l.speed;
        self.t += dts;
        let t = self.t;
        let s = l.scale.max(0.05);
        let (bw, bh) = (WIDTH / UNIT, HEIGHT / UNIT);
        let (cx, cy) = (bw * 0.5, bh * 0.5);
        let bg = rgb(l.bg);
        let mut out = vec![[0.0f32; 3]; n];

        let reactive = matches!(l.effect, Effect::ReactiveRipple | Effect::ReactiveFade | Effect::Heatmap);
        let pressed = if reactive { self.poll_keys() } else { Vec::new() };

        match l.effect {
            Effect::RainbowWave => {
                let (sa, ca) = l.angle.to_radians().sin_cos();
                for i in 0..n {
                    let (x, y) = self.pos[i];
                    out[i] = pal(l, (x * ca + y * sa) * 0.06 * s - t * 0.3);
                }
            }
            Effect::Spiral => {
                for i in 0..n {
                    let (dx, dy) = (self.pos[i].0 - cx, self.pos[i].1 - cy);
                    let d = (dx * dx + dy * dy).sqrt();
                    out[i] = pal(l, dy.atan2(dx) / TAU + d * 0.05 * s - t * 0.3);
                }
            }
            Effect::Plasma => {
                for i in 0..n {
                    let (x, y) = self.pos[i];
                    let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                    let v = (x * 0.4 * s + t).sin()
                        + (y * 0.6 * s - t * 1.3).sin()
                        + ((x + y) * 0.3 * s + t * 0.7).sin()
                        + (d * 0.5 * s - t * 1.1).sin();
                    out[i] = pal(l, v / 8.0 + 0.5 + t * 0.05);
                }
            }
            Effect::Aurora => {
                for i in 0..n {
                    let (x, y) = self.pos[i];
                    let a = noise(x * 0.18 * s + t * 0.25, y * 0.3 - t * 0.1);
                    let b = noise(x * 0.35 * s - t * 0.3, 40.0 + y * 0.15 + t * 0.07);
                    let c = if l.rainbow { hsv(0.3 + 0.5 * a, 1.0, 1.0) } else { lerp(rgb(l.c0), rgb(l.c1), a) };
                    let v = (b * 1.6 - 0.25).clamp(0.0, 1.0);
                    out[i] = add(bg, c, v * v);
                }
            }
            Effect::Fire => {
                for i in 0..n {
                    let (x, y) = self.pos[i];
                    let rise = 0.25 + 0.75 * (y / bh);
                    let h = noise(x * 0.55 * s, y * 0.8 + t * 2.4) * 0.7 + noise(x * 1.3 * s + 9.0, y * 1.5 + t * 4.0) * 0.3;
                    let h = (h * rise * 2.1 - 0.15).clamp(0.0, 1.0);
                    out[i] = [(h * 3.0).min(1.0), (h * 3.0 - 1.0).clamp(0.0, 1.0) * 0.85, (h * 3.0 - 2.0).clamp(0.0, 1.0) * 0.6];
                }
            }
            Effect::Ocean => {
                for i in 0..n {
                    let (x, y) = self.pos[i];
                    let d = noise(x * 0.25 * s + t * 0.5, y * 0.5 + (t * 0.3).sin());
                    let crest = (x * 0.5 * s - t * 1.5 + y * 0.8).sin().max(0.0).powi(8);
                    out[i] = add(lerp([0.0, 0.03, 0.28], [0.0, 0.65, 0.8], d), [0.7, 0.9, 0.9], crest);
                }
            }
            Effect::Matrix => {
                for c in 0..self.drops.len() {
                    self.drops[c].0 += self.drops[c].1 * dts;
                    if self.drops[c].0 > bh + 7.0 * s {
                        self.drops[c] = (-self.rand() * 5.0, 3.0 + self.rand() * 5.0);
                    }
                }
                for i in 0..n {
                    let (x, y) = self.pos[i];
                    let col = (x as usize).min(self.drops.len() - 1);
                    let d = self.drops[col].0 - y;
                    if d >= 0.0 {
                        let v = (-d * 0.55 / s).exp();
                        let base = if l.rainbow { hsv(col as f32 / self.drops.len() as f32, 1.0, 1.0) } else { rgb(l.c0) };
                        let head = (1.0 - d).clamp(0.0, 1.0);
                        out[i] = lerp([base[0] * v, base[1] * v, base[2] * v], [1.0, 1.0, 1.0], head * 0.8);
                    }
                    out[i] = add(out[i], bg, 1.0);
                }
            }
            Effect::Starfield => {
                for i in 0..n {
                    let u = i as u32;
                    let period = 1.5 + hash(u + 99) * 3.0;
                    let v = (t * TAU / period + hash(u) * 10.0).sin().max(0.0).powi(8);
                    out[i] = add(bg, pal(l, hash(u + 7) + t * 0.02), v);
                }
            }
            Effect::Scanner => {
                let p = cx + cx * (t * 1.6).sin();
                for i in 0..n {
                    let d = self.pos[i].0 - p;
                    let v = (-d * d / (2.0 * (1.3 * s).powi(2))).exp();
                    out[i] = add(bg, pal(l, t * 0.05), v);
                }
            }
            Effect::Pulse => {
                for i in 0..n {
                    let (dx, dy) = (self.pos[i].0 - cx, self.pos[i].1 - cy);
                    let d = (dx * dx + dy * dy).sqrt();
                    let v = (0.5 + 0.5 * (d * 0.9 / s - t * 3.0).sin()).powi(4);
                    out[i] = add(bg, pal(l, d * 0.04 - t * 0.1), v);
                }
            }
            Effect::Breathing => {
                let ph = t * 1.5;
                let v = 0.5 - 0.5 * ph.cos();
                let k = (ph / TAU).floor();
                let c = if l.rainbow { hsv(k * 0.137, 1.0, 1.0) } else if k as i64 % 2 == 0 { rgb(l.c0) } else { rgb(l.c1) };
                for o in out.iter_mut() {
                    *o = add(bg, c, v * v);
                }
            }
            Effect::ColorCycle => {
                let c = pal(l, t * 0.1);
                out.iter_mut().for_each(|o| *o = c);
            }
            Effect::Lightning => {
                if self.rand() < dts * 0.9 {
                    let x = self.rand() * bw;
                    self.flashes.push((x, 1.0));
                    if self.rand() < 0.5 {
                        let off = self.rand() * 3.0 - 1.5;
                        self.flashes.push((x + off, 0.7));
                    }
                }
                for f in self.flashes.iter_mut() {
                    f.1 -= dts * 2.2;
                }
                self.flashes.retain(|f| f.1 > 0.0);
                let c = if l.rainbow { [0.75, 0.85, 1.0] } else { rgb(l.c0) };
                for i in 0..n {
                    let x = self.pos[i].0;
                    let mut v = 0.0;
                    for f in &self.flashes {
                        let flicker = if (f.1 * 9.0) as i32 % 2 == 0 { 1.0 } else { 0.55 };
                        v += (-(x - f.0).powi(2) / (2.0 * (1.6 * s).powi(2))).exp() * f.1 * flicker;
                    }
                    out[i] = add(bg, c, v.min(1.5));
                }
            }
            Effect::Rain | Effect::Confetti => {
                let confetti = l.effect == Effect::Confetti;
                let rate = if confetti { 28.0 } else { 10.0 } * s;
                let mut spawn = dts * rate;
                while spawn > 0.0 {
                    if self.rand() < spawn {
                        let k = (self.rand() * n as f32) as usize % n;
                        self.level[k] = 1.0;
                        self.hue[k] = self.rand();
                    }
                    spawn -= 1.0;
                }
                let decay = if confetti { 2.6 } else { 1.1 };
                for i in 0..n {
                    self.level[i] = (self.level[i] - dts * decay).max(0.0);
                    let c = if confetti { hsv(self.hue[i], 1.0, 1.0) } else { pal(l, self.hue[i]) };
                    out[i] = add(bg, c, self.level[i] * self.level[i]);
                }
            }
            Effect::Comet => {
                let head = (t * 14.0).rem_euclid(n as f32);
                for (idx, &k) in self.snake.iter().enumerate() {
                    let d = (head - idx as f32).rem_euclid(n as f32);
                    let v = (-d * 0.22 / s).exp();
                    out[k] = add(bg, pal(l, idx as f32 / n as f32 + t * 0.03), v);
                }
            }
            Effect::ReactiveRipple => {
                for &k in &pressed {
                    let hue = self.rand();
                    self.ripples.push(Ripple { x: self.pos[k].0, y: self.pos[k].1, age: 0.0, hue, speed: 10.0 });
                }
                self.draw_ripples(l, dts, bg, &mut out);
            }
            Effect::ReactiveFade => {
                for &k in &pressed {
                    self.hue[k] = self.rand();
                }
                for i in 0..n {
                    if self.down[i] {
                        self.level[i] = 1.0;
                    } else {
                        self.level[i] = (self.level[i] - dts * 1.4).max(0.0);
                    }
                    out[i] = add(bg, pal(l, self.hue[i]), self.level[i] * self.level[i]);
                }
            }
            Effect::Heatmap => {
                for &k in &pressed {
                    self.heat[k] = (self.heat[k] + 0.22).min(1.0);
                }
                for i in 0..n {
                    self.heat[i] = (self.heat[i] - dts * 0.02).max(0.0);
                    let h = self.heat[i];
                    out[i] = hsv(0.66 * (1.0 - h), 1.0, 0.12 + 0.88 * h);
                }
            }
            Effect::MouseFollow => {
                // Same behaviour as KeyGlow: a band of light sits under the cursor's left-right
                // position, and a click flashes white where it happened.
                let (mx, _) = mouse_pos();
                let click = unsafe { GetAsyncKeyState(1) < 0 || GetAsyncKeyState(2) < 0 };
                if click && !self.mouse_down {
                    self.trail = vec![(mx, 0.0, 0.0)];
                }
                self.mouse_down = click;
                for p in self.trail.iter_mut() {
                    p.2 += dt;
                }
                self.trail.retain(|p| p.2 < 1.2);
                let width = 0.85 / s.max(0.3);
                for i in 0..n {
                    let z = self.pos[i].0 / bw * 3.0;
                    let k = (1.0 - (z - mx * 3.0).abs() * width).max(0.0).powf(1.6);
                    let col = pal(l, self.pos[i].0 / bw * 0.75 + t * 0.02);
                    let mut c = add(bg, col, 0.07 + 0.93 * k);
                    for p in &self.trail {
                        let near = (1.0 - (z - p.0 * 3.0).abs() * 0.7).max(0.0);
                        c = lerp(c, [1.0, 1.0, 1.0], (-p.2 * 5.0).exp() * near);
                    }
                    out[i] = c;
                }
            }
            Effect::AudioSpectrum | Effect::AudioBeat | Effect::AudioWave | Effect::AudioRipples => {
                let a = crate::audio::snapshot();
                // The keyboard takes about a fifth of a second to repaint, so aim a little
                // ahead: the colours for a beat are sent just before it lands.
                let (beat, phase) = a.beat(0.12);
                if beat != self.beats_seen {
                    self.beats_seen = beat;
                    self.beat_hue = (self.beat_hue + 0.31).fract();
                    if l.effect == Effect::AudioRipples {
                        let hue = self.beat_hue;
                        self.ripples.push(Ripple { x: cx, y: cy, age: 0.0, hue, speed: 16.0 });
                    }
                }
                // Loudness follows the music quickly up and gently down.
                let target = if a.playing { (a.level * 1.6).min(1.0) } else { 0.0 };
                self.pulse += (target - self.pulse) * (dt * if target > self.pulse { 14.0 } else { 3.0 }).min(1.0);
                let loud = self.pulse;
                // Kick: full on the beat, easing down until the next one.
                let kick = if a.playing { (1.0 - phase).powf(1.6) } else { 0.0 };
                let beat_col = |st: &Self, k: u64| -> Rgb {
                    if l.rainbow {
                        hsv(st.beat_hue + if k == st.beats_seen { 0.0 } else { -0.31 }, 1.0, 1.0)
                    } else if k % 2 == 0 {
                        rgb(l.c0)
                    } else {
                        rgb(l.c1)
                    }
                };
                let now_c = beat_col(self, beat);
                let prev_c = beat_col(self, beat.wrapping_sub(1));
                match l.effect {
                    Effect::AudioBeat => {
                        // Every key hits together on the beat in a new colour.
                        let v = if a.playing { 0.30 + 0.70 * kick } else { 0.0 } * (0.55 + 0.45 * loud);
                        for o in out.iter_mut() {
                            *o = add(bg, now_c, v);
                        }
                    }
                    Effect::AudioSpectrum => {
                        // The KeyGlow visualiser: bass, low-mid, high-mid and treble from left
                        // to right, each pulsing with its own part of the rhythm; peaks whiten.
                        let party = [[0.0, 1.0, 0.416], [0.784, 1.0, 0.0], [1.0, 0.565, 0.0], [1.0, 0.0, 0.251]];
                        for i in 0..n {
                            let z = (self.pos[i].0 / bw * 4.0 - 0.5).clamp(0.0, 3.0);
                            let (z0, f) = ((z as usize).min(2), (z - (z as usize).min(2) as f32).clamp(0.0, 1.0));
                            // Blend only near the border between two ranges.
                            let f = ((f - 0.5) * 3.0 + 0.5).clamp(0.0, 1.0);
                            let v = a.rhythm[z0] * (1.0 - f) + a.rhythm[z0 + 1] * f;
                            let col = if l.rainbow { lerp(party[z0], party[z0 + 1], f) } else { lerp(rgb(l.c0), rgb(l.c1), z / 3.0) };
                            let lit = add(bg, col, v.powf(1.8));
                            out[i] = lerp(lit, [1.0, 1.0, 1.0], (v - 0.85).max(0.0));
                        }
                    }
                    Effect::AudioWave => {
                        // Burst from the middle: the beat colour pushes outward as far as
                        // the music is loud, over the previous beat's colour.
                        let reach = (0.25 + 0.75 * loud) * (phase / 0.5).min(1.0) * (cx + 1.5);
                        for i in 0..n {
                            let d = ((self.pos[i].0 - cx).powi(2) + ((self.pos[i].1 - cy) * 2.0).powi(2)).sqrt();
                            let w = ((reach - d) * 1.2 + 0.5).clamp(0.0, 1.0);
                            let v = if a.playing { 0.35 + 0.65 * kick * w + 0.2 * a.bass } else { 0.0 };
                            out[i] = add(bg, lerp(prev_c, now_c, w), v.min(1.0));
                        }
                    }
                    _ => {
                        let glow = add(bg, now_c, if a.playing { 0.12 + 0.30 * kick * loud } else { 0.0 });
                        self.draw_ripples(l, dt, glow, &mut out);
                    }
                }
            }
            Effect::CpuMeter => {
                self.cpu_timer += dt;
                if self.cpu_timer > 0.5 {
                    self.cpu_timer = 0.0;
                    let now = cpu_times();
                    let (di, dtot) = (now.0.wrapping_sub(self.cpu_prev.0) as f32, now.1.wrapping_sub(self.cpu_prev.1) as f32);
                    self.cpu_prev = now;
                    if dtot > 0.0 {
                        self.cpu = self.cpu * 0.5 + (1.0 - di / dtot).clamp(0.0, 1.0) * 0.5;
                    }
                }
                let u = self.cpu;
                for i in 0..n {
                    let (x, y) = self.pos[i];
                    let fill = ((u * bw - x) * 1.5 + 0.5).clamp(0.0, 1.0);
                    let shimmer = 0.8 + 0.2 * (x * 0.9 - t * 4.0 + y).sin();
                    let c = hsv(0.36 * (1.0 - x / bw), 1.0, 1.0);
                    out[i] = add([0.02, 0.02, 0.05], c, fill * shimmer);
                }
            }
            Effect::Clock => {
                // The time as block digits, five keys tall, drawn on the keyboard's own key grid
                // (Esc..F12 down to the Shift row): hours then minutes, in 12-hour form. The leading "1"
                // of 10, 11 and 12 is a single column on the far left.
                const FONT: [[u8; 5]; 10] = [
                    [0b111, 0b101, 0b101, 0b101, 0b111],
                    [0b010, 0b110, 0b010, 0b010, 0b111],
                    [0b111, 0b001, 0b111, 0b100, 0b111],
                    [0b111, 0b001, 0b111, 0b001, 0b111],
                    [0b101, 0b101, 0b111, 0b001, 0b001],
                    [0b111, 0b100, 0b111, 0b001, 0b111],
                    [0b111, 0b100, 0b111, 0b101, 0b111],
                    [0b111, 0b001, 0b001, 0b001, 0b001],
                    [0b111, 0b101, 0b111, 0b101, 0b111],
                    [0b111, 0b101, 0b111, 0b001, 0b111],
                ];
                let mut st = SystemTime::default();
                unsafe { GetLocalTime(&mut st) };
                let hour = if st.hour % 12 == 0 { 12 } else { st.hour % 12 } as usize;
                let minute = st.minute as usize;
                let (c0, c1) = if l.rainbow { ([0.0, 0.8, 1.0], [1.0, 0.45, 0.0]) } else { (rgb(l.c0), rgb(l.c1)) };
                let tick = 1.0 - st.ms as f32 / 1000.0;
                // Lit points as (row, x in key widths from the left edge, colour). Digits are
                // three keys wide with a dark key between them; hours and minutes differ in colour.
                let mut dots: Vec<(usize, f32, Rgb)> = Vec::new();
                let mut put = |d: usize, x0: f32, c: Rgb| {
                    for row in 0..5 {
                        for col in 0..3 {
                            if FONT[d][row] >> (2 - col) & 1 == 1 {
                                dots.push((row, x0 + col as f32, c));
                            }
                        }
                    }
                };
                put(hour % 10, 2.5, c0);
                put(minute / 10, 6.5, c1);
                // Light spills under neighbouring keycaps, so digits side by side never share a
                // colour - otherwise the two minute digits melt into one block.
                put(minute % 10, 10.5, if l.rainbow { [1.0, 0.0, 0.75] } else { c0 });
                if hour >= 10 {
                    dots.extend((0..5).map(|r| (r, 0.5, c0)));
                }
                out.iter_mut().for_each(|o| *o = bg);
                // The space bar ticks the seconds.
                if let Some(i) = KEYS.iter().position(|k| k.vk == 0x20) {
                    out[i] = add(bg, [1.0, 1.0, 1.0], tick * tick * 0.5);
                }
                // Each point lights the one key of its row that sits closest to it, which keeps
                // the digits upright on the staggered rows.
                for (row, x, c) in dots {
                    let best = (0..n)
                        .filter(|&i| KEYS[i].row as usize == row)
                        // The F row has gaps between its groups, so it is counted key by key.
                        .map(|i| (i, (if row == 0 { (KEYS[i].slot % 15) as f32 + 0.5 } else { self.pos[i].0 } - x).abs()))
                        .min_by(|a, b| a.1.partial_cmp(&b.1).unwrap());
                    if let Some((i, d)) = best {
                        if d < 0.95 {
                            out[i] = c;
                        }
                    }
                }
            }
            Effect::Fireworks => {
                if self.rand() < dts * 1.3 {
                    let (x, target, hue) = (1.0 + self.rand() * (bw - 2.0), 0.5 + self.rand() * (bh * 0.5), self.rand());
                    self.rockets.push(Rocket { x, y: bh + 0.5, target, hue });
                }
                let mut bursts = Vec::new();
                for r in self.rockets.iter_mut() {
                    r.y -= dts * 9.0;
                    if r.y <= r.target {
                        bursts.push((r.x, r.y, r.hue));
                    }
                }
                self.rockets.retain(|r| r.y > r.target);
                for (x, y, hue) in bursts {
                    self.ripples.push(Ripple { x, y, age: 0.0, hue, speed: 5.5 });
                    self.ripples.push(Ripple { x, y, age: 0.35, hue: hue + 0.08, speed: 5.5 });
                }
                self.draw_ripples(l, dts, bg, &mut out);
                for i in 0..n {
                    let (x, y) = self.pos[i];
                    for r in &self.rockets {
                        let d2 = (x - r.x).powi(2) + ((y - r.y) * 0.6).powi(2);
                        out[i] = add(out[i], [1.0, 0.9, 0.7], (-d2 / 0.5).exp());
                    }
                }
            }
            Effect::Bounce => {
                for b in self.balls.iter_mut() {
                    b[0] += b[2] * dts;
                    b[1] += b[3] * dts;
                    if b[0] < 0.3 || b[0] > bw - 0.3 {
                        b[2] = -b[2];
                        b[0] = b[0].clamp(0.3, bw - 0.3);
                    }
                    if b[1] < 0.3 || b[1] > bh - 0.3 {
                        b[3] = -b[3];
                        b[1] = b[1].clamp(0.3, bh - 0.3);
                    }
                }
                let sig = 2.0 * (1.2 * s).powi(2);
                for i in 0..n {
                    let (x, y) = self.pos[i];
                    let mut c = bg;
                    for (j, b) in self.balls.iter().enumerate() {
                        let d2 = (x - b[0]).powi(2) + (y - b[1]).powi(2);
                        c = add(c, pal(l, j as f32 / 3.0 + t * 0.03), (-d2 / sig).exp());
                    }
                    out[i] = c;
                }
            }
            Effect::Life => {
                self.life_timer += dts;
                if self.life_timer > 0.3 {
                    self.life_timer = 0.0;
                    self.life_gen += 1;
                    let alive: usize = self.grid.iter().flatten().filter(|&&c| c).count();
                    if self.life_gen > 70 || alive < 5 {
                        self.life_gen = 0;
                        for y in 0..GRID_H {
                            for x in 0..GRID_W {
                                self.grid[y][x] = self.rand() < 0.38;
                            }
                        }
                    } else {
                        let old = self.grid;
                        for y in 0..GRID_H {
                            for x in 0..GRID_W {
                                let mut nb = 0;
                                for dy in [GRID_H - 1, 0, 1] {
                                    for dx in [GRID_W - 1, 0, 1] {
                                        if (dx, dy) != (0, 0) && old[(y + dy) % GRID_H][(x + dx) % GRID_W] {
                                            nb += 1;
                                        }
                                    }
                                }
                                self.grid[y][x] = matches!((old[y][x], nb), (true, 2) | (_, 3));
                            }
                        }
                    }
                }
                for i in 0..n {
                    let (x, _) = self.pos[i];
                    let alive = self.grid[(KEYS[i].row as usize).min(GRID_H - 1)][(x as usize).min(GRID_W - 1)];
                    let target = if alive { 1.0 } else { 0.0 };
                    self.level[i] += (target - self.level[i]) * (dt * 9.0).min(1.0);
                    out[i] = add(bg, pal(l, x * 0.05 + t * 0.04), self.level[i]);
                }
            }
            Effect::Paint => {
                for i in 0..n {
                    out[i] = rgb(*l.paint.get(i).unwrap_or(&[0, 0, 0]));
                }
            }
        }

        let b = l.brightness.clamp(0.0, 1.0);
        out.iter()
            .map(|c| [0, 1, 2].map(|j| (c[j].clamp(0.0, 1.0) * b * 255.0 + 0.5) as u8))
            .collect()
    }
}
