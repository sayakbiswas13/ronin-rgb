//! EVision V2 HID protocol (VID 320F, usage page 0xFF1C, report id 4, 64-byte packets).
//!
//! Packet: [0]=report id, [1..3]=u16 LE sum of bytes 3.., [3]=command, [4]=payload size,
//! [5..7]=u16 LE offset, [7]=status (reply), [8..]=payload (max 56 bytes).
use hidapi::{HidApi, HidDevice};
use std::time::Duration;

pub const VID: u16 = 0x320F;
/// The 2.4G receiver; any other product id is the keyboard itself on a cable.
pub const DONGLE_PID: u16 = 0x5088;
pub const USAGE_PAGE: u16 = 0xFF1C;
const REPORT_ID: u8 = 4;
const PKT: usize = 64;
pub const CHUNK: usize = 56;
/// Live colour packets: the 2.4G link only delivers the first 26 payload bytes, so send
/// 8 whole LEDs (24 bytes) at a time.
pub const DIRECT_CHUNK: usize = 24;

pub const CMD_BEGIN: u8 = 0x01;
pub const CMD_END: u8 = 0x02;
pub const CMD_READ_CAPS: u8 = 0x03;
pub const CMD_READ_CONFIG: u8 = 0x05;
pub const CMD_WRITE_CONFIG: u8 = 0x06;
pub const CMD_WRITE_CUSTOM: u8 = 0x0B;
pub const CMD_DIRECT: u8 = 0x12;
pub const CMD_END_DIRECT: u8 = 0x13;

pub const MODE_CUSTOM: u8 = 0x14;
const BLOCK_LEN: usize = 0x47;

pub type Res<T> = Result<T, String>;

/// Lighting parameters stored in the keyboard's own memory.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HwParams {
    pub mode: u8,
    pub brightness: u8,
    pub speed: u8,
    pub direction: u8,
    pub random: bool,
    pub color: [u8; 3],
}

pub struct Keyboard {
    dev: HidDevice,
    pub product: String,
    /// Number of LED slots in the firmware matrix.
    pub map_size: usize,
    /// True on the USB cable, which carries about nine times what the 2.4G dongle does.
    pub wired: bool,
}

impl Keyboard {
    pub fn open() -> Res<Keyboard> {
        let api = HidApi::new().map_err(|e| e.to_string())?;
        let info = api
            .device_list()
            .find(|d| d.vendor_id() == VID && d.usage_page() == USAGE_PAGE)
            .ok_or("Keyboard not found - plug in the 2.4G dongle or the USB-C cable")?;
        let dev = info.open_device(&api).map_err(|e| format!("Cannot open keyboard: {e}"))?;
        let mut kb = Keyboard {
            dev,
            product: info.product_string().unwrap_or("EVision keyboard").to_string(),
            map_size: 128,
            wired: info.product_id() != DONGLE_PID,
        };
        kb.drain();
        let caps = kb.query(CMD_READ_CAPS, 0, &[], 7, 2, 200)
            .map_err(|_| "Keyboard is asleep or switched off - press any key on it".to_string())?;
        if caps.len() > 5 && caps[5] > 0 {
            kb.map_size = caps[5] as usize;
        }
        Ok(kb)
    }

    /// One request/response exchange. Returns the reply payload.
    pub fn query(&self, cmd: u8, offset: u16, data: &[u8], size: u8, attempts: u32, timeout_ms: i32) -> Res<Vec<u8>> {
        let mut b = [0u8; PKT];
        b[0] = REPORT_ID;
        b[3] = cmd;
        b[4] = size;
        b[5] = offset as u8;
        b[6] = (offset >> 8) as u8;
        b[8..8 + data.len()].copy_from_slice(data);
        let sum: u16 = b[3..].iter().map(|&x| x as u16).sum();
        b[1] = sum as u8;
        b[2] = (sum >> 8) as u8;
        let mut last = String::from("no reply");
        for attempt in 0..attempts {
            if attempt > 0 {
                std::thread::sleep(Duration::from_millis(12));
            }
            self.dev.write(&b).map_err(|e| format!("write: {e}"))?;
            let mut r = [0u8; PKT];
            // Over 2.4G the dongle may answer "busy" (command 0xFF) before the real reply.
            for _ in 0..6 {
                let n = self.dev.read_timeout(&mut r, timeout_ms).map_err(|e| format!("read: {e}"))?;
                if n == 0 {
                    last = "timeout".into();
                    break;
                }
                if r[0] != REPORT_ID || r[1] != b[1] || r[2] != b[2] {
                    continue;
                }
                if r[3] == 0xFF {
                    last = "busy".into();
                    break;
                }
                if r[3] != cmd {
                    continue;
                }
                if r[7] != 0 {
                    return Err(format!("keyboard rejected command {cmd:#04x} (status {})", r[7]));
                }
                let len = (r[4] as usize).min(CHUNK);
                return Ok(r[8..8 + len].to_vec());
            }
        }
        Err(last)
    }

