//! Persistent settings (stored as JSON in %APPDATA%\RoninRGB\settings.json).
use crate::layout::KEYS;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Effect {
    RainbowWave,
    Spiral,
    Plasma,
    Aurora,
    Fire,
    Ocean,
    Matrix,
    Starfield,
    Scanner,
    Pulse,
    Breathing,
    ColorCycle,
    Lightning,
    Rain,
    Confetti,
    Comet,
    ReactiveRipple,
    ReactiveFade,
    Heatmap,
    Paint,
    MouseFollow,
    AudioSpectrum,
    AudioBeat,
    AudioWave,
    AudioRipples,
    CpuMeter,
    /// Retired effect, kept only so settings files that name it still load.
    Clock,
    Fireworks,
    Bounce,
    Life,
}

pub struct EffectInfo {
    pub effect: Effect,
    pub name: &'static str,
    pub desc: &'static str,
    /// Whether the two palette colours / rainbow switch change the look.
    pub palette: bool,
    pub group: &'static str,
}

const fn e(effect: Effect, name: &'static str, desc: &'static str, palette: bool, group: &'static str) -> EffectInfo {
    EffectInfo { effect, name, desc, palette, group }
}

pub const GROUPS: &[&str] = &["Ambient", "Music", "Mouse & typing", "Playful", "Useful"];

pub const EFFECTS: &[EffectInfo] = &[
    e(Effect::RainbowWave, "Wave", "A colour wave sweeping across the board at any angle", true, "Ambient"),
    e(Effect::Spiral, "Spiral", "Colours rotating around the centre", true, "Ambient"),
    e(Effect::Plasma, "Plasma", "Slow liquid colour blobs", true, "Ambient"),
    e(Effect::Aurora, "Aurora", "Northern-lights curtains drifting sideways", true, "Ambient"),
    e(Effect::Fire, "Fire", "Flames rising from the bottom row", false, "Ambient"),
    e(Effect::Ocean, "Ocean", "Deep blue swell with bright wave crests", false, "Ambient"),
    e(Effect::Starfield, "Starfield", "Keys twinkle at random over a background", true, "Ambient"),
    e(Effect::Scanner, "Scanner", "A light bar sweeping left and right", true, "Ambient"),
    e(Effect::Pulse, "Pulse", "Rings expanding from the centre", true, "Ambient"),
    e(Effect::Breathing, "Breathing", "The whole board fades in and out", true, "Ambient"),
    e(Effect::ColorCycle, "Colour cycle", "The whole board shifts colour together", true, "Ambient"),
    e(Effect::Lightning, "Lightning", "Random flashes over a dark sky", true, "Ambient"),
    e(Effect::Rain, "Rain", "Random keys light up and fade", true, "Ambient"),
    e(Effect::AudioSpectrum, "Music visualiser", "The whole spectrum across the keys, sub-bass on the left to treble on the right", true, "Music"),
    e(Effect::AudioBeat, "Beat pulse", "All keys kick on the beat; rows add bass at the bottom up to treble on top", true, "Music"),
    e(Effect::AudioWave, "Beat burst", "Bass in the middle, treble at the edges, pushed outward by every beat", true, "Music"),
    e(Effect::AudioRipples, "Bass drops", "Beats throw rings, mids glow underneath, treble sparkles", true, "Music"),
    e(Effect::MouseFollow, "Mouse follow", "A band of light follows your cursor; clicks flash white", true, "Mouse & typing"),
    e(Effect::ReactiveRipple, "Typing ripple", "Each key press sends out a ripple", true, "Mouse & typing"),
    e(Effect::ReactiveFade, "Typing glow", "Pressed keys light up and fade out", true, "Mouse & typing"),
    e(Effect::Heatmap, "Typing heatmap", "Keys you use most glow hottest", false, "Mouse & typing"),
    e(Effect::Matrix, "Matrix rain", "Falling code streaks", true, "Playful"),
    e(Effect::Fireworks, "Fireworks", "Rockets climb and burst into rings", true, "Playful"),
    e(Effect::Bounce, "Bouncing orbs", "Glowing balls bouncing around the board", true, "Playful"),
    e(Effect::Life, "Game of Life", "Conway's cellular automaton playing itself", true, "Playful"),
    e(Effect::Comet, "Comet", "A comet snaking through every row", true, "Playful"),
    e(Effect::Confetti, "Confetti", "Fast random pops in random colours", false, "Playful"),
    e(Effect::CpuMeter, "CPU meter", "A bar that fills and turns red as your CPU works harder", false, "Useful"),
    e(Effect::Paint, "Per-key paint", "Paint every key yourself", false, "Useful"),
];

