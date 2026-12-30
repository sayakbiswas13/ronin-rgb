//! Background thread: renders effects and streams them to the keyboard.
//!
//! The firmware only shows live ("direct") colours while its stored mode is "custom", so
//! while app effects are active the engine parks the keyboard in custom mode and streams
//! over it. The keyboard's own Fn lighting shortcuts still work: the engine notices the
//! stored settings changing and follows them.
use crate::config::{Config, Effect, Hw, HW_MODES};
use crate::effects;
use crate::layout::KEYS;
use crate::proto::{HwParams, Keyboard, DIRECT_CHUNK as CHUNK, MODE_CUSTOM};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub enum Cmd {
    /// Store these per-key colours in the keyboard's memory and switch it to custom mode.
    SaveCustom(Vec<[u8; 3]>),
}

#[derive(Clone, Default)]
pub struct Status {
    pub connected: bool,
    pub text: String,
    pub product: String,
    /// Packets acknowledged per second.
    pub pps: f32,
    /// Complete board refreshes per second.
    pub fps: f32,
    /// Seconds the keyboard has been continuously reachable.
    pub awake_secs: u64,
    pub note: Option<String>,
}

pub struct Shared {
    pub cfg: Mutex<Config>,
    /// Bumped whenever the hardware settings should be written to the keyboard.
    pub hw_gen: AtomicU64,
    /// True while the UI has unsent hardware edits (stops the engine syncing over them).
    pub hw_pending: AtomicBool,
    pub preview: Mutex<Vec<[u8; 3]>>,
    pub status: Mutex<Status>,
    pub cmds: Mutex<Vec<Cmd>>,
    pub quit: AtomicBool,
    pub done: AtomicBool,
}

impl Shared {
    pub fn new(cfg: Config) -> Arc<Shared> {
        Arc::new(Shared {
            cfg: Mutex::new(cfg),
            hw_gen: AtomicU64::new(0),
            hw_pending: AtomicBool::new(false),
            preview: Mutex::new(vec![[0, 0, 0]; KEYS.len()]),
            status: Mutex::new(Status { text: "Looking for keyboard...".into(), ..Default::default() }),
            cmds: Mutex::new(Vec::new()),
            quit: AtomicBool::new(false),
            done: AtomicBool::new(false),
        })
    }

    /// Shows a short message inside the app window.
    pub fn notify(&self, text: impl Into<String>) {
        self.status.lock().unwrap().note = Some(text.into());
    }
}

/// Appends a line to the file named by RONIN_LOG (diagnostics only).
fn log(msg: &str) {
    if let Some(p) = std::env::var_os("RONIN_LOG") {
        use std::io::Write;
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0);
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(p) {
            let _ = writeln!(f, "{t} {msg}");
        }
    }
}

pub fn hw_mode_name(mode: u8) -> &'static str {
    HW_MODES.iter().find(|m| m.0 == mode).map(|m| m.1).unwrap_or("Unknown effect")
}

fn to_params(h: &Hw, enabled: bool) -> HwParams {
    HwParams {
        mode: h.mode,
        brightness: if enabled { h.brightness.min(4) } else { 0 },
        speed: 4 - h.speed.min(4),
        direction: h.reverse as u8,
        random: h.random,
        color: h.color,
    }
}

fn from_params(p: &HwParams) -> Hw {
    Hw {
        mode: p.mode,
        brightness: p.brightness.min(4),
        speed: 4 - p.speed.min(4),
        reverse: p.direction == 1,
        random: p.random,
        color: p.color,
    }
}

fn slot_buffer(len: usize, cols: &[[u8; 3]]) -> Vec<u8> {
    let mut buf = vec![0u8; len * 3];
    for (k, c) in KEYS.iter().zip(cols) {
        if k.slot < len {
            buf[k.slot * 3..k.slot * 3 + 3].copy_from_slice(c);
        }
    }
    buf
}

