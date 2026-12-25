// Скриншоты: экран замораживается (grim), поверх — оверлей на каждом мониторе: вуаль, выделение
// «бегущими муравьями» с ручками, лупа с пиксельной сеткой и пипеткой, панель инструментов (перо,
// рамка, стрелка, маркер, мозаика, номерки), палитра из темы. Enter — готово: в буфер и/или в папку,
// уведомление с миниатюрой. Режимы: область, окно (раскладка niri; на других композиторах окон
// не видно, щелчок берёт весь экран), экран. Таймер — 3/5/10 с.

pub use crate::draw::paint;
use crate::app::{App, Msg};
use smithay_client_toolkit::seat::keyboard::KeyEvent;
use std::collections::HashMap;
use neri_px::gfx::{Canvas, Img, C, R};
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Instant;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Area,
    Window,
    Screen,
    /// пипетка: `neri-shot pick` (pick.rs)
    Pick,
}

impl Mode {
    /// the command-line word that starts this mode (`neri-shot area`)
    pub fn word(self) -> &'static str {
        match self {
            Mode::Area => "area",
            Mode::Window => "window",
            Mode::Screen => "screen",
            Mode::Pick => "pick",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Select,
    Pen,
    Rect,
    Arrow,
    Marker,
    Mosaic,
    Count,
    /// пипетка: щелчок копирует цвет точки как #rrggbb
    Pick,
}

pub const TOOLS: &[(Tool, &str, &str, &str)] = &[
    (Tool::Select, "cursor", "t:select", "выделение"),
    (Tool::Pen, "pen", "t:pen", "перо"),
    (Tool::Rect, "rect", "t:rect", "рамка"),
    (Tool::Arrow, "arrow", "t:arrow", "стрелка"),
    (Tool::Marker, "marker", "t:marker", "маркер"),
    (Tool::Mosaic, "mosaic", "t:mosaic", "мозаика"),
    (Tool::Count, "count", "t:count", "номерок"),
    (Tool::Pick, "drop", "t:pick", "пипетка"),
];
pub(crate) const COLOR_ACTS: [&str; 6] = ["c:0", "c:1", "c:2", "c:3", "c:4", "c:5"];

#[derive(Clone, Debug)]
pub struct Mark {
    pub tool: Tool,
    pub pts: Vec<(i32, i32)>,
    pub color: C,
    pub size: i32,
    pub n: u32,
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Drag {
    New(i32, i32),
    Move(i32, i32, R),
    /// ручка: 0..8 по часовой с левого верхнего угла, исходный прямоугольник
    Handle(u8, R),
    Draw,
}

/// what the text / QR reader tells on the overlay while it works and when it found nothing
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Note {
    /// reading the picture (qr or text)
    Reading(bool),
    /// nothing found (qr or text)
    NotFound(bool),
}

pub struct Snap {
    pub imgs: HashMap<String, Rc<Img>>,
    pub mode: Mode,
    pub sel: Option<(String, R)>,
    pub(crate) drag: Option<Drag>,
    pub tool: Tool,
    pub color: usize,
    pub size: i32,
    pub marks: Vec<Mark>,
    pub redo: Vec<Mark>,
    pub ptr: Option<(String, i32, i32)>,
    pub flash: Option<Instant>,
    /// окна на видимых рабочих столах: монитор, рамка, заголовок
    pub wins: Vec<(String, R, String)>,
    pub busy: bool,
    /// the state card over the overlay (reading, nothing found)
    pub note: Option<Note>,
    pub hint: Option<(String, Instant)>,
    /// есть tesseract / zbarimg: кнопки «текст» и «QR» в панели
    pub ocr: bool,
    pub qr: bool,
    /// пипетка (`neri-shot pick`): формат, история, точка стрелок
    pub pick: Option<crate::pick::PickState>,
    /// the cheat sheet (`?`) is open
    pub help: bool,
    /// the marks are hidden (H): neither shown nor saved
    pub hide: bool,
    /// keyboard area: the first corner is set, the arrows pull the second
    pub anchor: Option<(i32, i32)>,
}

impl Snap {
    pub fn colors(t: &neri_px::theme::Theme) -> [C; 6] {
        [t.red, C::hex(0xffffff), C::hex(0x0b0909), t.ok, t.warn, C::hex(0x3a9fd0)]
    }
    pub(crate) fn cur_sel(&self, out: &str) -> Option<R> {
        self.sel.as_ref().filter(|s| s.0 == out).map(|s| s.1)
    }
}

impl Snap {
    /// для `neri-shell shot`: «рабочий стол» из полос, выделение и пара меток
    /// снимок для `shot`: шахматка с «окном» или настоящий кадр (`shot --frame`, картинки README);
    /// разметка задана для 1280×720 и масштабируется под кадр
    pub fn mock(w: i32, h: i32, edit: bool, t: &neri_px::theme::Theme, frame: Option<Vec<u32>>) -> Snap {
        let px = frame.unwrap_or_else(|| {
            let mut px = vec![0u32; (w * h) as usize];
            for y in 0..h {
                for x in 0..w {
                    let c = if y < 32 { t.panel } else if (x / 160 + y / 120) % 2 == 0 { t.surface_hi } else { t.bg.lerp(t.red, 0.12) };
                    px[(y * w + x) as usize] = c.0 | 0xff000000;
                }
            }
            for x in 200..1000 {
                for y in 160..520 {
                    px[(y * w + x) as usize] = if y < 190 { t.blood.0 } else { (t.code_bg.0 & 0xffffff) | 0xff000000 } | 0xff000000;
                }
            }
            px
        });
        let k = |v: i32| v * w / 1280;
        let p = |x: i32, y: i32| (k(x), k(y));
        let mut imgs = HashMap::new();
        imgs.insert(String::new(), Rc::new(Img { w, h, px }));
        let colors = Snap::colors(t);
        let marks = if edit {
            vec![
                Mark { tool: Tool::Rect, pts: vec![p(330, 250), p(620, 380)], color: colors[0], size: 4, n: 0 },
                Mark { tool: Tool::Arrow, pts: vec![p(820, 470), p(640, 390)], color: colors[1], size: 4, n: 0 },
                Mark { tool: Tool::Marker, pts: vec![p(260, 420), p(560, 440)], color: colors[4], size: 14, n: 0 },
                Mark { tool: Tool::Count, pts: vec![p(700, 260)], color: colors[0], size: 4, n: 1 },
                Mark { tool: Tool::Mosaic, pts: vec![p(760, 230), p(900, 330)], color: colors[0], size: 4, n: 0 },
            ]
        } else {
            vec![]
        };
        Snap {
            imgs,
            mode: Mode::Area,
            sel: if edit { Some((String::new(), R::new(k(200), k(160), k(800), k(360)))) } else { None },
            drag: None,
            tool: if edit { Tool::Arrow } else { Tool::Select },
            color: 0,
            size: 4,
            marks,
            redo: vec![],
            ptr: Some((String::new(), k(if edit { 1100 } else { 640 }), k(if edit { 600 } else { 400 }))),
            flash: None,
            wins: vec![],
            busy: false,
            note: None,
            hint: None,
            ocr: true,
            qr: true,
            pick: None,
            help: false,
            hide: false,
            anchor: None,
        }
    }
}

/// окна видимых рабочих столов в координатах их мониторов (только niri: его раскладку знаем)
pub(crate) fn niri_windows() -> Vec<(String, R, String)> {
    if std::env::var_os("NIRI_SOCKET").is_none() {
        return vec![];
    }
    let run = |what: &str| -> serde_json::Value {
        std::process::Command::new("niri").args(["msg", "-j", what]).output().ok().and_then(|o| serde_json::from_slice(&o.stdout).ok()).unwrap_or(serde_json::Value::Null)
    };
    let ws = run("workspaces");
    let wins = run("windows");
    let mut active: HashMap<u64, String> = HashMap::new();
    for w in ws.as_array().into_iter().flatten() {
        if w["is_active"].as_bool().unwrap_or(false) {
            if let (Some(id), Some(out)) = (w["id"].as_u64(), w["output"].as_str()) {
                active.insert(id, out.to_string());
            }
        }
    }
    let mut v = vec![];
    for w in wins.as_array().into_iter().flatten() {
        let Some(out) = w["workspace_id"].as_u64().and_then(|i| active.get(&i)) else { continue };
        let l = &w["layout"];
        let (Some(px), Some(py)) = (l["tile_pos_in_workspace_view"][0].as_f64(), l["tile_pos_in_workspace_view"][1].as_f64()) else { continue };
        let ox = l["window_offset_in_tile"][0].as_f64().unwrap_or(0.0);
        let oy = l["window_offset_in_tile"][1].as_f64().unwrap_or(0.0);
        let ww = l["window_size"][0].as_f64().unwrap_or(0.0);
        let wh = l["window_size"][1].as_f64().unwrap_or(0.0);
        let r = R::new((px + ox).round() as i32, (py + oy).round() as i32, ww as i32, wh as i32);
        // сверху — фокусное и плавающие
        let title = w["title"].as_str().unwrap_or("").to_string();
        if w["is_floating"].as_bool().unwrap_or(false) || w["is_focused"].as_bool().unwrap_or(false) {
            v.insert(0, (out.clone(), r, title));
        } else {
            v.push((out.clone(), r, title));
        }
    }
    v
}

pub(crate) fn norm(x0: i32, y0: i32, x1: i32, y1: i32) -> R {
    R::new(x0.min(x1), y0.min(y1), (x1 - x0).abs() + 1, (y1 - y0).abs() + 1)
}

pub(crate) fn handles(r: R) -> [R; 8] {
    let s = 8;
    let (x0, x1, xm) = (r.x - s / 2, r.right() - s / 2, r.x + r.w / 2 - s / 2);
    let (y0, y1, ym) = (r.y - s / 2, r.bottom() - s / 2, r.y + r.h / 2 - s / 2);
    [R::new(x0, y0, s, s), R::new(xm, y0, s, s), R::new(x1, y0, s, s), R::new(x1, ym, s, s), R::new(x1, y1, s, s), R::new(xm, y1, s, s), R::new(x0, y1, s, s), R::new(x0, ym, s, s)]
}

// ── поведение ──────────────────────────────────────────────────────────────
pub(crate) fn copy_text(s: &str) {
    use std::io::Write;
    if let Ok(mut ch) = std::process::Command::new("wl-copy").stdin(std::process::Stdio::piped()).spawn() {
        if let Some(i) = ch.stdin.as_mut() {
            let _ = i.write_all(s.as_bytes());
        }
        drop(ch.stdin.take());
        let _ = ch.wait();
    }
}

/// вспышка затвора и наибольшее ожидание, пока курсор уйдёт из угла (мс)
pub const FLASH: u128 = 280;
const HOLD: u128 = 4000;

/// курсор у угла экрана (горячий угол niri — пиксель в углу; берём с запасом)
fn in_corner(x: i32, y: i32, w: i32, h: i32) -> bool {
    let near = |v: i32, max: i32| v <= 2 || v >= max - 3;
    near(x, w) && near(y, h)
}

pub(crate) fn file_name(prefix: &str) -> String {
    name_at(prefix, &neri_px::time::local_now(), "png")
}

/// `prefix-YYYY-MM-DD_HH-MM-SS.ext`. The prefix comes from the settings file: a slash or a control character in it would write
/// outside the folder or break the name, so those become "_"; an empty one becomes the default.
pub(crate) fn name_at(prefix: &str, tm: &neri_px::time::Tm, ext: &str) -> String {
    let clean: String = prefix.trim().chars().map(|c| if c == '/' || c == '\\' || c.is_control() { '_' } else { c }).collect();
    let clean = match clean.trim_matches('.') {
        "" => crate::cfg::Cfg::default().prefix,
        p => p.to_string(),
    };
    format!("{clean}-{:04}-{:02}-{:02}_{:02}-{:02}-{:02}.{ext}", tm.year, tm.mon, tm.day, tm.hour, tm.min, tm.sec)
}

impl App {
    pub fn on_snap_ready(&mut self, imgs: HashMap<String, Img>, wins: Vec<(String, R, String)>, mode: Mode) {
        if imgs.is_empty() {
            self.toast_note("скриншот не вышел", "нужен grim (пакет grim)");
            self.closing = true;
            return;
        }
        let outs: Vec<String> = imgs.keys().cloned().collect();
        let mut sn = Snap { imgs: imgs.into_iter().map(|(k, v)| (k, Rc::new(v))).collect(), mode, sel: None, drag: None, tool: Tool::Select, color: 0, size: 4, marks: vec![], redo: vec![], ptr: None, flash: None, wins, busy: false, note: None, hint: None, ocr: neri_px::paths::find_exe("tesseract").is_some(), qr: neri_px::paths::find_exe("zbarimg").is_some(), pick: (mode == Mode::Pick).then(crate::pick::PickState::load), help: false, hide: false, anchor: None };
        let focus = self.focus_out(&outs);
        if mode == Mode::Screen {
            let (w, h) = self.output_size(&focus);
            sn.sel = Some((focus.clone(), R::new(0, 0, w, h)));
        }
        self.snap = Some(sn);
        // мгновенный режим: снимок экрана — без оверлея, сразу в буфер и/или в папку
        if mode == Mode::Screen {
            self.snap_done();
            self.snap_close();
            return;
        }
        for o in outs {
            let kb = o == focus;
            self.make_surface(&o, kb);
        }
    }

