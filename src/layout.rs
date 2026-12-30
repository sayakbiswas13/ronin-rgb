//! Key layout of the EvoFox Ronin Wireless (79 keys), positions taken from the vendor layout.
pub struct Key {
    pub label: &'static str,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    /// LED number in the keyboard firmware (row * 15 + column).
    pub slot: usize,
    /// Windows virtual-key code (0 = not visible to the OS).
    pub vk: i32,
    pub row: u8,
}

/// Size of one key pitch in layout pixels.
pub const UNIT: f32 = 28.4;
pub const MIN_X: f32 = 111.0;
pub const MIN_Y: f32 = 19.0;
pub const WIDTH: f32 = 460.0;
pub const HEIGHT: f32 = 176.0;

impl Key {
    /// Centre of the key in key units, origin at the top-left of the board.
    pub fn pos(&self) -> (f32, f32) {
        ((self.x + self.w * 0.5 - MIN_X) / UNIT, (self.y + self.h * 0.5 - MIN_Y) / UNIT)
    }
}

pub const KEYS: &[Key] = &[
    Key { label: "Esc", x: 111.0, y: 21.0, w: 20.0, h: 20.0, slot: 0, vk: 0x1b, row: 0 },
    Key { label: "F1", x: 146.0, y: 21.0, w: 21.0, h: 20.0, slot: 1, vk: 0x70, row: 0 },
    Key { label: "F2", x: 175.0, y: 21.0, w: 20.0, h: 20.0, slot: 2, vk: 0x71, row: 0 },
    Key { label: "F3", x: 203.0, y: 21.0, w: 20.0, h: 20.0, slot: 3, vk: 0x72, row: 0 },
    Key { label: "F4", x: 232.0, y: 21.0, w: 20.0, h: 20.0, slot: 4, vk: 0x73, row: 0 },
    Key { label: "F5", x: 267.0, y: 20.0, w: 20.0, h: 21.0, slot: 5, vk: 0x74, row: 0 },
    Key { label: "F6", x: 295.0, y: 20.0, w: 21.0, h: 21.0, slot: 6, vk: 0x75, row: 0 },
    Key { label: "F7", x: 324.0, y: 20.0, w: 20.0, h: 21.0, slot: 7, vk: 0x76, row: 0 },
    Key { label: "F8", x: 352.0, y: 20.0, w: 21.0, h: 21.0, slot: 8, vk: 0x77, row: 0 },
    Key { label: "F9", x: 388.0, y: 20.0, w: 20.0, h: 21.0, slot: 9, vk: 0x78, row: 0 },
    Key { label: "F10", x: 416.0, y: 19.0, w: 20.0, h: 22.0, slot: 10, vk: 0x79, row: 0 },
    Key { label: "F11", x: 444.0, y: 19.0, w: 21.0, h: 22.0, slot: 11, vk: 0x7a, row: 0 },
    Key { label: "F12", x: 473.0, y: 19.0, w: 20.0, h: 22.0, slot: 12, vk: 0x7b, row: 0 },
    Key { label: "Del", x: 508.0, y: 19.0, w: 21.0, h: 22.0, slot: 13, vk: 0x2e, row: 0 },
    Key { label: "`", x: 112.0, y: 61.0, w: 19.0, h: 20.0, slot: 15, vk: 0xc0, row: 1 },
    Key { label: "1", x: 140.0, y: 61.0, w: 20.0, h: 20.0, slot: 16, vk: 0x31, row: 1 },
    Key { label: "2", x: 168.0, y: 60.0, w: 20.0, h: 21.0, slot: 17, vk: 0x32, row: 1 },
    Key { label: "3", x: 197.0, y: 60.0, w: 19.0, h: 21.0, slot: 18, vk: 0x33, row: 1 },
    Key { label: "4", x: 225.0, y: 60.0, w: 20.0, h: 21.0, slot: 19, vk: 0x34, row: 1 },
    Key { label: "5", x: 253.0, y: 60.0, w: 20.0, h: 21.0, slot: 20, vk: 0x35, row: 1 },
    Key { label: "6", x: 282.0, y: 60.0, w: 20.0, h: 21.0, slot: 21, vk: 0x36, row: 1 },
    Key { label: "7", x: 310.0, y: 60.0, w: 20.0, h: 21.0, slot: 22, vk: 0x37, row: 1 },
    Key { label: "8", x: 338.0, y: 60.0, w: 20.0, h: 21.0, slot: 23, vk: 0x38, row: 1 },
    Key { label: "9", x: 367.0, y: 60.0, w: 20.0, h: 21.0, slot: 24, vk: 0x39, row: 1 },
    Key { label: "0", x: 395.0, y: 60.0, w: 20.0, h: 21.0, slot: 25, vk: 0x30, row: 1 },
    Key { label: "-", x: 424.0, y: 60.0, w: 19.0, h: 21.0, slot: 26, vk: 0xbd, row: 1 },
    Key { label: "=", x: 452.0, y: 60.0, w: 20.0, h: 21.0, slot: 27, vk: 0xbb, row: 1 },
    Key { label: "Bksp", x: 480.0, y: 60.0, w: 49.0, h: 21.0, slot: 28, vk: 0x08, row: 1 },
    Key { label: "Tab", x: 111.0, y: 89.0, w: 35.0, h: 20.0, slot: 30, vk: 0x09, row: 2 },
    Key { label: "Q", x: 154.0, y: 88.0, w: 20.0, h: 21.0, slot: 31, vk: 0x51, row: 2 },
    Key { label: "W", x: 183.0, y: 88.0, w: 19.0, h: 21.0, slot: 32, vk: 0x57, row: 2 },
    Key { label: "E", x: 211.0, y: 88.0, w: 20.0, h: 21.0, slot: 33, vk: 0x45, row: 2 },
    Key { label: "R", x: 239.0, y: 88.0, w: 20.0, h: 21.0, slot: 34, vk: 0x52, row: 2 },
    Key { label: "T", x: 267.0, y: 88.0, w: 21.0, h: 21.0, slot: 35, vk: 0x54, row: 2 },
    Key { label: "Y", x: 296.0, y: 88.0, w: 20.0, h: 21.0, slot: 36, vk: 0x59, row: 2 },
    Key { label: "U", x: 324.0, y: 88.0, w: 21.0, h: 21.0, slot: 37, vk: 0x55, row: 2 },
    Key { label: "I", x: 353.0, y: 88.0, w: 20.0, h: 21.0, slot: 38, vk: 0x49, row: 2 },
    Key { label: "O", x: 381.0, y: 88.0, w: 20.0, h: 21.0, slot: 39, vk: 0x4f, row: 2 },
    Key { label: "P", x: 409.0, y: 88.0, w: 21.0, h: 21.0, slot: 40, vk: 0x50, row: 2 },
    Key { label: "[", x: 438.0, y: 88.0, w: 20.0, h: 21.0, slot: 41, vk: 0xdb, row: 2 },
    Key { label: "]", x: 466.0, y: 88.0, w: 20.0, h: 21.0, slot: 42, vk: 0xdd, row: 2 },
    Key { label: "\\", x: 495.0, y: 88.0, w: 34.0, h: 21.0, slot: 43, vk: 0xdc, row: 2 },
    Key { label: "Caps", x: 112.0, y: 117.0, w: 41.0, h: 20.0, slot: 45, vk: 0x14, row: 3 },
    Key { label: "A", x: 161.0, y: 117.0, w: 20.0, h: 20.0, slot: 46, vk: 0x41, row: 3 },
    Key { label: "S", x: 190.0, y: 117.0, w: 19.0, h: 20.0, slot: 47, vk: 0x53, row: 3 },
    Key { label: "D", x: 218.0, y: 117.0, w: 20.0, h: 20.0, slot: 48, vk: 0x44, row: 3 },
    Key { label: "F", x: 246.0, y: 117.0, w: 20.0, h: 20.0, slot: 49, vk: 0x46, row: 3 },
    Key { label: "G", x: 275.0, y: 117.0, w: 20.0, h: 20.0, slot: 50, vk: 0x47, row: 3 },
    Key { label: "H", x: 303.0, y: 117.0, w: 20.0, h: 20.0, slot: 51, vk: 0x48, row: 3 },
    Key { label: "J", x: 331.0, y: 116.0, w: 21.0, h: 21.0, slot: 52, vk: 0x4a, row: 3 },
    Key { label: "K", x: 360.0, y: 116.0, w: 20.0, h: 21.0, slot: 53, vk: 0x4b, row: 3 },
    Key { label: "L", x: 388.0, y: 116.0, w: 20.0, h: 21.0, slot: 54, vk: 0x4c, row: 3 },
    Key { label: ";", x: 417.0, y: 116.0, w: 20.0, h: 21.0, slot: 55, vk: 0xba, row: 3 },
    Key { label: "'", x: 445.0, y: 116.0, w: 20.0, h: 21.0, slot: 56, vk: 0xde, row: 3 },
    Key { label: "Enter", x: 473.0, y: 116.0, w: 56.0, h: 21.0, slot: 58, vk: 0x0d, row: 3 },
    Key { label: "PgUp", x: 551.0, y: 109.0, w: 20.0, h: 21.0, slot: 44, vk: 0x21, row: 3 },
    Key { label: "Shift", x: 112.0, y: 144.0, w: 55.0, h: 22.0, slot: 60, vk: 0xa0, row: 4 },
    Key { label: "Z", x: 175.0, y: 144.0, w: 20.0, h: 22.0, slot: 62, vk: 0x5a, row: 4 },
    Key { label: "X", x: 204.0, y: 144.0, w: 20.0, h: 22.0, slot: 63, vk: 0x58, row: 4 },
    Key { label: "C", x: 233.0, y: 144.0, w: 19.0, h: 22.0, slot: 64, vk: 0x43, row: 4 },
    Key { label: "V", x: 261.0, y: 144.0, w: 20.0, h: 22.0, slot: 65, vk: 0x56, row: 4 },
    Key { label: "B", x: 289.0, y: 144.0, w: 20.0, h: 22.0, slot: 66, vk: 0x42, row: 4 },
    Key { label: "N", x: 317.0, y: 144.0, w: 21.0, h: 22.0, slot: 67, vk: 0x4e, row: 4 },
    Key { label: "M", x: 346.0, y: 144.0, w: 20.0, h: 22.0, slot: 68, vk: 0x4d, row: 4 },
    Key { label: ",", x: 374.0, y: 144.0, w: 20.0, h: 22.0, slot: 69, vk: 0xbc, row: 4 },
    Key { label: ".", x: 403.0, y: 144.0, w: 20.0, h: 22.0, slot: 70, vk: 0xbe, row: 4 },
    Key { label: "/", x: 431.0, y: 144.0, w: 20.0, h: 22.0, slot: 71, vk: 0xbf, row: 4 },
    Key { label: "Shift", x: 460.0, y: 144.0, w: 40.0, h: 22.0, slot: 72, vk: 0xa1, row: 4 },
    Key { label: "Up", x: 509.0, y: 144.0, w: 20.0, h: 22.0, slot: 73, vk: 0x26, row: 4 },
    Key { label: "PgDn", x: 551.0, y: 137.0, w: 20.0, h: 22.0, slot: 59, vk: 0x22, row: 4 },
    Key { label: "Ctrl", x: 112.0, y: 173.0, w: 27.0, h: 22.0, slot: 75, vk: 0xa2, row: 5 },
    Key { label: "Win", x: 147.0, y: 173.0, w: 28.0, h: 22.0, slot: 76, vk: 0x5b, row: 5 },
    Key { label: "Alt", x: 183.0, y: 173.0, w: 27.0, h: 22.0, slot: 77, vk: 0xa4, row: 5 },
    Key { label: "", x: 219.0, y: 173.0, w: 168.0, h: 21.0, slot: 81, vk: 0x20, row: 5 },
    Key { label: "Alt", x: 396.0, y: 173.0, w: 27.0, h: 21.0, slot: 85, vk: 0xa5, row: 5 },
    Key { label: "Fn", x: 431.0, y: 173.0, w: 28.0, h: 21.0, slot: 86, vk: 0x00, row: 5 },
    Key { label: "Left", x: 481.0, y: 172.0, w: 20.0, h: 22.0, slot: 87, vk: 0x25, row: 5 },
    Key { label: "Down", x: 509.0, y: 172.0, w: 21.0, h: 22.0, slot: 88, vk: 0x28, row: 5 },
    Key { label: "Right", x: 538.0, y: 172.0, w: 20.0, h: 22.0, slot: 89, vk: 0x27, row: 5 },
];

/// Number of LED positions the firmware addresses (6 rows of 15).
pub const LEDS: usize = 90;
