// Colour picker (`neri-shot pick`, Super+/): the frozen screen with the magnifying grid and the crosshair of the area picker,
// but for colours. Click (or Enter) picks the colour under the pointer and copies it in the chosen format; Tab changes the
// format (hex, rgb, hsl) and the choice is remembered; arrows move the point by one pixel (Shift: ten) for exact picks; the last
// twelve picks sit in a strip at the bottom (click copies one again, 1–9 too), with the contrast between the two newest;
// «A» makes the newest the accent colour of the desktop; Esc or the right button leaves. History: ~/.local/state/neri/colorpick.json.
// i18n: Russian keys like everywhere (the table in i18n.rs)

use crate::draw::{Act, Ui};
use neri_px::font::PX;
use neri_px::gfx::{BoxStyle, Img, C, R};
use neri_px::ui::{Cur, Tone};
use std::path::PathBuf;
use std::time::Instant;

pub const KEEP: usize = 12;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fmt {
    Hex,
    Rgb,
    Hsl,
}

impl Fmt {
    pub fn next(self) -> Fmt {
        match self {
            Fmt::Hex => Fmt::Rgb,
            Fmt::Rgb => Fmt::Hsl,
            Fmt::Hsl => Fmt::Hex,
        }
    }
    pub fn key(self) -> &'static str {
        match self {
            Fmt::Hex => "hex",
            Fmt::Rgb => "rgb",
            Fmt::Hsl => "hsl",
        }
    }
    pub fn of(s: &str) -> Fmt {
        match s {
            "rgb" => Fmt::Rgb,
            "hsl" => Fmt::Hsl,
            _ => Fmt::Hex,
        }
    }
}

pub struct PickState {
    pub fmt: Fmt,
    /// newest first, 0xRRGGBB
    pub history: Vec<u32>,
    /// the point the arrows move (screen px of the output under the pointer), when it is not where the mouse is
    pub at: Option<(i32, i32)>,
    /// «copied …» for a moment
    pub note: Option<(String, Instant)>,
}

fn file() -> PathBuf {
    neri_px::paths::state_dir().join("colorpick.json")
}