    fn snap_hint(&mut self, s: &str) {
        if let Some(sn) = &mut self.snap {
            sn.hint = Some((s.to_string(), Instant::now()));
        }
    }

    /// простое уведомление: своё окно уже закрывается, показать результат может только сервер уведомлений
    pub fn toast_note(&mut self, summary: &str, body: &str) {
        let (s, b) = (crate::i18n::tr(summary).to_string(), crate::i18n::tr(body).to_string());
        self.work(move || {
            crate::notify::send(&s, &b, None, &[], 0);
        });
    }

    /// мышь над оверлеем; true — событие наше
    pub fn snap_pointer(&mut self, sid: u32, kind: u8, x: f64, y: f64, button: u32, on_btn: bool) -> bool {
        let Some(out) = self.surf_output(sid) else { return false };
        let (w, h) = self.surf_size(sid);
        let colors = Snap::colors(&self.look.theme);
        let Some(sn) = &mut self.snap else { return false };
        let (xi, yi) = ((x as i32).clamp(0, w - 1), (y as i32).clamp(0, h - 1));
        // the state card owns the pointer: its button works, a click beside it goes back to the picture
        if let Some(n) = sn.note {
            sn.ptr = Some((out, xi, yi));
            if on_btn {
                return false;
            }
            if kind == 1 && matches!(n, Note::NotFound(_)) {
                sn.note = None;
            }
            self.dirty();
            return true;
        }
        if sn.flash.is_some() || sn.busy {
            // снимок сделан: курсор нужен только snap_tick — ушёл ли он из угла
            sn.ptr = Some((out, xi, yi));
            return true;
        }
        sn.ptr = Some((out.clone(), xi, yi));
        self.dirty();
        // пипетка: щелчок — цвет под курсором; правая кнопка — выход; движение возвращает точку мыши
        if self.snap.as_ref().is_some_and(|s| s.pick.is_some()) {
            match kind {
                0 => {
                    if let Some(pk) = self.snap.as_mut().and_then(|s| s.pick.as_mut()) {
                        pk.at = None;
                    }
                }
                1 => {
                    if on_btn {
                        return false;
                    }
                    if button == 0x111 {
                        self.snap_close();
                    } else {
                        self.pick_here();
                    }
                }
                _ => {}
            }
            return true;
        }
        let Some(sn) = &mut self.snap else { return false };
        match kind {
            // движение
            0 => {
                let Some(d) = sn.drag else { return false };
                match d {
                    Drag::New(x0, y0) => sn.sel = Some((out, norm(x0, y0, xi, yi))),
                    Drag::Move(dx, dy, r0) => {
                        let nx = (xi - dx).clamp(0, w - r0.w);
                        let ny = (yi - dy).clamp(0, h - r0.h);
                        sn.sel = Some((out, R::new(nx, ny, r0.w, r0.h)));
                    }
                    Drag::Handle(k, r0) => {
                        let (mut x0, mut y0, mut x1, mut y1) = (r0.x, r0.y, r0.right() - 1, r0.bottom() - 1);
                        match k {
                            0 => (x0, y0) = (xi, yi),
                            1 => y0 = yi,
                            2 => (x1, y0) = (xi, yi),
                            3 => x1 = xi,
                            4 => (x1, y1) = (xi, yi),
                            5 => y1 = yi,
                            6 => (x0, y1) = (xi, yi),
                            _ => x0 = xi,
                        }
                        sn.sel = Some((out, norm(x0, y0, x1, y1)));
                    }
                    Drag::Draw => {
                        if let Some(m) = sn.marks.last_mut() {
                            if m.tool == Tool::Pen {
                                if m.pts.last() != Some(&(xi, yi)) {
                                    m.pts.push((xi, yi));
                                }
                            } else if m.pts.len() >= 2 {
                                m.pts[1] = (xi, yi);
                            } else {
                                m.pts.push((xi, yi));
                            }
                        }
                    }
                }
                true
            }
            // нажатие
            1 => {
                if on_btn {
                    return false;
                }
                if button == 0x111 {
                    // ПКМ: снять выделение / выйти
                    if sn.sel.is_some() && sn.mode != Mode::Screen {
                        sn.sel = None;
                        sn.marks.clear();
                    } else {
                        self.snap_close();
                    }
                    return true;
                }
                let sel = sn.cur_sel(&out);
                if sn.tool == Tool::Pick {
                    // цвет точки снимка: снимок в физических пикселях, масштаб бывает дробным (1.25)
                    if let Some(img) = sn.imgs.get(&out) {
                        let px = ((x * img.w as f64 / w.max(1) as f64) as i32).clamp(0, img.w - 1);
                        let py = ((y * img.h as f64 / h.max(1) as f64) as i32).clamp(0, img.h - 1);
                        let c = img.px[(py * img.w + px) as usize] & 0xffffff;
                        copy_text(&format!("#{c:06x}"));
                        self.snap_hint(&crate::tf!("цвет #{:06x} скопирован", "colour #{:06x} copied", "cor #{:06x} copiada", c));
                    }
                    return true;
                }
                if let Some(r) = sel {
                    if let Some(k) = handles(r).iter().position(|hr| hr.inset(-3).contains(x, y)) {
                        sn.drag = Some(Drag::Handle(k as u8, r));
                        return true;
                    }
                    if r.contains(x, y) {
                        if sn.tool == Tool::Select {
                            sn.drag = Some(Drag::Move(xi - r.x, yi - r.y, r));
                        } else {
                            let n = sn.marks.iter().filter(|m| m.tool == Tool::Count).count() as u32 + 1;
                            sn.marks.push(Mark { tool: sn.tool, pts: vec![(xi, yi)], color: colors[sn.color], size: if sn.tool == Tool::Marker { 14 } else { sn.size }, n });
                            sn.redo.clear();
                            sn.drag = if sn.tool == Tool::Count { None } else { Some(Drag::Draw) };
                        }
                        return true;
                    }
                }
                match sn.mode {
                    Mode::Screen => {
                        sn.sel = Some((out.clone(), R::new(0, 0, w, h)));
                        sn.marks.clear();
                    }
                    _ => {
                        sn.marks.clear();
                        sn.sel = None;
                        sn.drag = Some(Drag::New(xi, yi));
                    }
                }
                true
            }
            // отпускание
            _ => {
                let Some(d) = sn.drag.take() else { return false };
                let picked = matches!(d, Drag::New(..));
                if let Drag::New(x0, y0) = d {
                    // щелчок без протяжки: окно под курсором (в любом режиме), иначе — экран
                    if (x0 - xi).abs() < 4 && (y0 - yi).abs() < 4 {
                        let win = sn.wins.iter().find(|(o, r, _)| *o == out && r.contains(x, y)).map(|(_, r, _)| r.inter(&R::new(0, 0, w, h)));
                        sn.sel = match (sn.mode, win) {
                            (Mode::Window, Some(r)) | (Mode::Area, Some(r)) => Some((out, r)),
                            _ => Some((out, R::new(0, 0, w, h))),
                        };
                    }
                }
                if let Drag::Draw = d {
                    // нулевая рамка/стрелка — убрать
                    if let Some(m) = sn.marks.last() {
                        if m.tool != Tool::Pen && m.tool != Tool::Count && m.pts.len() < 2 {
                            sn.marks.pop();
                        }
                    }
                }
                // мгновенный режим: выделил (протянул или щёлкнул по окну) — снимок готов
                if picked && sn.sel.is_some() && self.cfg.instant() {
                    self.snap_done();
                }
                true
            }
        }
    }

