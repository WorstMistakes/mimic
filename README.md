# mimic

**Your osu! tablet, live on stream.** mimic is an OBS overlay that shows your tablet at its real size, your exact active area and your pen in real time, with the map's notes and your aim stats from [tosu](https://github.com/KotRikD/tosu).

[Español](README.es.md)

![Customize page](capturas/personalizar-en.png)

## What it shows

- **Your tablet at real scale** with your active area, read straight from your driver. Change the area in the driver and the overlay follows.
- **Your pen in real time**, with a trail, and pressure and hover if you use the OpenTabletDriver plugin.
- **The map's notes on your tablet** while you play: circles, sliders and spinners where you have to hit them, with approach circles, combo colors and numbers from your skin. HR flips them like the game does.
- **A live stats panel**: misses, 300/100/50, aim accuracy, aim error in mm and how much of your area you used, over the map's background with stars and BPM.
- **A summary after each play**: heatmap of where your pen was, every miss (where the circle was and where your pen was), and an aim target with your average offset.
- **Replays are detected** and never saved as your plays.

| Fullscreen game, corner | Game next to a column | Live notes |
|---|---|---|
| ![](capturas/twitch-esquina.png) | ![](capturas/twitch-columna.png) | ![](capturas/notas-en-vivo.png) |

## Works with

- **OpenTabletDriver** (with the included plugin for exact pen position and pressure) and **TabletDriver by hawku / Devocub**. The app finds your driver by itself.
- **tosu** for game data (optional: without it you still get the tablet and pen).
- **OBS** through a Browser Source, or **tosu's in-game overlay**: mimic installs itself as a tosu counter. Windows only for now.

mimic.exe is a small native app (under 1 MB, a few MB of RAM). Game data is read by the overlay straight from tosu.

## Install

Download from [Releases](../../releases):

- **mimic-setup.exe**: installs the app, can start it with Windows and install the OpenTabletDriver plugin.
- **mimic-portable.zip**: unzip and run `mimic.exe`. Nothing is installed; your settings stay in that folder.

The .exe is not signed yet, so Windows may show "Windows protected your PC": click **More info › Run anyway**.

### First steps

1. Open mimic. An icon appears next to the clock: pink when everything works, grey if the driver or tosu is missing.
2. OpenTabletDriver users: run `instalar-plugin-otd.bat` (the installer can do it), restart OTD and enable the **mimic (overlay OBS)** filter.
3. Right-click the icon › **Copy URL for OBS**. In OBS add a **Browser Source** with that URL and the size Customize shows (for example 640 × 360). Keep it at 60 FPS: more won't show on stream and costs osu! performance.
4. Right-click › **Customize** to change colors, images, layout and language (English / Español).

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

Installed: `%APPDATA%\mimic`. Portable or from source: the app folder. Settings, uploaded images, profiles and saved sessions are all there.

## License

[MIT](LICENSE). Fonts: Inter, Space Grotesk and JetBrains Mono (SIL Open Font License).