impl PickState {
    pub fn load() -> PickState {
        let v: serde_json::Value = std::fs::read_to_string(file()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let history = v["history"].as_array().map(|a| a.iter().filter_map(|x| x.as_str()).filter_map(parse_hex).take(KEEP).collect()).unwrap_or_default();
        PickState { fmt: Fmt::of(v["format"].as_str().unwrap_or("hex")), history, at: None, note: None }
    }

    pub fn save(&self) {
        let h: Vec<String> = self.history.iter().map(|c| format!("#{c:06x}")).collect();
        let _ = std::fs::create_dir_all(neri_px::paths::state_dir());
        let _ = std::fs::write(file(), serde_json::json!({ "format": self.fmt.key(), "history": h }).to_string());
    }

    /// a new pick goes first; the same colour again moves up instead of doubling
    pub fn push(&mut self, c: u32) {
        self.history.retain(|x| *x != c);
        self.history.insert(0, c);
        self.history.truncate(KEEP);
    }
}

pub fn parse_hex(s: &str) -> Option<u32> {
    u32::from_str_radix(s.trim().trim_start_matches('#'), 16).ok().filter(|v| *v <= 0xffffff)
}

/// the colour as text in the chosen format
pub fn format(c: u32, f: Fmt) -> String {
    let (r, g, b) = ((c >> 16) as u8, (c >> 8) as u8, c as u8);
    match f {
        Fmt::Hex => format!("#{c:06x}"),
        Fmt::Rgb => format!("rgb({r}, {g}, {b})"),
        Fmt::Hsl => {
            let (h, s, l) = hsl(r, g, b);
            format!("hsl({h}, {s}%, {l}%)")
        }
    }
}

/// hue 0–359, saturation and lightness in percent
pub fn hsl(r: u8, g: u8, b: u8) -> (i32, i32, i32) {
    let (r, g, b) = (r as f32 / 255.0, g as f32 / 255.0, b as f32 / 255.0);
    let (mx, mn) = (r.max(g).max(b), r.min(g).min(b));
    let l = (mx + mn) / 2.0;
    let d = mx - mn;
    if d == 0.0 {
        return (0, 0, (l * 100.0).round() as i32);
    }
    let s = d / (1.0 - (2.0 * l - 1.0).abs());
    let h = if mx == r { ((g - b) / d).rem_euclid(6.0) } else if mx == g { (b - r) / d + 2.0 } else { (r - g) / d + 4.0 };
    (((h * 60.0).round() as i32).rem_euclid(360), (s * 100.0).round() as i32, (l * 100.0).round() as i32)
}

fn lin(v: u8) -> f32 {
    let c = v as f32 / 255.0;
    if c <= 0.03928 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// WCAG relative luminance
pub fn luminance(c: u32) -> f32 {
    0.2126 * lin((c >> 16) as u8) + 0.7152 * lin((c >> 8) as u8) + 0.0722 * lin(c as u8)
}

/// WCAG contrast ratio of two colours, 1–21
pub fn contrast(a: u32, b: u32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    (la.max(lb) + 0.05) / (la.min(lb) + 0.05)
}

/// the level of a contrast ratio for ordinary text: AAA (7), AA (4.5), «large text only» (3) or none
pub fn level(ratio: f32) -> &'static str {
    if ratio >= 7.0 {
        "AAA"
    } else if ratio >= 4.5 {
        "AA"
    } else if ratio >= 3.0 {
        "AA large"
    } else {
        "—"
    }
}

/// the colour of the screen point under the overlay's pixel (the snapshot is in physical pixels, the overlay in logical ones)
pub fn sample(img: &Img, x: i32, y: i32, w: i32, h: i32) -> u32 {
    let px = ((x as f64 * img.w as f64 / w.max(1) as f64) as i32).clamp(0, img.w - 1);
    let py = ((y as f64 * img.h as f64 / h.max(1) as f64) as i32).clamp(0, img.h - 1);
    img.px[(py * img.w + px) as usize] & 0xffffff
}

pub const BTN: [&str; KEEP] = ["pick:0", "pick:1", "pick:2", "pick:3", "pick:4", "pick:5", "pick:6", "pick:7", "pick:8", "pick:9", "pick:10", "pick:11"];

/// the whole overlay of the picker over the already drawn frozen frame
pub fn draw(ui: &mut Ui, pk: &PickState, ptr: Option<(i32, i32)>, img: &Img, w: i32, h: i32) {
    let t = ui.t;
    // the crosshair: dashed lines through the point
    if let Some((px, py)) = ptr {
        for x in (0..w).step_by(6) {
            ui.cv.fill(R::new(x, py, 3, 1), C(0xffffffff).alpha(0.7));
            ui.cv.fill(R::new(x, py + 1, 3, 1), C(0xff000000).alpha(0.5));
        }
        for y in (0..h).step_by(6) {
            ui.cv.fill(R::new(px, y, 1, 3), C(0xffffffff).alpha(0.7));
            ui.cv.fill(R::new(px + 1, y, 1, 3), C(0xff000000).alpha(0.5));
        }
        loupe(ui, pk, img, px, py, w, h);
    }
    // the hint bar on top
    let hint = "щёлк — цвет · Tab — формат · стрелки — по пикселю · A — акцентом · Esc — выход";
    let hw = ui.w(PX, hint) + 28;
    let hr = R::new((w - hw) / 2, 16, hw, 28);
    neri_px::orbit::panel(ui, hr, true, &BoxStyle::new(t.panel.alpha(0.96), t.border.lerp(t.red, 0.5)).shadow(3));
    ui.text_center(PX, hr, hint, t.text);
    ui.zone(hr, Act::Btn("none"), Cur::Default);
    // the strip of the last picks
    if !pk.history.is_empty() {
        let sw = 30;
        let n = pk.history.len();
        let strip_w = (n as i32 * (sw + 6) + 6 + 128).max(470);
        let sr = R::new((w - strip_w) / 2, h - 86, strip_w, 70);
        neri_px::orbit::panel(ui, sr, false, &BoxStyle::new(t.panel.alpha(0.96), t.border.lerp(t.red, 0.5)).shadow(4));
        ui.zone(sr, Act::Btn("none"), Cur::Default);
        for (i, c) in pk.history.iter().enumerate() {
            let r = R::new(sr.x + 8 + i as i32 * (sw + 6), sr.y + 8, sw, sw);
            ui.cv.fill(r, C::hex(*c));
            ui.cv.outline(r, if i == 0 { C(0xffffffff) } else { t.border }, 1);
            if i < 9 {
                let lum = luminance(*c);
                ui.cv.text_in(ui.f, PX, R::new(r.x + 3, r.y + 1, 14, 16), &(i + 1).to_string(), if lum > 0.4 { C(0xff000000) } else { C(0xffffffff) });
            }
            ui.zone(r, Act::Btn(BTN[i]), Cur::Pointer);
        }
        let newest = pk.history[0];
        let line = if let Some(&prev) = pk.history.get(1) {
            let ratio = contrast(newest, prev);
            crate::tf!("контраст с прошлым {:.1}:1 {}", "contrast with the last {:.1}:1 {}", "contraste com a última {:.1}:1 {}", ratio, level(ratio))
        } else {
            format(newest, pk.fmt)
        };
        ui.text_in(PX, R::new(sr.x + 8, sr.y + 44, sr.w - 140, 20), &line, t.text_dim);
        neri_px::orbit::btn(ui, R::new(sr.right() - 118, sr.y + 40, 110, 24), "акцентом", "drop", Tone::Ghost, false, true, Act::Btn("pick:accent"));
    }
    if let Some((s, at)) = &pk.note {
        if at.elapsed().as_millis() < 1600 {
            let nw = ui.w(PX, s) + 32;
            let nr = R::new((w - nw) / 2, h - 130, nw, 30);
            neri_px::orbit::panel(ui, nr, true, &BoxStyle::new(t.panel.alpha(0.96), t.red).shadow(3));
            ui.text_center(PX, nr, s, t.text);
            ui.anim = true;
        }
    }
}

/// the magnifying grid: 17 × 17 pixels of the screen, ten times bigger, the middle one marked; under it the colour in the chosen format
fn loupe(ui: &mut Ui, pk: &PickState, img: &Img, px: i32, py: i32, w: i32, h: i32) {
    let t = ui.t;
    let (n, z) = (17, 10);
    let side = n * z;
    let (mut x, mut y) = (px + 30, py + 30);
    if x + side + 8 > w {
        x = px - 30 - side;
    }
    // над лентой выбранных (внизу по центру) и над краем: лупа уходит вверх от курсора
    if y + side + 64 > h - 100 {
        y = (py - 30 - side - 54).max(60);
    }
    let fr = R::new(x - 4, y - 4, side + 8, side + 60);
    neri_px::orbit::panel(ui, fr, false, &BoxStyle::new(t.panel.alpha(0.98), t.red).shadow(4));
    let k = img.w as f32 / w.max(1) as f32;
    let (cx, cy) = ((px as f32 * k) as i32, (py as f32 * k) as i32);
    for j in 0..n {
        for i in 0..n {
            let (sx, sy) = (cx + i - n / 2, cy + j - n / 2);
            let c = if sx >= 0 && sy >= 0 && sx < img.w && sy < img.h { C(img.px[(sy * img.w + sx) as usize] | 0xff000000) } else { C::hex(0) };
            ui.cv.set(R::new(x + i * z, y + j * z, z, z), c);
        }
    }
    for i in 1..n {
        ui.cv.fill(R::new(x + i * z, y, 1, side), C(0xff000000).alpha(0.22));
        ui.cv.fill(R::new(x, y + i * z, side, 1), C(0xff000000).alpha(0.22));
    }
    let c0 = R::new(x + (n / 2) * z, y + (n / 2) * z, z, z);
    ui.cv.outline(R::new(c0.x - 1, c0.y - 1, z + 2, z + 2), C::hex(0x0b0909), 1);
    ui.cv.outline(c0, C(0xffffffff), 1);
    let col = sample(img, px, py, w, h);
    let sw = R::new(x, y + side + 8, 22, 22);
    ui.cv.fill(sw, C::hex(col));
    ui.cv.outline(sw, t.border, 1);
    ui.cv.text_in(ui.f, PX, R::new(x + 30, y + side + 6, side - 30, 22), &format(col, pk.fmt), t.text);
    ui.cv.text_in(ui.f, PX, R::new(x, y + side + 34, side, 18), &format!("{px}, {py}  ·  {}", pk.fmt.key()), t.text_faint);
}

impl crate::app::App {
    fn pick_target(&self) -> Option<(String, i32, i32, i32, i32)> {
        let sn = self.snap.as_ref()?;
        let pk = sn.pick.as_ref()?;
        // no pointer event yet (Enter right after the start): the middle of the first screen, not its corner
        let first = sn.imgs.keys().next().cloned();
        let (out, px, py) = match sn.ptr.clone() {
            Some(p) => p,
            None => {
                let o = first?;
                let (w, h) = self.output_size(&o);
                (o, w / 2, h / 2)
            }
        };
        let (w, h) = self.output_size(&out);
        let (x, y) = pk.at.unwrap_or((px, py));
        Some((out, x.clamp(0, w - 1), y.clamp(0, h - 1), w, h))
    }