    pub fn snap_wheel(&mut self, d: i32) {
        if let Some(sn) = &mut self.snap {
            let sizes = [2, 4, 8];
            let i = sizes.iter().position(|&s| s == sn.size).unwrap_or(1) as i32;
            sn.size = sizes[(i - d).clamp(0, 2) as usize];
            self.dirty();
        }
    }

    pub fn snap_btn(&mut self, a: &str) {
        if a.starts_with("pick:") {
            return self.pick_btn(a);
        }
        let Some(sn) = &mut self.snap else { return };
        if let Some(t) = TOOLS.iter().find(|t| t.2 == a) {
            sn.tool = t.0;
        } else if let Some(c) = a.strip_prefix("c:") {
            sn.color = c.parse().unwrap_or(0);
            if sn.tool == Tool::Select || sn.tool == Tool::Mosaic {
                sn.tool = Tool::Pen;
            }
        } else if let Some(s) = a.strip_prefix("s:") {
            sn.size = s.parse().unwrap_or(4);
        } else {
            match a {
                "m:area" => sn.mode = Mode::Area,
                "m:window" => {
                    sn.mode = Mode::Window;
                    if self.window_pick_instead() {
                        return;
                    }
                }
                "m:screen" => sn.mode = Mode::Screen,
                "undo" => {
                    if let Some(m) = sn.marks.pop() {
                        sn.redo.push(m);
                    }
                }
                "delay" => {
                    let d = crate::cfg::next_delay(self.cfg.delay);
                    self.cfg.delay = d;
                    self.cfg.save();
                    let mode = self.snap.as_ref().map(|s| s.mode).unwrap_or(Mode::Area);
                    self.snap_close();
                    self.restart_delayed(mode, d);
                    return;
                }
                "copy" => self.snap_finish(true, false, false),
                "save" => {
                    self.snap_done();
                }
                "saveas" => self.snap_finish(false, false, true),
                "record" => {
                    self.snap_record();
                    return;
                }
                "ocr" | "qr" => self.snap_read(a == "qr"),
                "close" => self.snap_close(),
                // nothing found: back to the picture, or to choosing the area again
                "read_back" => sn.note = None,
                "read_again" => {
                    sn.note = None;
                    if sn.mode == Mode::Area && sn.marks.is_empty() {
                        sn.sel = None;
                    }
                }
                _ => {}
            }
        }
        self.dirty();
    }

