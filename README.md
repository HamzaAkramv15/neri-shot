# neri-shot

English · [Русский](README.ru.md)

A screenshot tool for Wayland: the screen freezes, you select, mark up, copy or save, read the text
or a QR code off it. Works on any compositor with layer-shell and screencopy (niri, Hyprland, Sway,
river, KDE). Part of the [Neri](https://github.com/HamzaAkramv15/neri) desktop, and works on its own:
no neri shell needed.

| neutral look (`plain`) | pixel look (`neri`) |
|---|---|
| ![neri-shot in the neutral look](.github/assets/plain.png) | ![neri-shot in the pixel look](.github/assets/pixel.png) |

## What it does

- An area (with the overlay), the focused window (on niri, taken by niri itself, rounded corners and all) or a whole screen (instant, no overlay), on every monitor at once, HiDPI and fractional
  scales included (1.25 cuts exactly what you selected).
- Marks: pen, frame, arrow, marker, mosaic to hide things, numbered dots, in six colours and three
  widths; undo and redo.
- A colour picker with a loupe: the colour under the cursor as `#rrggbb` into the clipboard.
- Text from the selection (tesseract, English and Russian on the same picture) and QR codes (zbar)
  into the clipboard.
- Copy, save into a folder, or «save as» through neri-files' dialog (or zenity); a notification with
  a thumbnail and «open» and «folder» buttons.

## Install

**One file** (x86_64, glibc 2.34 or newer) and `grim` and `wl-clipboard` from your distribution:

```sh
curl -LO https://github.com/HamzaAkramv15/neri/releases/latest/download/neri-shot
chmod +x neri-shot
./neri-shot install
```

No Rust and no root. `install` asks the language and the look, lists what it will change and writes
into `~/.local` only after your yes (`--yes` takes the defaults).

**From source** (Rust 1.89 or newer): `git clone https://github.com/HamzaAkramv15/neri-shot`, then
`cargo build --release --locked` and `target/release/neri-shot install`. The drawing library,
neri-px, comes with the build from the [Neri](https://github.com/HamzaAkramv15/neri) repository.

`neri-shot deps` lists what it uses: grim and wl-clipboard; optional tesseract with the `eng` and
`rus` data (text), zbar (QR), neri-files or zenity («save as»). `neri-shot uninstall` takes
everything back.

## Use

Bind it to a key in your compositor, for example in niri:

```kdl
binds {
    Print { spawn "neri-shot"; }
    Shift+Print { spawn "neri-shot" "screen"; }
}
```

```sh
neri-shot [area|window|screen] [--delay SECONDS]   # a second start closes the open overlay
neri-shot pick                                     # the colour picker (Super+/ in neri): see below
neri-shot ocr FILE                                 # the text of a picture to stdout
neri-shot shot -o DIR                              # the overlay as PNG without Wayland
```

Everything can be done from the keyboard. `?` (or F1) opens the cheat sheet in the overlay; a hint line under the mode bar shows the keys that fit the moment. Letters go by the physical key, so they work in any keyboard layout. The overlay answers to no key with Alt or Super held, so the compositor's own binds (Super+…, Alt+Tab, Alt+F4, Print, Ctrl+Print) are untouched.

| Keys | |
|---|---|
| A, W, S (or F) | area, window, screen (before a region exists); Tab and Shift+Tab go round the three |
| Space | area: set the first corner, move the second with the arrows, Space again fixes it; window and screen: pick the one under the pointer; with a region: done |
| arrows, Shift+arrows | without a region: move the pointer by 1 or 10 px (window mode: the previous and next window); with one: move it by 1 or 10 px, kept on its monitor |
| Ctrl+arrows (Shift: 10 px) | grow or shrink the region from its bottom right corner (at least 4 px) |
| PgUp, PgDn | the previous and next window |
| Ctrl+A | the whole monitor |
| Enter, Esc | done (copy and save as set below); step back (cheat sheet, marks, region), then leave |
| R or Ctrl+R | record the screen (the region, or the monitor) |
| T | the timer: 3, 5, 10 s |
| Ctrl+P | the mouse pointer in the picture on or off (the picture is taken again); setting `pointer` |
| E | draw on the region (the pen) |
| V P R A M X N I, or 1 … 8 | select, pen, frame, arrow, marker, mosaic, number, colour picker |
| [ ], - = | previous and next colour; thinner and thicker |
| Ctrl+Z, Ctrl+Shift+Z or Ctrl+Y, Del | undo, redo, remove the last mark |
| H | hide or show the marks (hidden marks are not saved) |
| Ctrl+C | copy the region; with nothing selected, the colour under the pointer |
| Ctrl+S, Ctrl+Shift+S | save to the folder; save as… |
| O or Ctrl+O | open the screenshots folder |
| Ctrl+T, Ctrl+Q | text (OCR) or QR code of the region to the clipboard |
| ? or F1 | the cheat sheet |

## Settings

`~/.config/neri/shot.json`:

| Key | Default | What |
|---|---|---|
| `dir` | empty | where to save; empty: `Pictures/Screenshots` |
| `copy`, `save` | `true`, `true` | what «done» does: into the clipboard, into the folder |
| `confirm` | `space` | `space`: done by Space or Enter; `instant`: as soon as you let go of the mouse |
| `loupe` | `true` | the magnifier next to the cursor |
| `notify` | `true` | a notification with the picture |
| `delay` | `3` | the seconds of the ◷ timer button; each press steps 3, 5, 10 seconds and starts the capture; `--delay` is at most 600 |
| `prefix` | `neri` | the start of the file name |
| `recordAudio` | `off` | sound of screen recordings: `off`, `mic` (default microphone), `system` (what is playing) |
| `recordDir` | `` | folder of screen recordings; empty: `~/Videos` |
| `recordFps` | `0` | recording frame rate: `0` as the screen, `30` or `60` |
| `recordQuality` | `normal` | recording quality: `normal`, `high` (larger files), `small` |
| `recordShare` | `false` | after every recording also make a copy under 16 MB for WhatsApp and the like (`name-share.mp4`) |
| `pointer` | `false` | the mouse pointer is part of the picture (Ctrl+P in the overlay) |

## Look and themes

Without any configuration it takes a neutral look: the system font, rounded corners, soft shadows,
light or dark as your system is set. Every part of it can be changed in two files:

| File | What |
|---|---|
| `~/.config/neri/style.json` | the look of every neri program: write a theme once, all of them take it |
| `~/.config/neri/style.shot.json` | what neri-shot does differently (only those keys) |

| Key | Values |
|---|---|
| `preset` | `plain` (neutral) or `neri` (pixel art: whole pixels, notched corners, the Tiny5 font inside the binary) |
| `palette`, `accent` | `blood`, `ash`, `sakura`, `amber`, `venom`, `ice`, `dusk`; or any `#rrggbb`: the rest of the palette is made from it |
| `light` | `true` or `false`; absent: as the system |
| `corners`, `radius` | `notch`, `round` or `square`; the radius in pixels |
| `shadow`, `bevel` | `hard`, `soft` or `none`; a raised edge on buttons |
| `font` | a font family |
| `animations`, `animSpeed` | on or off; their length (0.5 fast, 2 slow) |
| `colors` | any of `bg panel surface surfaceHi codeBg border dim accent deep glow bright selection text textDim textFaint onAccent textHi ok warn` |
| `lang` | `ru`, `en`, `pt-BR`, `es`, `de`, `fr`, `uk`, `pl`; empty: as the system |

The overlay reads them at every start. Inside the neri desktop the shell writes `style.json` itself
and has a «screenshots» settings tab for `shot.json`.

## License

MIT

Screen recording: press the **record** button in the top bar of the overlay (it records the selected area, or the whole monitor; the same button stops it), or run `neri-shot record [screen|area] [--audio]`; the shell binds `Shift+Print`. Needs `wf-recorder`; videos go to `~/Videos`. If `wf-recorder` quits at once (no access to the screen, a folder that cannot be made) you are told so instead of "recording". A stop that does not finish in ten seconds is reported as "did not stop" and can be repeated.

Recording format: H.264 High, yuv420p, level 4.2, bt709 colours tagged and converted to the limited range (so the colours match the screen and the file opens on phones and in WhatsApp), even sides, `+faststart`, AAC sound. The default of `wf-recorder` (VP9 in mp4, full range, untagged) shows washed-out colours and is refused by phones, so it is not used. `neri-shot share FILE` (or the **to share** button in the saved notice) makes `name-share.mp4`: two-pass H.264 plus AAC aimed at 14.5 MB, never above 16 MB (WhatsApp's limit), at most 720p-1080p depending on the length; a recording too long for 16 MB (about 15 minutes) is refused with a message. Needs `ffmpeg` and `ffprobe` (without them the recording still plays, only the moov-first step and the share copy are missing). The proof is `tools/record-colour.sh`: a nested niri shows 14 known colours, the real `record` command records them and the script checks the tags and that every colour is within 4 of the source (2 measured).

When a recording ends and `ffmpeg` is installed, the "recording saved" notice has a **to GIF** button (20 seconds): the GIF (12 frames a second, at most 720 px wide, one palette) lands beside the video as `name-gif.gif`. Without `ffmpeg` it says so and how to install it.

```sh
neri-shot gif FILE [FROM TO]    # a GIF of the whole recording or of the part between two times
neri-shot trim FILE FROM TO     # cut the start and the end without re-encoding: FILE-trim.mp4
```

Times are plain: `90`, `1:30` or `0:01:30.5`; `-` leaves one end open. Trimming copies the streams (`-c copy`), so it is instant and lossless, but the start falls on the keyframe at or before the time you give. Nothing is overwritten: a second trim becomes `-trim-2`. There is no window with two time fields yet; this is the command line.

**Cursor and click highlight:** the mouse pointer is already in the video if the compositor draws it into screen capture (niri does). A highlight of clicks is not possible with what we use: `wf-recorder` has no option for it and `ffmpeg` sees only pictures, not mouse clicks. It would need the compositor or the shell to report clicks, so it is not offered.

### Not built yet, and why

**Pin to screen** (a captured area stays as a floating window on top): it needs its own small Wayland client, a layer-shell surface on the overlay layer with its own buffer, dragging by moving the surface margins, a close gesture, and its own seat, pointer and keyboard handling. The overlay code in this module is built around one capture session (`snap.rs` and `App` own the surfaces), so it cannot be reused for a second, long-lived window without a rewrite; that is far over the size where it is cheap, and it could not be tried safely on the live desktop. It is left out rather than done badly.

**Trim fields in a window:** the trim exists as `neri-shot trim FILE FROM TO` (two plain time fields on the command line). A window would be a second new Wayland client with text entry; not done.

**Scrolling capture** (design only, no code). Three parts are needed:
1. *Scrolling the target by program.* Something must send scroll events to the window being captured: the protocol `zwlr_virtual_pointer_v1` or a libei session through the RemoteDesktop portal. Whether niri offers either has to be checked first; without one, the person would scroll by hand while the tool captures.
2. *Capturing the window again and again.* Each frame is a window capture. The shell already has an in-process screencopy (`kbdcap.rs`) and niri can capture one window; `ext-image-copy-capture-v1` with a toplevel capture source would be the clean way.
3. *Stitching.* Compare each frame with the one before it to find how far it moved: hash every row, find the largest vertical overlap where rows match, and append only the new rows. Rows that are the same in every frame (a sticky header, a footer) are found first and cut out. Stop when a frame equals the previous one (the end) or a size limit is reached. This part is pure code and easy to test on synthetic images, so it can be written as soon as 1 and 2 are settled.

Two shots in the same second never overwrite each other (`name-2.png`), and a slash in `prefix` is replaced by `_`.

## Colour picker (`neri-shot pick`)

The frozen screen, undimmed, with the dashed crosshair and a 17×17 magnifying grid (the middle pixel marked, the colour and the coordinates under it). **Click** or **Enter** picks the colour under the pointer and copies it; **Tab** changes the format (hex, rgb, hsl) and the choice is remembered; the **arrows** move the point by one pixel (**Shift**: ten) for an exact pick; the last twelve picks are in a strip at the bottom (click, or **1–9**, copies one again) with the contrast of the newest against the one before (WCAG ratio and level); **A** makes the newest the accent colour of the desktop (`neri-shell config set accent`; an accent of your own turns off «colours follow the wallpaper»); **Esc** or the right button leaves. The history is `~/.local/state/neri/colorpick.json`.