    /// pick the colour of the point: into the history, onto the clipboard in the chosen format
    pub fn pick_here(&mut self) {
        let Some((out, x, y, w, h)) = self.pick_target() else { return };
        let Some(img) = self.snap.as_ref().and_then(|s| s.imgs.get(&out).cloned()) else { return };
        let c = sample(&img, x, y, w, h);
        self.pick_commit(c);
    }

    fn pick_commit(&mut self, c: u32) {
        let Some(pk) = self.snap.as_mut().and_then(|s| s.pick.as_mut()) else { return };
        pk.push(c);
        let text = format(c, pk.fmt);
        pk.note = Some((crate::tf!("скопировано {}", "copied {}", "copiado {}", text), Instant::now()));
        pk.save();
        crate::snap::copy_text(&text);
        self.dirty();
    }

    /// the keys of the picker; true — the key was ours
    pub fn pick_key(&mut self, e: &smithay_client_toolkit::seat::keyboard::KeyEvent) -> bool {
        use smithay_client_toolkit::seat::keyboard::Keysym;
        if self.snap.as_ref().is_none_or(|s| s.pick.is_none()) {
            return false;
        }
        let shift = self.mods.shift;
        match e.keysym {
            Keysym::Escape => self.snap_close(),
            Keysym::Tab | Keysym::ISO_Left_Tab => {
                if let Some(pk) = self.snap.as_mut().and_then(|s| s.pick.as_mut()) {
                    pk.fmt = pk.fmt.next();
                    pk.save();
                }
            }
            Keysym::Return | Keysym::KP_Enter | Keysym::space => self.pick_here(),
            Keysym::Left | Keysym::Right | Keysym::Up | Keysym::Down => {
                let d = if shift { 10 } else { 1 };
                let (dx, dy) = match e.keysym {
                    Keysym::Left => (-d, 0),
                    Keysym::Right => (d, 0),
                    Keysym::Up => (0, -d),
                    _ => (0, d),
                };
                if let Some((_, x, y, _, _)) = self.pick_target() {
                    if let Some(pk) = self.snap.as_mut().and_then(|s| s.pick.as_mut()) {
                        pk.at = Some((x + dx, y + dy));
                    }
                }
            }
            _ => match e.raw_code {
                // 1–9: copy that one of the strip again
                2..=10 => self.pick_btn(&format!("pick:{}", e.raw_code - 2)),
                // A: the newest as the accent colour
                30 => self.pick_btn("pick:accent"),
                _ => return true,
            },
        }
        self.dirty();
        true
    }