    /// «запись» в оверлее: уже идёт — остановить; иначе записать выделенную область (в общих координатах) или монитор под курсором.
    /// Сам оверлей закрывается, запись стартует через секунду, чтобы он не попал в кадр
    fn snap_record(&mut self) {
        let mut args = vec!["record".to_string()];
        if crate::record::running().is_none() {
            if let Some(sn) = &self.snap {
                let out = sn.sel.as_ref().map(|s| s.0.clone()).or_else(|| sn.ptr.as_ref().map(|p| p.0.clone())).or_else(|| sn.imgs.keys().next().cloned()).unwrap_or_default();
                if !out.is_empty() {
                    args.extend(["--output".to_string(), out.clone()]);
                    // область: из пикселей кадра в логические координаты монитора и в общие — по положению монитора
                    let pos = self.output_pos(&out);
                    let (lw, _) = self.output_size(&out);
                    if let (Some(((ox, oy), sel)), Some(img)) = (pos.zip(sn.sel.as_ref().map(|s| s.1)), sn.imgs.get(&out)) {
                        let k = lw as f32 / img.w.max(1) as f32;
                        let full = sel.x <= 0 && sel.y <= 0 && sel.w >= img.w - 1 && sel.h >= img.h - 1;
                        if !full {
                            let (x, y, w, h) = (ox + (sel.x as f32 * k).round() as i32, oy + (sel.y as f32 * k).round() as i32, ((sel.w as f32 * k).round() as i32).max(2), ((sel.h as f32 * k).round() as i32).max(2));
                            args.extend(["--region".to_string(), format!("{x},{y} {w}x{h}")]);
                        }
                    }
                    args.extend(["--delay".to_string(), "1".to_string()]);
                }
            }
        }
        self.snap_close();
        if let Ok(exe) = std::env::current_exe() {
            let _ = std::process::Command::new(exe).args(&args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
        }
    }

    pub fn snap_key(&mut self, e: &KeyEvent) {
        if self.pick_key(e) {
            return;
        }
        let Some(sn) = &self.snap else { return };
        // the state card: Esc backs out of it (a reading is cut short), Enter takes its button
        if let Some(n) = sn.note {
            use smithay_client_toolkit::seat::keyboard::Keysym;
            match (e.keysym, n) {
                (Keysym::Escape, Note::Reading(_)) => self.snap_close(),
                (Keysym::Escape, Note::NotFound(_)) => self.snap_btn("read_back"),
                (Keysym::Return | Keysym::KP_Enter, Note::NotFound(_)) => self.snap_btn("read_again"),
                _ => {}
            }
            self.dirty();
            return;
        }
        // снимок уже сделан (вспышка) или ждёт диалога: второй пробел, enter или автоповтор
        // клавиши не делают второй снимок (#13)
        if sn.flash.is_some() || sn.busy {
            return;
        }
        let ctx = crate::keys::Ctx { sel: sn.sel.is_some(), mode: sn.mode, help: sn.help };
        let cmd = crate::keys::map(&crate::keys::press(e, &self.mods), &ctx);
        self.snap_cmd(cmd);
        self.dirty();
    }

    /// the output the keyboard works on: the one under the pointer, else the selected one, else the focused one
    fn kb_out(&mut self) -> Option<(String, i32, i32)> {
        let sn = self.snap.as_ref()?;
        let name = sn.ptr.as_ref().map(|p| p.0.clone()).or_else(|| sn.sel.as_ref().map(|s| s.0.clone())).or_else(|| {
            let outs: Vec<String> = sn.imgs.keys().cloned().collect();
            Some(self.focus_out(&outs))
        })?;
        let (w, h) = self.output_size(&name);
        Some((name, w, h))
    }

    /// the pointer of the keyboard: where the mouse is, else the middle of the monitor (and it becomes the pointer)
    fn kb_ptr(&mut self) -> Option<(String, i32, i32, i32, i32)> {
        let (name, w, h) = self.kb_out()?;
        let sn = self.snap.as_mut()?;
        let (x, y) = sn.ptr.as_ref().filter(|p| p.0 == name).map(|p| (p.1, p.2)).unwrap_or((w / 2, h / 2));
        sn.ptr = Some((name.clone(), x, y));
        Some((name, x, y, w, h))
    }

    /// a region for a key that needs one: the window under the pointer in window mode, else the whole monitor
    fn kb_ensure_sel(&mut self) -> bool {
        if self.snap.as_ref().is_some_and(|s| s.sel.is_some()) {
            return true;
        }
        let Some((out, x, y, w, h)) = self.kb_ptr() else { return false };
        let Some(sn) = &mut self.snap else { return false };
        let screen = R::new(0, 0, w, h);
        let win = sn.wins.iter().find(|(o, r, _)| *o == out && r.contains(x as f64, y as f64)).map(|w| w.1.inter(&screen));
        sn.sel = Some((out, if sn.mode == Mode::Window { win.unwrap_or(screen) } else { screen }));
        sn.anchor = None;
        true
    }

    /// carry out one command of the keyboard map (keys.rs)
    fn snap_cmd(&mut self, cmd: crate::keys::Cmd) {
        use crate::keys::{self, Cmd};
        match cmd {
            Cmd::None => {}
            Cmd::Help => {
                if let Some(sn) = &mut self.snap {
                    sn.help = !sn.help;
                }
            }
            Cmd::Cancel => {
                let Some(sn) = &mut self.snap else { return };
                if sn.help {
                    sn.help = false;
                } else if sn.anchor.is_some() {
                    sn.anchor = None;
                    sn.sel = None;
                } else if sn.sel.is_some() && sn.mode != Mode::Screen && !sn.marks.is_empty() {
                    sn.marks.clear();
                } else if sn.sel.is_some() && sn.mode == Mode::Area {
                    sn.sel = None;
                } else {
                    self.snap_close();
                }
            }
            Cmd::Confirm => {
                if let Some(sn) = &mut self.snap {
                    if let (Some(a), Some((o, x, y))) = (sn.anchor.take(), sn.ptr.clone()) {
                        sn.sel = Some((o, norm(a.0, a.1, x, y)));
                    }
                }
                if self.kb_ensure_sel() {
                    self.snap_done();
                }
            }
            Cmd::Begin => {
                let Some(sn) = &self.snap else { return };
                let (has_sel, anchored, mode) = (sn.sel.is_some(), sn.anchor.is_some(), sn.mode);
                if anchored {
                    // the second corner is fixed
                    if let Some(sn) = &mut self.snap {
                        sn.anchor = None;
                    }
                } else if has_sel {
                    // a region is there: Space is "done", as it always was
                    self.snap_done();
                } else if mode == Mode::Area {
                    let Some((out, x, y, ..)) = self.kb_ptr() else { return };
                    if let Some(sn) = &mut self.snap {
                        sn.anchor = Some((x, y));
                        sn.sel = Some((out, norm(x, y, x, y)));
                    }
                } else {
                    self.kb_ensure_sel();
                }
            }
            Cmd::SelectAll => {
                let Some((out, w, h)) = self.kb_out() else { return };
                if let Some(sn) = &mut self.snap {
                    sn.sel = Some((out, R::new(0, 0, w, h)));
                    sn.anchor = None;
                    sn.marks.clear();
                }
            }
            Cmd::Mode(m) => {
                if let Some(sn) = &mut self.snap {
                    sn.mode = m;
                    sn.anchor = None;
                }
                if m == Mode::Window && self.window_pick_instead() {
                    return;
                }
                self.snap_hint(match m {
                    Mode::Area => "область",
                    Mode::Window => "окно",
                    Mode::Screen | Mode::Pick => "экран",
                });
            }
            Cmd::CycleMode(d) => {
                let Some(sn) = &self.snap else { return };
                let m = keys::cycle_mode(sn.mode, d);
                self.snap_cmd(Cmd::Mode(m));
            }
            Cmd::Move(dx, dy) => {
                let Some((out, x, y, w, h)) = self.kb_ptr() else { return };
                let Some(sn) = &mut self.snap else { return };
                if let Some(a) = sn.anchor {
                    // the second corner of a keyboard area
                    let (nx, ny) = ((x + dx).clamp(0, w - 1), (y + dy).clamp(0, h - 1));
                    sn.ptr = Some((out.clone(), nx, ny));
                    sn.sel = Some((out, norm(a.0, a.1, nx, ny)));
                } else if let Some((so, r)) = sn.sel.clone() {
                    sn.sel = Some((so, keys::clamp_move(r, dx, dy, w, h)));
                } else {
                    sn.ptr = Some((out, (x + dx).clamp(0, w - 1), (y + dy).clamp(0, h - 1)));
                }
            }
            Cmd::Grow(dx, dy) => {
                let Some((_, w, h)) = self.kb_out() else { return };
                if let Some((_, r)) = self.snap.as_mut().and_then(|s| s.sel.as_mut()) {
                    *r = keys::clamp_grow(*r, dx, dy, w, h);
                }
            }
            Cmd::Window(d) => {
                let Some((out, w, h)) = self.kb_out() else { return };
                if self.window_pick_instead() {
                    return;
                }
                let Some(sn) = &mut self.snap else { return };
                sn.mode = Mode::Window;
                let screen = R::new(0, 0, w, h);
                let list: Vec<R> = sn.wins.iter().filter(|(o, ..)| *o == out).map(|w| w.1.inter(&screen)).collect();
                if list.is_empty() {
                    return;
                }
                let at = sn.sel.as_ref().and_then(|s| list.iter().position(|r| *r == s.1)).or_else(|| sn.ptr.as_ref().and_then(|p| list.iter().position(|r| r.contains(p.1 as f64, p.2 as f64))));
                let i = match at {
                    Some(i) => (i as i32 + d).rem_euclid(list.len() as i32) as usize,
                    None => if d < 0 { list.len() - 1 } else { 0 },
                };
                sn.sel = Some((out, list[i]));
                sn.marks.clear();
                sn.anchor = None;
            }
            Cmd::Tool(t) => {
                if let Some(sn) = &mut self.snap {
                    sn.tool = t;
                }
            }
            Cmd::Edit => {
                if self.kb_ensure_sel() {
                    if let Some(sn) = &mut self.snap {
                        sn.tool = Tool::Pen;
                        sn.hide = false;
                    }
                }
            }
            Cmd::Colour(d) => {
                if let Some(sn) = &mut self.snap {
                    sn.color = keys::step_colour(sn.color, d, COLOR_ACTS.len());
                    if sn.tool == Tool::Select || sn.tool == Tool::Mosaic {
                        sn.tool = Tool::Pen;
                    }
                }
            }
            Cmd::Size(d) => {
                if let Some(sn) = &mut self.snap {
                    sn.size = keys::step_size(sn.size, d);
                }
            }
            Cmd::Undo => {
                if let Some(sn) = &mut self.snap {
                    if let Some(m) = sn.marks.pop() {
                        sn.redo.push(m);
                    }
                }
            }
            Cmd::Redo => {
                if let Some(sn) = &mut self.snap {
                    if let Some(m) = sn.redo.pop() {
                        sn.marks.push(m);
                    }
                }
            }
            Cmd::Annotations => {
                if let Some(sn) = &mut self.snap {
                    sn.hide = !sn.hide;
                    let on = !sn.hide;
                    self.snap_hint(&if on { crate::tf!("метки показаны", "marks shown", "marcas visíveis") } else { crate::tf!("метки скрыты (в файл не попадут)", "marks hidden (not saved)", "marcas ocultas (não salvas)") });
                }
            }
            Cmd::Copy => {
                if self.snap.as_ref().is_some_and(|s| s.sel.is_some()) {
                    self.snap_finish(true, false, false);
                    return;
                }
                // без выделения — цвет под курсором
                let Some((out, x, y, w, _)) = self.kb_ptr() else { return };
                let Some(img) = self.snap.as_ref().and_then(|s| s.imgs.get(&out).cloned()) else { return };
                let k = img.w as f32 / w.max(1) as f32;
                let (cx, cy) = ((x as f32 * k) as i32, (y as f32 * k) as i32);
                let c = img.px[(cy.clamp(0, img.h - 1) * img.w + cx.clamp(0, img.w - 1)) as usize] & 0xffffff;
                copy_text(&format!("#{c:06x}"));
                self.snap_hint(&crate::tf!("цвет #{:06x} скопирован", "colour #{:06x} copied", "cor #{:06x} copiada", c));
            }
            Cmd::Save => {
                if self.kb_ensure_sel() {
                    self.snap_finish(false, true, false);
                }
            }
            Cmd::SaveAs => {
                if self.kb_ensure_sel() {
                    self.snap_finish(false, false, true);
                }
            }
            Cmd::OpenFolder => {
                let d = self.cfg.folder();
                let _ = std::fs::create_dir_all(&d);
                let _ = std::process::Command::new("xdg-open").arg(d).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null()).spawn();
                self.snap_close();
            }
            Cmd::Delay => self.snap_btn("delay"),
            Cmd::Record => self.snap_record(),
            Cmd::Ocr | Cmd::Qr => {
                let (ocr, qr) = self.snap.as_ref().map_or((false, false), |s| (s.ocr, s.qr));
                let want_qr = cmd == Cmd::Qr;
                if self.snap.as_ref().is_some_and(|s| s.sel.is_some()) && if want_qr { qr } else { ocr } {
                    self.snap_read(want_qr);
                } else {
                    self.snap_hint(&if want_qr { crate::tf!("нужны выделение и zbarimg", "needs a region and zbarimg", "precisa de região e zbarimg") } else { crate::tf!("нужны выделение и tesseract", "needs a region and tesseract", "precisa de região e tesseract") });
                }
            }
            Cmd::Pointer => {
                // the pointer is part of the frozen picture: take the picture again with the other setting
                self.cfg.pointer = !self.cfg.pointer;
                self.cfg.save();
                let mode = self.snap.as_ref().map(|s| s.mode).unwrap_or(Mode::Area);
                let msg = if self.cfg.pointer { crate::tf!("курсор на снимках: вкл", "mouse pointer in shots: on", "ponteiro nas capturas: ligado") } else { crate::tf!("курсор на снимках: выкл", "mouse pointer in shots: off", "ponteiro nas capturas: desligado") };
                self.snap_close();
                self.toast_note(&msg, "");
                self.restart_delayed(mode, 0);
            }
        }
    }

