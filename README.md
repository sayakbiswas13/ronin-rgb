<p align="center"><img src="assets/logo-512.png" width="120" alt="Ronin RGB logo"></p>
<h1 align="center">Ronin RGB</h1>
<p align="center">Lighting control for the EvoFox Ronin Wireless keyboard, written in Rust.</p>

![Ronin RGB window](assets/screenshot.png)

Ronin RGB is a small Windows app that controls the lighting of the EvoFox Ronin Wireless
keyboard over its 2.4G dongle or USB-C cable. It is an unofficial project and is not affiliated with EvoFox.

## What it does

- **Built-in effects** – picks any of the keyboard's 18 stored effects, with brightness, speed,
  direction and colour. These live in the keyboard's memory and keep running with the app closed.
- **Live effects** – about 30 extra effects streamed from the app: ambient (aurora, plasma, fire,
  ocean…), typing-reactive, playful (fireworks, life, bounce) and useful (CPU meter, per-key paint).
- **Music** – listens to whatever the PC is playing, tracks the tempo and lights the keys on the
  beat: Music visualiser, Beat pulse, Beat burst and Bass drops.
- **Mouse follow** – a band of light follows the cursor; clicks flash white.
- **Paint** – colour keys one by one and save the layout into the keyboard's memory.
- **Lives in the system tray** – closing or minimising the window hides it there and the lights
  keep running; right-click the tray icon to quit.
- **Profiles**, global `Ctrl + Alt` shortcuts, start with Windows, and a keep-awake option that
  stops the keyboard from sleeping while the app runs.

## Install

Download `RoninRGB.exe` from the [latest release](../../releases/latest) and run it. There is no
installer. Settings are stored in `%APPDATA%\RoninRGB\settings.json`.

The exe is signed with a self-signed certificate, which Windows does not trust by default, so
SmartScreen may still show a warning (choose *More info* then *Run anyway*).

## Good to know

- Works over the 2.4G dongle (USB ID `320F:5088`) and the USB-C cable (`320F:5055`) on Windows 11.
- The wireless link carries about 55 lighting packets a second, so live effects repaint the whole
  board roughly 4–5 times a second; ambient effects are slowed to stay smooth at that rate. Over the
  USB-C cable the link is about nine times faster and live effects run at around 40 repaints a second.
  Built-in effects run inside the keyboard and are always fully smooth.
- Live effects need the app running; when it closes the keyboard returns to its stored effect.
- The keyboard only reports its own `Fn` shortcuts after the keys are released.
- Close the official EvoFox software while using this app; both talk to the same device.

## Build from source

Requires Rust 1.85 or newer and the MSVC toolchain.

```
cargo build --release
```

The exe is written to `target\release\ronin-rgb.exe`.

## License

MIT