    /// a button of the strip: «pick:N» copies the N-th again, «pick:accent» makes the newest the desktop's accent
    pub fn pick_btn(&mut self, a: &str) {
        let Some(pk) = self.snap.as_ref().and_then(|s| s.pick.as_ref()) else { return };
        if a == "pick:accent" {
            let Some(&c) = pk.history.first() else { return };
            let hex = format!("#{c:06x}");
            let h2 = hex.clone();
            self.work(move || {
                let _ = std::process::Command::new("neri-shell").args(["config", "set", "accent", &h2]).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).status();
            });
            if let Some(pk) = self.snap.as_mut().and_then(|s| s.pick.as_mut()) {
                pk.note = Some((crate::tf!("акцент рабочего стола: {}", "the desktop's accent: {}", "destaque da área de trabalho: {}", hex), Instant::now()));
            }
        } else if let Some(c) = a.strip_prefix("pick:").and_then(|n| n.parse::<usize>().ok()).and_then(|i| pk.history.get(i).copied()) {
            self.pick_commit(c);
        }
        self.dirty();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_formats() {
        assert_eq!(format(0xff8000, Fmt::Hex), "#ff8000");
        assert_eq!(format(0xff8000, Fmt::Rgb), "rgb(255, 128, 0)");
        assert_eq!(format(0xff8000, Fmt::Hsl), "hsl(30, 100%, 50%)");
        assert_eq!(format(0x000000, Fmt::Hsl), "hsl(0, 0%, 0%)");
        assert_eq!(format(0xffffff, Fmt::Hsl), "hsl(0, 0%, 100%)");
        assert_eq!(format(0x0000ff, Fmt::Hsl), "hsl(240, 100%, 50%)");
    }