    /// собрать картинку: вырезать, нанести метки, закодировать в PNG
    fn snap_render(&mut self) -> Option<(Vec<u8>, Img)> {
        use image::ImageEncoder as _;
        let sn = self.snap.as_ref()?;
        let (out, r) = sn.sel.clone()?;
        let img = sn.imgs.get(&out)?.clone();
        // снимок — в физических пикселях, выделение — в точках экрана; масштаб бывает дробным
        // (1.25, 1.5): целая часть отношения вырезала бы не тот кусок
        let (ow, _) = self.output_size(&out);
        let k = img.w as f32 / ow.max(1) as f32;
        let px = |v: i32| (v as f32 * k).round() as i32;
        let (x0, y0) = (px(r.x).clamp(0, img.w), px(r.y).clamp(0, img.h));
        let (x1, y1) = (px(r.right()).clamp(0, img.w), px(r.bottom()).clamp(0, img.h));
        let (w, h) = (x1 - x0, y1 - y0);
        if w <= 0 || h <= 0 {
            return None;
        }
        let mut buf = vec![0u32; (w * h) as usize];
        {
            let mut cv = Canvas::new(&mut buf, w, h);
            cv.blit(&img, -x0, -y0);
            for m in sn.marks.iter().filter(|_| !sn.hide) {
                paint(&mut cv, &mut self.fonts, m, &img, (r.x, r.y), k, k, self.look.theme.on_accent);
            }
        }
        let mut rgba = Vec::with_capacity(buf.len() * 4);
        for p in &buf {
            rgba.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]);
        }
        let mut png = vec![];
        image::codecs::png::PngEncoder::new(&mut png).write_image(&rgba, w as u32, h as u32, image::ExtendedColorType::Rgba8).ok()?;
        // миниатюра для уведомления
        let thumb = image::RgbaImage::from_raw(w as u32, h as u32, rgba).map(|i| neri_px::icons::fit_in(i, crate::notify::THUMB_W, crate::notify::THUMB_H));
        Some((png, thumb?))
    }