    pub fn read(&self, cmd: u8, mut offset: u16, mut size: usize) -> Res<Vec<u8>> {
        let mut out = Vec::with_capacity(size);
        while size > 0 {
            let n = size.min(CHUNK);
            let part = self.query(cmd, offset, &[], n as u8, 6, 250)?;
            if part.is_empty() {
                return Err("short read".into());
            }
            let got = part.len().min(size);
            out.extend_from_slice(&part[..got]);
            offset += got as u16;
            size -= got;
        }
        Ok(out)
    }

    pub fn write(&self, cmd: u8, mut offset: u16, data: &[u8]) -> Res<()> {
        for chunk in data.chunks(CHUNK) {
            self.query(cmd, offset, chunk, chunk.len() as u8, 6, 250)?;
            offset += chunk.len() as u16;
        }
        Ok(())
    }

    /// Streams one chunk of live colours (software mode). Single attempt, short timeout.
    pub fn send_direct_chunk(&self, offset: usize, data: &[u8]) -> Res<()> {
        self.query(CMD_DIRECT, offset as u16, data, data.len() as u8, 1, 90).map(|_| ())
    }

    /// Leaves software mode; the keyboard resumes its stored effect.
    pub fn end_direct(&self) -> Res<()> {
        self.query(CMD_END_DIRECT, 0, &[], 0, 4, 200).map(|_| ())
    }

    /// The lighting block lives at offset 0: [0]=profile, [1]=mode, [2]=brightness (0-4),
    /// [3]=speed (0 fast - 4 slow), [4]=direction, [5]=random colours, [6..9]=RGB.
    pub fn read_params(&self) -> Res<HwParams> {
        let b = self.query(CMD_READ_CONFIG, 0, &[], 9, 3, 250)?;
        if b.len() < 9 {
            return Err("short read".into());
        }
        Ok(HwParams { mode: b[1], brightness: b[2], speed: b[3], direction: b[4], random: b[5] != 0, color: [b[6], b[7], b[8]] })
    }

    /// Runs `f` between begin/end-configure, always closing the session.
    fn configure<T>(&self, f: impl FnOnce() -> Res<T>) -> Res<T> {
        self.query(CMD_BEGIN, 0, &[], 0, 6, 250)?;
        let r = f();
        let e = self.query(CMD_END, 0, &[], 0, 6, 250);
        let v = r?;
        e?;
        Ok(v)
    }

    /// Stores lighting parameters in the keyboard (persists without this app running).
    /// The firmware only erases its flash when the whole 71-byte block is rewritten from
    /// offset 0 (as the vendor software does); partial writes can only clear bits.
    pub fn write_params(&self, p: &HwParams) -> Res<()> {
        let mut b = self.read(CMD_READ_CONFIG, 0, BLOCK_LEN)?;
        b[1] = p.mode;
        b[2] = p.brightness;
        b[3] = p.speed;
        b[4] = p.direction;
        b[5] = if p.random { 0xFF } else { 0 };
        b[6..9].copy_from_slice(&p.color);
        self.configure(|| self.write(CMD_WRITE_CONFIG, 0, &b))?;
        match self.read_params() {
            Ok(r) if r == *p => Ok(()),
            Ok(_) => Err("keyboard did not keep the new settings".into()),
            Err(e) => Err(e),
        }
    }

    /// Stores a per-key colour map (3 bytes per firmware slot) in custom slot 0.
    pub fn write_custom(&self, slots: &[u8]) -> Res<()> {
        self.configure(|| self.write(CMD_WRITE_CUSTOM, 0, slots))
    }

    pub fn drain(&self) {
        let mut r = [0u8; PKT];
        while let Ok(n) = self.dev.read_timeout(&mut r, 3) {
            if n == 0 {
                break;
            }
        }
    }
}

/// Set whenever the keyboard announces that one of its own Fn shortcuts changed something.
pub static FN_EVENT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Listens on the dongle's media-key channel. The keyboard sends a short report there at
/// the moment it applies an Fn shortcut, well before a routine settings check would notice.
pub fn watch_fn_events() {
    std::thread::spawn(|| loop {
        if let Ok(api) = HidApi::new() {
            let dev = api
                .device_list()
                .find(|d| d.vendor_id() == VID && d.usage_page() == 0x000C)
                .and_then(|d| d.open_device(&api).ok());
            if let Some(dev) = dev {
                let mut b = [0u8; PKT];
                loop {
                    match dev.read_timeout(&mut b, 1000) {
                        Ok(n) if n > 0 => FN_EVENT.store(true, std::sync::atomic::Ordering::Relaxed),
                        Ok(_) => {}
                        Err(_) => break,
                    }
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_secs(2));
    });
}