/// Rough on-screen stand-in for what the keyboard's own effect shows.
fn hw_preview(h: &Hw, paint: &[[u8; 3]], t: f32) -> Vec<[u8; 3]> {
    let b = h.brightness as f32 / 4.0;
    KEYS.iter()
        .enumerate()
        .map(|(i, k)| {
            let c = if h.mode == MODE_CUSTOM {
                paint[i]
            } else if h.random {
                let (x, _) = k.pos();
                let hue = (x * 0.05 - t * 0.15).rem_euclid(1.0) * 6.0;
                let f = |n: f32| {
                    let k = (n + hue).rem_euclid(6.0);
                    ((1.0 - k.min(4.0 - k).clamp(0.0, 1.0)) * 255.0) as u8
                };
                [f(5.0), f(3.0), f(1.0)]
            } else {
                h.color
            };
            c.map(|v| (v as f32 * b) as u8)
        })
        .collect()
}


pub fn run(shared: Arc<Shared>) {
    crate::proto::watch_fn_events();
    let mut kb: Option<Keyboard> = None;
    let mut fx = effects::State::new();
    let mut sent: Vec<u8> = Vec::new();
    let mut valid: Vec<bool> = Vec::new();
    let mut rot = 0usize;
    let mut age: Vec<u32> = Vec::new();
    let mut ease: Vec<[f32; 3]> = Vec::new();
    let mut raw_prev: Vec<[u8; 3]> = Vec::new();
    let mut pace = 1.0f32;
    // Packets a second the current connection carries.
    let mut link_pps = 55.0f32;
    let mut fails = 0u32;
    // Last time the keyboard answered anything; brief radio hiccups must not count as a disconnect.
    let mut last_ok = Instant::now();
    let mut last = Instant::now();
    let mut clock = 0.0f32;
    let mut last_try = Instant::now() - Duration::from_secs(10);
    let mut last_full = Instant::now();
    let mut last_sent = Instant::now();
    let mut last_poll = Instant::now() - Duration::from_secs(10);
    let mut connected_at = Instant::now();
    let mut applied_gen = shared.hw_gen.load(Ordering::Relaxed);
    let (mut stat_t, mut packets, mut refreshes) = (Instant::now(), 0u32, 0u32);
    let mut n_chunks = 7usize;
    // What we believe is stored in the keyboard right now.
    let mut stored: Option<HwParams> = None;
    // True while the keyboard is parked in custom mode for app effects.
    let mut taken = false;
    let mut first_connect = true;
    let mut last_nudge = Instant::now() - Duration::from_secs(60);
    // True while the keyboard is not answering (asleep); the device stays open.
    let mut asleep = false;

    loop {
        let (light, fps, enabled, keep_awake) = {
            let c = shared.cfg.lock().unwrap();
            (c.cur.clone(), c.fps.clamp(5, 120), c.enabled, c.keep_awake)
        };
        if shared.quit.load(Ordering::Relaxed) {
            if let (Some(k), true) = (&kb, taken) {
                // Stopping the stream hands the lights back to the keyboard's stored effect.
                let _ = k.end_direct();
            }
            shared.done.store(true, Ordering::Relaxed);
            return;
        }

        let frame_start = Instant::now();
        let dt = (frame_start - last).as_secs_f32().min(0.1);
        last = frame_start;
        clock += dt;
        let deadline = frame_start + Duration::from_secs_f32(1.0 / fps as f32);

        // Effects that answer to something (music, typing, the mouse) go out as they are.
        // Ambient animations are eased first: each key is only repainted a few times a
        // second over the radio, and easing turns what would be flicker into a glide.
        let snappy = !light.software
            || matches!(
                light.effect,
                Effect::AudioSpectrum | Effect::AudioBeat | Effect::AudioWave | Effect::AudioRipples
                    | Effect::ReactiveRipple | Effect::ReactiveFade | Effect::MouseFollow | Effect::Paint | Effect::Clock
            );
        // The radio repaints the whole board only a few times a second. An ambient animation
        // that moves further than that can show looks jumpy, so it is paced: time runs slower
        // for it until one repaint is a small step. Preview and keyboard stay identical.
        let mut cols = if light.software {
            fx.render(&light, if snappy { dt } else { dt * pace })
        } else {
            hw_preview(&light.hw, &light.paint, clock)
        };
        if snappy || raw_prev.len() != cols.len() {
            pace = 1.0;
        } else if dt > 0.0 {
            let mut d: Vec<u8> = cols
                .iter()
                .zip(&raw_prev)
                .map(|(c, p)| (0..3).map(|j| c[j].abs_diff(p[j])).max().unwrap_or(0))
                .collect();
            d.sort_unstable();
            let step = d[d.len() * 4 / 5] as f32;
            if step > 0.0 {
                let repaint = n_chunks as f32 / link_pps;
                // Judged at normal speed, so the speed slider still speeds up and slows down.
                let per_repaint_at_full = step / dt / pace / light.speed.max(0.05) * repaint;
                let want = (24.0 / per_repaint_at_full).clamp(0.1, 1.0);
                pace += (want - pace) * (dt * 2.0).min(1.0);
            }
        }
        raw_prev.clone_from(&cols);
        if !enabled {
            cols.iter_mut().for_each(|c| *c = [0, 0, 0]);
        }
        if ease.len() != cols.len() || snappy {
            ease = cols.iter().map(|c| [c[0] as f32, c[1] as f32, c[2] as f32]).collect();
        } else {
            // Ease over about one repaint: long on the radio, next to nothing on a cable.
            let k = 1.0 - (-dt / (n_chunks as f32 / link_pps).clamp(0.01, 0.2)).exp();
            for (e, c) in ease.iter_mut().zip(cols.iter_mut()) {
                for j in 0..3 {
                    e[j] += (c[j] as f32 - e[j]) * k;
                    c[j] = e[j].round() as u8;
                }
            }
        }
        *shared.preview.lock().unwrap() = cols.clone();

        if kb.is_none() && last_try.elapsed() > Duration::from_millis(1200) {
            last_try = Instant::now();
            match Keyboard::open() {
                Ok(k) => {
                    let mut st = shared.status.lock().unwrap();
                    st.connected = true;
                    st.product = k.product.clone();
                    st.text = "Connected".into();
                    drop(st);
                    log("connected");
                    kb = Some(k);
                    sent.clear();
                    fails = 0;
                    last_ok = Instant::now();
                    stored = None;
                    last_poll = Instant::now() - Duration::from_secs(10);
                    connected_at = Instant::now();
                }
                Err(e) => {
                    let mut st = shared.status.lock().unwrap();
                    st.connected = false;
                    st.text = e;
                    st.pps = 0.0;
                    st.fps = 0.0;
                    st.awake_secs = 0;
                }
            }
        }

        let mut unplugged = false;
        if let Some(k) = &kb {
            link_pps = if k.wired { 480.0 } else { 55.0 };
            if asleep {
                // The keyboard dozed off (it does after two minutes without a key press). Keep
                // knocking with a cheap request so the lights resume the moment it wakes.
                match k.query(crate::proto::CMD_READ_CAPS, 0, &[], 7, 1, 110) {
                    Ok(_) => {
                        asleep = false;
                        fails = 0;
                        last_ok = Instant::now();
                        connected_at = Instant::now();
                        valid.iter_mut().for_each(|v| *v = false);
                        if !light.software {
                            stored = None;
                        }
                        let mut st = shared.status.lock().unwrap();
                        st.connected = true;
                        st.text = "Connected".into();
                        drop(st);
                        last_nudge = Instant::now() - Duration::from_secs(60);
                        log("awake again");
                    }
                    Err(e) if e.starts_with("write") => unplugged = true,
                    Err(_) => {}
                }
            }
            if !asleep {
            // --- one-off commands -------------------------------------------------
            let cmds: Vec<Cmd> = std::mem::take(&mut *shared.cmds.lock().unwrap());
            for c in cmds {
                let Cmd::SaveCustom(paint) = c;
                let _ = k.end_direct();
                sent.clear();
                let mut p = to_params(&light.hw, enabled);
                p.mode = MODE_CUSTOM;
                let r = k.write_custom(&slot_buffer(k.map_size, &paint)).and_then(|_| k.write_params(&p));
                match r {
                    Ok(()) => {
                        stored = Some(p);
                        taken = false;
                        shared.notify("Saved to the keyboard's memory");
                    }
                    Err(e) => shared.notify(format!("Save failed: {e}")),
                }
                applied_gen = shared.hw_gen.load(Ordering::Relaxed);
                shared.hw_pending.store(false, Ordering::Relaxed);
            }

            // --- keep awake: the keyboard sleeps after two minutes without a key press, even
            // while it is being streamed to. Opening and closing a settings session (which
            // writes nothing) counts as activity and holds that timer off.
            if keep_awake && last_nudge.elapsed() > Duration::from_secs(20) {
                last_nudge = Instant::now();
                let ok = k.query(crate::proto::CMD_BEGIN, 0, &[], 0, 3, 250).is_ok();
                let _ = k.query(crate::proto::CMD_END, 0, &[], 0, 3, 250);
                if !ok {
                    log("keep-awake nudge got no answer");
                }
            }

            // --- read the stored settings: on connect, then periodically ----------
            // Often enough that the Fn shortcuts show up at once.
            let poll_every = if light.software { 300 } else { 200 };
            let fn_event = crate::proto::FN_EVENT.swap(false, Ordering::Relaxed);
            let pending_ui = shared.hw_pending.load(Ordering::Relaxed) || shared.hw_gen.load(Ordering::Relaxed) != applied_gen;
            if stored.is_none() || fn_event || last_poll.elapsed() > Duration::from_millis(poll_every) {
                last_poll = Instant::now();
                match k.read_params() {
                    Ok(p) => {
                        fails = 0;
                        last_ok = Instant::now();
                        let changed = stored.is_some_and(|s| s != p);
                        if first_connect {
                            first_connect = false;
                            // Start from whatever effect the keyboard itself has stored.
                            shared.cfg.lock().unwrap().cur.hw = from_params(&p);
                        } else if stored.is_none() && !light.software && !pending_ui && enabled {
                            // Reconnected after a sleep: the Fn keys may have been used meanwhile.
                            shared.cfg.lock().unwrap().cur.hw = from_params(&p);
                        } else if changed && !pending_ui {
                            // Someone used the keyboard's own Fn lighting shortcuts.
                            if light.software && taken {
                                // The keyboard's own Fn keys, used while a live effect runs:
                                // translate what they changed into the same action for the app.
                                let was = stored.unwrap();
                                let mut c = shared.cfg.lock().unwrap();
                                let msg = if p.mode != was.mode {
                                    // Fn + \\ picks one of the keyboard's built-in effects:
                                    // step aside and show that one, so app and keyboard agree.
                                    c.cur.software = false;
                                    c.cur.hw = from_params(&p);
                                    let _ = k.end_direct();
                                    taken = false;
                                    applied_gen = shared.hw_gen.load(Ordering::Relaxed);
                                    Some(hw_mode_name(p.mode).to_string())
                                } else if p.brightness != was.brightness {
                                    c.cur.brightness = p.brightness.min(4) as f32 / 4.0;
                                    Some(format!("Brightness {}%", p.brightness.min(4) as u32 * 25))
                                } else if p.speed != was.speed {
                                    let step = 4 - p.speed.min(4) as usize;
                                    c.cur.speed = [0.4, 0.7, 1.0, 1.6, 2.4][step];
                                    Some(format!("Speed: {}", ["Slowest", "Slow", "Medium", "Fast", "Fastest"][step]))
                                } else {
                                    None
                                };
                                c.save();
                                drop(c);
                                if let Some(m) = msg {
                                    log(&format!("fn key while live: {m}"));
                                    shared.notify(m);
                                }
                            } else if !light.software && enabled {
                                let hw = from_params(&p);
                                let msg = if p.mode != stored.unwrap().mode {
                                    hw_mode_name(p.mode).to_string()
                                } else if p.brightness != stored.unwrap().brightness {
                                    format!("Brightness {}%", p.brightness as u32 * 25)
                                } else {
                                    format!("Keyboard: {} updated", hw_mode_name(p.mode))
                                };
                                shared.cfg.lock().unwrap().cur.hw = hw;
                                log(&format!("fn key: {msg}"));
                                shared.notify(msg);
                            }
                        }
                        stored = Some(p);
                    }
                    Err(_) => fails += 2,
                }
            }

            let light = shared.cfg.lock().unwrap().cur.clone();
            if let Some(cur) = stored {
                if !light.software {
                    // --- keyboard memory mode ------------------------------------
                    let want = to_params(&light.hw, enabled);
                    let g = shared.hw_gen.load(Ordering::Relaxed);
                    if taken || g != applied_gen || (!enabled && cur.brightness != 0) {
                        if taken {
                            let _ = k.end_direct();
                            sent.clear();
                        }
                        applied_gen = g;
                        shared.hw_pending.store(false, Ordering::Relaxed);
                        if cur != want {
                            match k.write_params(&want) {
                                Ok(()) => {
                                    stored = Some(want);
                                    log(&format!("wrote hw params {want:?}"));
                                }
                                Err(e) => {
                                    fails += 2;
                                    shared.status.lock().unwrap().note = Some(format!("Could not apply: {e}"));
                                }
                            }
                        }
                        taken = false;
                    }
                } else {
                    // --- app effects: park in custom mode, then stream ------------
                    if !taken {
                        // Live colours override whatever effect is stored, so nothing needs
                        // rewriting - unless the stored brightness is zero, which blanks them too.
                        if cur.brightness == 0 {
                            let lit = HwParams { brightness: 4, ..cur };
                            match k.write_params(&lit) {
                                Ok(()) => stored = Some(lit),
                                Err(e) => {
                                    fails += 2;
                                    log(&format!("could not raise brightness: {e}"));
                                }
                            }
                        }
                        taken = stored.is_some_and(|s| s.brightness > 0);
                        if taken {
                            log("live control started");
                        }
                        sent.clear();
                        applied_gen = shared.hw_gen.load(Ordering::Relaxed);
                        shared.hw_pending.store(false, Ordering::Relaxed);
                    }
                    if taken {
                        let buf = slot_buffer(crate::layout::LEDS, &cols);
                        let chunks = buf.len().div_ceil(CHUNK);
                        n_chunks = chunks.max(1);
                        if sent.len() != buf.len() {
                            sent = vec![0; buf.len()];
                            valid = vec![false; chunks];
                        }
                        // Periodic full resend so the board recovers after sleeping.
                        if last_full.elapsed() > Duration::from_secs(3) {
                            last_full = Instant::now();
                            valid.iter_mut().for_each(|v| *v = false);
                        }
                        // The radio carries ~55 packets a second, so spend them where they show:
                        // the chunks that changed most go first, and waiting raises priority.
                        if age.len() != chunks {
                            age = vec![0; chunks];
                        }
                        let mut order: Vec<(u32, usize)> = (0..chunks)
                            .filter_map(|c| {
                                let (a, b) = (c * CHUNK, ((c + 1) * CHUNK).min(buf.len()));
                                if valid[c] && sent[a..b] == buf[a..b] {
                                    age[c] = 0;
                                    return None;
                                }
                                let diff: u32 = if valid[c] {
                                    sent[a..b].iter().zip(&buf[a..b]).map(|(x, y)| x.abs_diff(*y) as u32).sum()
                                } else {
                                    u32::MAX / 64
                                };
                                age[c] += 1;
                                Some((diff.saturating_mul(age[c]), c))
                            })
                            .collect();
                        order.sort_unstable_by(|x, y| y.0.cmp(&x.0));
                        if !snappy {
                            // Ambient animation: repaint in a fixed, evenly spread rotation so
                            // every key is refreshed at the same steady rhythm.
                            let waiting: Vec<bool> = (0..chunks).map(|c| order.iter().any(|o| o.1 == c)).collect();
                            order = (0..chunks)
                                .map(|i| (0, (rot + i * 5) % chunks))
                                .filter(|o| waiting[o.1])
                                .collect();
                        }
                        let mut pending = 0;
                        for (_, c) in order {
                            let (a, b) = (c * CHUNK, ((c + 1) * CHUNK).min(buf.len()));
                            if pending > 0 && Instant::now() >= deadline {
                                // Out of time: the rest is re-rendered and sent next frame.
                                pending = usize::MAX;
                                break;
                            }
                            match k.send_direct_chunk(a, &buf[a..b]) {
                                Ok(()) => {
                                    sent[a..b].copy_from_slice(&buf[a..b]);
                                    valid[c] = true;
                                    age[c] = 0;
                                    if !snappy {
                                        rot = (c + 5) % chunks;
                                    }
                                    packets += 1;
                                    fails = 0;
                                    last_ok = Instant::now();
                                    pending += 1;
                                }
                                Err(_) => {
                                    fails += 1;
                                    pending = usize::MAX;
                                    break;
                                }
                            }
                        }
                        if pending != usize::MAX {
                            refreshes += 1;
                        }
                        // A still picture sends nothing, and the keyboard drops back to its own
                        // stored effect when the stream goes quiet - so keep a trickle going.
                        if pending == 0 && last_sent.elapsed() > Duration::from_millis(120) {
                            let c = rot % chunks;
                            rot = (rot + 1) % chunks;
                            let (a, b) = (c * CHUNK, ((c + 1) * CHUNK).min(buf.len()));
                            match k.send_direct_chunk(a, &buf[a..b]) {
                                Ok(()) => {
                                    packets += 1;
                                    fails = 0;
                                    last_ok = Instant::now();
                                }
                                Err(_) => fails += 1,
                            }
                            last_sent = Instant::now();
                        } else if pending != 0 {
                            last_sent = Instant::now();
                        }
                    }
                }
            }

            }
            if !asleep && fails >= 6 && last_ok.elapsed() > Duration::from_millis(1200) {
                asleep = true;
                fails = 0;
                log(&format!("lost after {}s", connected_at.elapsed().as_secs()));
                let mut st = shared.status.lock().unwrap();
                st.connected = false;
                st.awake_secs = 0;
                st.text = "Keyboard is asleep - press any key on it".into();
            }
        }

        if unplugged {
            kb = None;
            asleep = false;
            stored = None;
            last_try = Instant::now();
            let mut st = shared.status.lock().unwrap();
            st.connected = false;
            st.text = "Keyboard unplugged".into();
        }

        if stat_t.elapsed() >= Duration::from_millis(500) {
            let secs = stat_t.elapsed().as_secs_f32();
            let mut st = shared.status.lock().unwrap();
            st.pps = packets as f32 / secs;
            st.fps = (refreshes as f32 / secs).max(st.pps / n_chunks as f32);
            if kb.is_some() && !asleep {
                st.awake_secs = connected_at.elapsed().as_secs();
            }
            (stat_t, packets, refreshes) = (Instant::now(), 0, 0);
        }

        let now = Instant::now();
        if now < deadline {
            std::thread::sleep(deadline - now);
        }
    }
}