    /// распознать выделенное: текст (ocr.rs: подготовка картинки и три прогона tesseract) или QR
    /// (zbarimg); результат — в буфер обмена и уведомлением. Оверлей закрывается сразу, работа — в нити.
    pub fn snap_read(&mut self, qr: bool) {
        let Some((png, _)) = self.snap_render() else { return };
        // the overlay stays: it shows the reading and, when nothing is found, says so with a way on
        if let Some(sn) = &mut self.snap {
            sn.busy = true;
            sn.note = Some(Note::Reading(qr));
        }
        self.dirty();
        let tx = self.tx.clone();
        self.work(move || {
            if !qr {
                let text = image::load_from_memory(&png).ok().and_then(|i| crate::ocr::recognize(&i));
                if let Some(t) = &text {
                    copy_text(t);
                }
                let _ = tx.send(Msg::SnapText(false, text));
                return;
            }
            // снимок экрана — только в свой каталог 0700, не в общий /tmp
            let Ok(dir) = neri_px::paths::private_tmp("neri-read") else {
                let _ = tx.send(Msg::SnapText(qr, None));
                return;
            };
            let tmp = dir.join("shot.png");
            if std::fs::write(&tmp, &png).is_err() {
                let _ = std::fs::remove_dir_all(&dir);
                let _ = tx.send(Msg::SnapText(qr, None));
                return;
            }
            let out = std::process::Command::new("zbarimg").args(["--raw", "-q"]).arg(&tmp).output();
            let _ = std::fs::remove_dir_all(&dir);
            let text = out.ok().filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).filter(|t| !t.is_empty());
            if let Some(t) = &text {
                copy_text(t);
            }
            let _ = tx.send(Msg::SnapText(qr, text));
        });
    }

    pub fn on_snap_text(&mut self, qr: bool, text: Option<String>) {
        let title = if qr { "QR-код" } else { "текст со снимка" };
        match text {
            Some(t) => {
                if self.snap.is_some() {
                    self.snap_close();
                }
                let short: String = t.chars().take(160).collect();
                self.toast_note(&crate::tf!("{} — в буфере", "{}: copied", "{}: copiado", crate::i18n::tr(title)), &short);
            }
            None => {
                if let Some(sn) = self.snap.as_mut().filter(|s| s.note.is_some()) {
                    sn.busy = false;
                    sn.note = Some(Note::NotFound(qr));
                    self.dirty();
                } else {
                    self.toast_note(title, if qr { "QR-код не найден" } else { "текст не распознан" });
                }
            }
        }
    }

    /// готово по настройкам: копировать и/или сохранить (без копирования — всегда сохранить)
    fn snap_done(&mut self) {
        let (c, s) = (self.cfg.copy, self.cfg.save);
        self.snap_finish(c, s || !c, false);
    }

    /// готово: copy — в буфер, save — в папку, ask — спросить место диалогом neri-files
    pub fn snap_finish(&mut self, copy: bool, save: bool, ask: bool) {
        // один снимок на один оверлей: кнопка панели, клавиша и мгновенный режим сходятся сюда
        if self.snap.as_ref().is_some_and(|s| s.flash.is_some() || s.busy) {
            return;
        }
        let Some((png, thumb)) = self.snap_render() else { return };
        let dir = self.cfg.folder();
        let name = file_name(&self.cfg.prefix);
        let tx = self.tx.clone();
        if let Some(sn) = &mut self.snap {
            sn.busy = ask;
            if !ask {
                sn.flash = Some(Instant::now());
            }
        }
        if ask {
            // диалог должен быть виден: убираем оверлей сразу
            self.snap_close();
        }
        self.dirty();
        let notify = self.cfg.notify;
        self.work(move || {
            let mut path: Option<PathBuf> = None;
            let mut err = None;
            let mut picked = false;
            // «сохранить как» спрашивает окно neri-files; без него — в папку скриншотов, как «сохранить»
            if ask && crate::notify::picker_available() {
                let _ = std::fs::create_dir_all(&dir);
                match crate::notify::pick_save(&dir, &name) {
                    Some(p) => (path, picked) = (Some(p), true),
                    None => return,
                }
            } else if save || ask {
                path = Some(dir.join(&name));
            }
            if let Some(p) = path.take() {
                if let Some(d) = p.parent() {
                    let _ = std::fs::create_dir_all(d);
                }
                // место выбрали сами — пишем туда; своё имя — только новым файлом: два снимка в одну
                // секунду не затирают друг друга, второй становится «…-2.png»
                let r = if picked { std::fs::write(&p, &png).map(|_| p) } else { write_new(&p, &png) };
                match r {
                    Ok(p) => path = Some(p),
                    Err(e) => err = Some(e.to_string()),
                }
            }
            if copy {
                use std::io::Write;
                if let Ok(mut ch) = std::process::Command::new("wl-copy").args(["-t", "image/png"]).stdin(std::process::Stdio::piped()).spawn() {
                    if let Some(i) = ch.stdin.as_mut() {
                        let _ = i.write_all(&png);
                    }
                    drop(ch.stdin.take());
                    let _ = ch.wait();
                }
            }
            let _ = tx.send(Msg::SnapDone { path, copied: copy, err, thumb: if notify { Some(thumb) } else { None } });
        });
    }

    /// файл записан: уведомление с миниатюрой; кнопки открывают файл или папку, пока уведомление живо
    pub fn on_snap_done(&mut self, path: Option<PathBuf>, copied: bool, err: Option<String>, thumb: Option<Img>) {
        if let Some(e) = err {
            self.toast_note("скриншот не сохранился", &e);
            return;
        }
        let Some(thumb) = thumb else { return };
        let summary = match (&path, copied) {
            (Some(_), true) => crate::i18n::tr("скриншот сохранён и скопирован"),
            (Some(_), false) => crate::i18n::tr("скриншот сохранён"),
            _ => crate::i18n::tr("скриншот в буфере обмена"),
        }
        .to_string();
        let body = path.as_ref().map(|p| neri_px::paths::pretty(p)).unwrap_or_default();
        self.work(move || announce(&summary, &body, &thumb, path));
    }

    /// раз в тик: вспышка догорела — закрыть оверлей. Курсор в углу экрана — подождать, пока уйдёт
    /// (не дольше HOLD): там горячий угол niri, и оверлей, пока он под курсором, его глушит. Без
    /// оверлея первое же движение мыши в углу открыло бы обзор — так и было в мгновенном режиме,
    /// когда выделение тянут до угла экрана (#15)
    pub fn snap_tick(&mut self) {
        let Some(sn) = &self.snap else { return };
        let Some(ms) = sn.flash.map(|f| f.elapsed().as_millis()) else { return };
        let cornered = sn.ptr.as_ref().is_some_and(|(o, x, y)| {
            let (w, h) = self.output_size(o);
            in_corner(*x, *y, w, h)
        });
        if ms > FLASH && (!cornered || ms > HOLD) {
            self.snap_close();
        }
    }
}