    /// WCAG: black on white is 21:1, a colour against itself 1:1, grey #767676 on white just passes AA (4.54)
    #[test]
    fn contrast_follows_wcag() {
        assert!((contrast(0x000000, 0xffffff) - 21.0).abs() < 0.01);
        assert!((contrast(0x336699, 0x336699) - 1.0).abs() < 1e-6);
        let g = contrast(0x767676, 0xffffff);
        assert!(g > 4.5 && g < 4.6, "{g}");
        assert_eq!(level(21.0), "AAA");
        assert_eq!(level(g), "AA");
        assert_eq!(level(3.2), "AA large");
        assert_eq!(level(1.5), "—");
    }

    #[test]
    fn history_keeps_twelve_newest_first_without_doubles() {
        let mut p = PickState { fmt: Fmt::Hex, history: vec![], at: None, note: None };
        for c in 0..20u32 {
            p.push(c);
        }
        assert_eq!(p.history.len(), KEEP);
        assert_eq!(p.history[0], 19);
        p.push(15);
        assert_eq!(p.history[0], 15);
        assert_eq!(p.history.iter().filter(|c| **c == 15).count(), 1, "the same colour moves up");
    }

    #[test]
    fn hex_text_parses_back_and_formats_cycle() {
        assert_eq!(parse_hex("#c82828"), Some(0xc82828));
        assert_eq!(parse_hex("zz"), None);
        assert_eq!(Fmt::Hex.next().next().next(), Fmt::Hex);
        assert_eq!(Fmt::of("hsl"), Fmt::Hsl);
        assert_eq!(Fmt::of("junk"), Fmt::Hex);
    }

    #[test]
    fn sampling_scales_a_hidpi_snapshot() {
        let img = Img { w: 4, h: 2, px: vec![0xff000001, 0xff000002, 0xff000003, 0xff000004, 0xff000005, 0xff000006, 0xff000007, 0xff000008] };
        assert_eq!(sample(&img, 0, 0, 2, 1), 1);
        assert_eq!(sample(&img, 1, 0, 2, 1), 3, "logical x=1 of 2 is physical x=2 of 4");
        assert_eq!(sample(&img, 99, 99, 2, 1), 8, "clamped");
    }
}