/// Built-in effects of the keyboard firmware (mode byte, name).
pub const HW_MODES: &[(u8, &str)] = &[
    (0x01, "Corrugated"),
    (0x02, "Cloud"),
    (0x03, "Serpentine"),
    (0x04, "Spectrum"),
    (0x05, "Breath"),
    (0x06, "Static"),
    (0x07, "Reaction"),
    (0x08, "Ripples"),
    (0x09, "Traverse"),
    (0x0A, "Stars"),
    (0x0B, "Flowers"),
    (0x0C, "Roll"),
    (0x0D, "Wave"),
    (0x0E, "Cartoon"),
    (0x0F, "Rain"),
    (0x10, "Scan"),
    (0x11, "Surmount"),
    (0x12, "Speed"),
    (0x14, "My painted keys"),
];

/// Settings of the keyboard's own stored effect, in UI terms.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Hw {
    pub mode: u8,
    /// 0 (off) ..= 4
    pub brightness: u8,
    /// 0 (slow) ..= 4 (fast)
    pub speed: u8,
    pub reverse: bool,
    pub random: bool,
    pub color: [u8; 3],
}

impl Default for Hw {
    fn default() -> Self {
        Hw { mode: 0x04, brightness: 4, speed: 2, reverse: false, random: true, color: [0, 200, 255] }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lighting {
    /// true: effects rendered by this app. false: the keyboard's built-in effects.
    pub software: bool,
    pub effect: Effect,
    pub speed: f32,
    pub brightness: f32,
    pub scale: f32,
    pub angle: f32,
    pub rainbow: bool,
    pub c0: [u8; 3],
    pub c1: [u8; 3],
    pub bg: [u8; 3],
    pub paint: Vec<[u8; 3]>,
    pub hw: Hw,
}

impl Default for Lighting {
    fn default() -> Self {
        Lighting {
            software: true,
            effect: Effect::RainbowWave,
            speed: 1.0,
            brightness: 1.0,
            scale: 1.0,
            angle: 20.0,
            rainbow: true,
            c0: [0, 200, 255],
            c1: [255, 0, 170],
            bg: [0, 0, 0],
            paint: vec![[0, 160, 255]; KEYS.len()],
            hw: Hw::default(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    pub cur: Lighting,
    pub profiles: BTreeMap<String, Lighting>,
    pub fps: u32,
    /// Hand lighting back to the keyboard's stored effect when the app closes.
    pub restore_on_exit: bool,
    /// Master switch: false turns every light off.
    pub enabled: bool,
    /// Global Ctrl+Alt shortcuts.
    pub hotkeys: bool,
    /// Small on-screen pop-up when a shortcut changes something.
    pub toasts: bool,
    /// Ping the keyboard regularly so it does not fall asleep while the app runs.
    pub keep_awake: bool,
}

impl Default for Config {
    fn default() -> Self {
        let mut profiles = BTreeMap::new();
        let base = Lighting::default();
        profiles.insert("Cyber wave".to_string(), Lighting { rainbow: false, angle: 35.0, ..base.clone() });
        profiles.insert("Campfire".to_string(), Lighting { effect: Effect::Fire, ..base.clone() });
        profiles.insert(
            "Matrix".to_string(),
            Lighting { effect: Effect::Matrix, rainbow: false, c0: [0, 255, 70], ..base.clone() },
        );
        profiles.insert(
            "Typing ripple".to_string(),
            Lighting { effect: Effect::ReactiveRipple, bg: [6, 0, 24], ..base.clone() },
        );
        Config { cur: base, profiles, fps: 60, restore_on_exit: true, enabled: true, hotkeys: true, toasts: true, keep_awake: true }
    }
}

fn path() -> PathBuf {
    let dir = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(|| PathBuf::from("."));
    dir.join("RoninRGB").join("settings.json")
}

impl Config {
    pub fn load() -> Config {
        let mut c: Config = std::fs::read_to_string(path())
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        c.cur.paint.resize(KEYS.len(), [0, 0, 0]);
        for p in c.profiles.values_mut() {
            p.paint.resize(KEYS.len(), [0, 0, 0]);
        }
        for l in std::iter::once(&mut c.cur).chain(c.profiles.values_mut()) {
            if l.effect == Effect::Clock {
                l.effect = Effect::RainbowWave;
            }
        }
        c.fps = c.fps.clamp(5, 120);
        c
    }

    pub fn save(&self) {
        let p = path();
        if let Some(d) = p.parent() {
            let _ = std::fs::create_dir_all(d);
        }
        if let Ok(s) = serde_json::to_string_pretty(self) {
            let _ = std::fs::write(p, s);
        }
    }
}