/// уведомление о готовом снимке — одно для области, экрана и окна: миниатюра, путь, кнопки «открыть» и «в папке»
/// (ждёт нажатия до 30 с; вызывать в нити)
pub(crate) fn announce(summary: &str, body: &str, thumb: &Img, path: Option<PathBuf>) {
    let actions: Vec<(String, String)> = if path.is_some() { vec![("default".to_string(), crate::i18n::tr("открыть").to_string()), ("folder".to_string(), crate::i18n::tr("в папке").to_string())] } else { vec![] };
    let fallback = neri_px::paths::pictures();
    let picked = crate::notify::send_open(summary, body, Some(thumb), &actions, 30, path.as_deref(), &fallback);
    let Some(p) = path else { return };
    match picked.as_deref() {
        Some("folder") => {
            let d = p.parent().map(|d| d.to_path_buf()).unwrap_or_default();
            let _ = std::process::Command::new("xdg-open").arg(d).spawn();
        }
        Some("default") => {
            let _ = std::process::Command::new("xdg-open").arg(p).spawn();
        }
        _ => {}
    }
}

/// миниатюра для уведомления из готового PNG (снимок окна приходит от niri уже файлом)
pub(crate) fn thumb_of_png(png: &[u8]) -> Option<Img> {
    let img = image::load_from_memory(png).ok()?.to_rgba8();
    Some(neri_px::icons::fit_in(img, crate::notify::THUMB_W, crate::notify::THUMB_H))
}

