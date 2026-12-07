# mimic

**Your osu! tablet, live on stream.** mimic is an OBS overlay that shows your tablet at its real size, your exact active area and your pen in real time. The same data (position, area, size, rotation) is available to any other overlay.

[Español](README.es.md)

![Customize page](capturas/personalizar-en.png)

## What it shows

- **Your tablet at real scale** with your active area, read straight from your driver. Change the area in the driver and the overlay follows.
- **Your pen in real time**, with a trail, and pressure and hover if you use the OpenTabletDriver plugin.
- **Your area's size** in millimetres under the tablet.

## Works with

- **OpenTabletDriver** (with the included plugin for exact pen position and pressure) and **TabletDriver by hawku / Devocub**. The app finds your driver by itself.
- **OBS** through a Browser Source. Windows only for now.

mimic.exe is a small native app (under 1 MB, a few MB of RAM).

## Data for other overlays

mimic.exe serves your tablet data at `http://127.0.0.1:7373`, so your own overlay (a tosu counter, for example) can use it:

- `GET /api/tableta`: a snapshot. `config.full` (tablet size in mm), `config.area` (`w`, `h`, centre `cx`/`cy` and `rot` in degrees), `config.corners` (area corners in mm), `config.screen` and `pen` (`x`, `y` in mm, `inside`, and `p` pressure with the OTD plugin).
- `GET /events`: the same, live (Server-Sent Events). You get `{"type":"config",...}` when the area changes and `{"type":"pen",...}` every time the pen moves, up to 240 times a second.

```js
const es = new EventSource('http://127.0.0.1:7373/events');
es.onmessage = e => { const d = JSON.parse(e.data); if (d.type === 'pen') console.log(d.x, d.y); };
```

## Install

Download from [Releases](../../releases):

- **mimic-setup.exe**: installs the app, can start it with Windows and install the OpenTabletDriver plugin.
- **mimic-portable.zip**: unzip and run `mimic.exe`. Nothing is installed; your settings stay in that folder.

The .exe is not signed yet, so Windows may show "Windows protected your PC": click **More info › Run anyway**.

### First steps

1. Open `mimic.exe` once. Customize opens and an icon appears next to the clock: pink when everything works, grey if the driver is missing.
2. From then on mimic starts by itself, hidden, with Windows (no icon, no windows). To take it out of startup: open `mimic.exe`, right-click the icon and untick **Start with Windows**.
3. If you use OpenTabletDriver: run `instalar-plugin-otd.bat` (the installer can do it), restart OTD and enable the **mimic (overlay OBS)** filter.

### In tosu

mimic installs itself as a tosu counter (`static/mimic`), so it shows up in tosu's list and in its in-game overlay, next to your other counters. In OBS use the URL tosu gives you for **mimic** (for example `http://127.0.0.1:24050/mimic/`) in a 640 × 360 Browser Source at 60 FPS.

It also works without tosu: the URL is `http://127.0.0.1:7373/`.

To change colours, images and language open `http://127.0.0.1:7373/personalizar` (or open `mimic.exe` again).

## Customize

Pick how you stream (fullscreen corner, column next to the game, bottom bar or a free layout where you drag each part), send everything as one source or one source per part, and style the tablet, area and pen with colors, images and animated GIFs. Profiles save whole styles.

## Run from source

mimic.exe is written in Rust (`nativo/`); the overlay and Customize are plain HTML in `overlay/`.

```
cd nativo
cargo run -- --res ..          # tray app using the repo's overlay/
cargo run -- --res .. --demo   # no tablet needed: simulated cursor
```

Build the downloads on Windows with `empaquetar\construir.bat` (needs Rust, plus [Inno Setup](https://jrsoftware.org/isdl.php) for the installer). Pushing a `v*` tag builds them on GitHub Actions and publishes a Release.

## Where your data lives

Installed: `%APPDATA%\mimic`. Portable or from source: the app folder. Settings, uploaded images and profiles are all there.

## License

[MIT](LICENSE). Fonts: Inter, Space Grotesk and JetBrains Mono (SIL Open Font License).