/// записать в новый файл: имя занято — «имя-2.png», «имя-3.png»… (create_new: и другой процесс не перехватит)
pub(crate) fn write_new(p: &std::path::Path, data: &[u8]) -> std::io::Result<PathBuf> {
    use std::io::Write;
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    for n in 1..1000 {
        let q = if n == 1 { p.to_path_buf() } else { p.with_file_name(format!("{stem}-{n}{ext}")) };
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&q) {
            Ok(mut f) => return f.write_all(data).map(|_| q),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::from(std::io::ErrorKind::AlreadyExists))
}

#[cfg(test)]
mod file_tests {
    use super::*;
    use crate::cfg::Cfg;

    fn tm() -> neri_px::time::Tm {
        neri_px::time::Tm { year: 2026, mon: 3, day: 7, hour: 4, min: 5, sec: 9, wday: 6 }
    }

    fn folder(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("neri-shot-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_name_is_the_prefix_and_the_time_with_two_digits_each() {
        assert_eq!(name_at("neri", &tm(), "png"), "neri-2026-03-07_04-05-09.png");
        assert_eq!(name_at("neri", &tm(), "mp4"), "neri-2026-03-07_04-05-09.mp4");
    }

    #[test]
    fn a_prefix_cannot_leave_the_folder_or_be_empty() {
        assert_eq!(name_at("../../etc/x", &tm(), "png"), "_.._etc_x-2026-03-07_04-05-09.png", "no slash survives, so the name stays in its folder");
        for bad in ["a/b", "a\\b", "..", "", "  ", "a\nb"] {
            let n = name_at(bad, &tm(), "png");
            assert!(!n.contains('/') && !n.contains('\\') && !n.contains('\n'), "{bad:?} -> {n}");
            assert!(!n.starts_with('.'), "{bad:?} -> {n}");
        }
        assert_eq!(name_at("", &tm(), "png"), name_at(&Cfg::default().prefix, &tm(), "png"));
        assert_eq!(name_at("шот", &tm(), "png"), "шот-2026-03-07_04-05-09.png", "other scripts stay"); // i18n-ok
    }

    #[test]
    fn two_shots_in_one_second_do_not_overwrite_each_other() {
        let d = folder("new");
        let p = d.join("a.png");
        let first = write_new(&p, b"one").unwrap();
        let second = write_new(&p, b"two").unwrap();
        let third = write_new(&p, b"three").unwrap();
        assert_eq!((first.file_name().unwrap().to_str().unwrap(), second.file_name().unwrap().to_str().unwrap(), third.file_name().unwrap().to_str().unwrap()), ("a.png", "a-2.png", "a-3.png"));
        assert_eq!(std::fs::read(&first).unwrap(), b"one", "the first file is untouched");
        assert_eq!(std::fs::read(&second).unwrap(), b"two");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_missing_folder_is_an_error_not_a_loop_or_a_panic() {
        let d = folder("gone");
        let p = d.join("no/such/dir/a.png");
        assert!(write_new(&p, b"x").is_err());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn every_mode_has_its_own_command_word() {
        let words: Vec<&str> = [Mode::Area, Mode::Window, Mode::Screen, Mode::Pick].iter().map(|m| m.word()).collect();
        assert_eq!(words, ["area", "window", "screen", "pick"]);
    }
}
