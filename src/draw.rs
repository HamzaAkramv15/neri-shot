// Отрисовка оверлея скриншотов: метки (общие для экрана и сохранённого файла), замороженный
// экран с выделением, лупа, верхняя панель и панель инструментов с подсказками.

use crate::snap::*;
use std::time::Instant;
use neri_px::font::{self, PX};
use neri_px::gfx::{BoxStyle, Canvas, Img, C, R};
use neri_px::ui::{Cur, Tone};

/// щелчок по зоне: кнопка панели или фон, глушащий щелчки
#[derive(Clone, PartialEq)]
pub enum Act {
    Block,
    Btn(&'static str),
}

impl neri_px::ui::Action for Act {
    fn block() -> Self {
        Act::Block
    }
}

pub type Ui<'a, 'b> = neri_px::ui::Ui<'a, 'b, Act>;

// ── рисование меток (и на экране, и в файле) ───────────────────────────────
/// квадратная кисть size по линии Брезенхэма
pub(crate) fn line(cv: &mut Canvas, a: (i32, i32), b: (i32, i32), size: i32, c: C) {
    let (mut x, mut y) = a;
    let dx = (b.0 - x).abs();
    let dy = -(b.1 - y).abs();
    let sx = if x < b.0 { 1 } else { -1 };
    let sy = if y < b.1 { 1 } else { -1 };
    let mut err = dx + dy;
    let h = size / 2;
    loop {
        cv.set(R::new(x - h, y - h, size, size), c);
        if x == b.0 && y == b.1 {
            break;
        }
        let e2 = 2 * err;
        if e2 >= dy {
            err += dy;
            x += sx;
        }
        if e2 <= dx {
            err += dx;
            y += sy;
        }
    }
}

/// метка m; координаты экрана → буфер: (p - o) · k. sb — пикселей снимка на точку экрана (масштаб
/// монитора, бывает дробным: 1.25); на экране k = 1, в файле k = sb
#[allow(clippy::too_many_arguments)]
pub fn paint(cv: &mut Canvas, fonts: &mut font::Fonts, m: &Mark, base: &Img, o: (i32, i32), k: f32, sb: f32, on_accent: C) {
    let sc = |v: i32| (v as f32 * k).round() as i32;
    let tr = |p: (i32, i32)| (sc(p.0 - o.0), sc(p.1 - o.1));
    let size = sc(m.size).max(1);
    match m.tool {
        Tool::Pen => {
            for w in m.pts.windows(2) {
                line(cv, tr(w[0]), tr(w[1]), size, m.color);
            }
            if m.pts.len() == 1 {
                line(cv, tr(m.pts[0]), tr(m.pts[0]), size, m.color);
            }
        }
        Tool::Rect | Tool::Marker | Tool::Mosaic => {
            let (Some(a), Some(b)) = (m.pts.first(), m.pts.last()) else { return };
            let (a, b) = (tr(*a), tr(*b));
            let r = norm(a.0, a.1, b.0, b.1);
            match m.tool {
                Tool::Rect => cv.outline(r, m.color, size),
                Tool::Marker => cv.fill(r, m.color.alpha(0.38)),
                _ => {
                    // мозаика: средний цвет клетки исходника (база — в своём масштабе: экран × sb)
                    let cell = sc(10).max(1);
                    let mut y = r.y;
                    while y < r.bottom() {
                        let mut x = r.x;
                        while x < r.right() {
                            let cw = cell.min(r.right() - x);
                            let ch = cell.min(r.bottom() - y);
                            // точка исходника: буфер → экран (÷k + o) → база (×sb)
                            let bx = (((x as f32 / k) + o.0 as f32) * sb).round().clamp(0.0, (base.w - 1) as f32) as i32;
                            let by = (((y as f32 / k) + o.1 as f32) * sb).round().clamp(0.0, (base.h - 1) as f32) as i32;
                            let (bw, bh) = ((cw as f32 / k * sb).round().max(1.0) as i32, (ch as f32 / k * sb).round().max(1.0) as i32);
                            let (mut rs, mut gs, mut bs, mut n) = (0u32, 0u32, 0u32, 0u32);
                            let mut yy = by;
                            while yy < (by + bh).min(base.h) {
                                let mut xx = bx;
                                while xx < (bx + bw).min(base.w) {
                                    let p = base.px[(yy * base.w + xx) as usize];
                                    rs += (p >> 16) & 255;
                                    gs += (p >> 8) & 255;
                                    bs += p & 255;
                                    n += 1;
                                    xx += 2;
                                }
                                yy += 2;
                            }
                            let n = n.max(1);
                            cv.set(R::new(x, y, cw, ch), C(0xff000000 | ((rs / n) << 16) | ((gs / n) << 8) | (bs / n)));
                            x += cell;
                        }
                        y += cell;
                    }
                }
            }
        }
        Tool::Arrow => {
            let (Some(a), Some(b)) = (m.pts.first(), m.pts.last()) else { return };
            let (a, b) = (tr(*a), tr(*b));
            line(cv, a, b, size, m.color);
            let ang = ((b.1 - a.1) as f32).atan2((b.0 - a.0) as f32);
            let len = (size as f32 * 4.0 + 10.0 * k).min((((b.0 - a.0).pow(2) + (b.1 - a.1).pow(2)) as f32).sqrt());
            for d in [2.6f32, -2.6] {
                let e = (b.0 + (len * (ang + d).cos()) as i32, b.1 + (len * (ang + d).sin()) as i32);
                line(cv, b, e, size, m.color);
            }
        }
        Tool::Count => {
            let Some(p) = m.pts.first() else { return };
            let p = tr(*p);
            let s = sc(26);
            let r = R::new(p.0 - s / 2, p.1 - s / 2, s, s);
            cv.pxbox(r, &BoxStyle::new(m.color, C::hex(0x0b0909)).shadow(sc(2)));
            let face = font::px((16.0 * k).round() as u16);
            let txt = m.n.to_string();
            let tc = if neri_px::theme::lightness(m.color) > 0.6 { C::hex(0x0b0909) } else { on_accent };
            cv.text_center(fonts, face, r, &txt, tc);
        }
        Tool::Select | Tool::Pick => {}
    }
}

// ── отрисовка оверлея ──────────────────────────────────────────────────────
pub fn draw(ui: &mut Ui, sn: &Snap, loupe_on: bool, started: Instant, out: &str, w: i32, h: i32) {
    let t = ui.t;
    let Some(img) = sn.imgs.get(out) else { return };
    // вспышка догорела, а курсор ещё в углу (snap_tick): оверлей прозрачен — виден живой экран
    if sn.flash.is_some_and(|f| f.elapsed().as_millis() >= crate::snap::FLASH) {
        return;
    }
    if img.w == w && img.h == h {
        ui.cv.blit(img, 0, 0);
    } else {
        ui.cv.image_scaled(img, R::new(0, 0, w, h), 1.0);
    }
    if let Some(f) = sn.flash {
        // затвор: белая вспышка, гаснет клетками
        let k = 1.0 - (f.elapsed().as_millis() as f32 / 260.0).min(1.0);
        ui.cv.fill(R::new(0, 0, w, h), C(0xffffffff).alpha(0.85 * k));
        ui.anim = true;
        return;
    }
    // пипетка: экран как есть, без вуали (цвета не искажаются); перекрестье, лупа, лента выбранных
    if let Some(pk) = &sn.pick {
        let ptr = pk.at.or_else(|| sn.ptr.as_ref().filter(|p| p.0 == out).map(|p| (p.1, p.2)));
        crate::pick::draw(ui, pk, ptr, img, w, h);
        ui.zone(R::new(0, 0, w, h), Act::Block, Cur::Pointer);
        if let Some(bg) = ui.zones.pop() {
            ui.zones.insert(0, bg);
        }
        return;
    }
    let sel = sn.cur_sel(out);
    let veil = t.bg.alpha(0.52);
    match sel {
        Some(r) => {
            ui.cv.fill(R::new(0, 0, w, r.y), veil);
            ui.cv.fill(R::new(0, r.bottom(), w, h - r.bottom()), veil);
            ui.cv.fill(R::new(0, r.y, r.x, r.h), veil);
            ui.cv.fill(R::new(r.right(), r.y, w - r.right(), r.h), veil);
        }
        None => ui.cv.fill(R::new(0, 0, w, h), veil),
    }
    // строки развёртки по вуали: примета пиксельного вида
    let lines = if ui.cv.style.cells { (0..h).step_by(4) } else { (0..0).step_by(4) };
    for y in lines {
        match sel {
            Some(r) if y >= r.y && y < r.bottom() => {
                ui.cv.fill(R::new(0, y, r.x, 1), C(0xff000000).alpha(0.16));
                ui.cv.fill(R::new(r.right(), y, w - r.right(), 1), C(0xff000000).alpha(0.16));
            }
            _ => ui.cv.fill(R::new(0, y, w, 1), C(0xff000000).alpha(0.16)),
        }
    }
    // the key sheet stands alone on a darker veil: nothing of the selection, the bars or the loupe peeks out from behind it
    if sn.help {
        ui.cv.fill(R::new(0, 0, w, h), t.bg.alpha(0.3));
        cheat_sheet(ui, w, h);
        ui.zone(R::new(0, 0, w, h), Act::Block, Cur::Default);
        if let Some(bg) = ui.zones.pop() {
            ui.zones.insert(0, bg);
        }
        return;
    }
    let ph = (started.elapsed().as_millis() / 70) as i32;
    // режим «окно»: окно под курсором
    if sn.mode == Mode::Window && sn.drag.is_none() {
        if let Some((_, px, py)) = sn.ptr.as_ref().filter(|p| p.0 == out) {
            if let Some((_, r, title)) = sn.wins.iter().find(|(o, r, _)| o == out && r.contains(*px as f64, *py as f64)) {
                if sel.map(|s| s != *r).unwrap_or(true) {
                    ui.cv.fill(*r, t.red.alpha(0.12));
                    ui.cv.ants(*r, t.ember, 4, ph);
                    let tw = ui.f.width(PX, title).min(r.w - 20) + 20;
                    let tr = R::new(r.x + 8, r.y + 8, tw, 24);
                    neri_px::orbit::panel(ui, tr, true, &BoxStyle::new(t.panel.alpha(0.95), t.red).shadow(2));
                    ui.cv.text_in(ui.f, PX, R::new(tr.x + 10, tr.y, tr.w - 14, tr.h), title, t.text);
                }
            }
        }
    }
    // метки
    if let Some(r) = sel {
        ui.cv.push_clip(r);
        for m in sn.marks.iter().filter(|_| !sn.hide) {
            paint(&mut ui.cv, ui.f, m, img, (0, 0), 1.0, img.w as f32 / w.max(1) as f32, t.on_accent);
        }
        ui.cv.pop_clip();
        ui.cv.ants(R::new(r.x - 1, r.y - 1, r.w + 2, r.h + 2), t.ember, 4, ph);
        ui.anim = true;
        if sn.tool == Tool::Select || sn.drag.is_some() {
            for hr in handles(r) {
                ui.cv.fill(hr, C::hex(0x0b0909));
                ui.cv.fill(hr.inset(1), t.ember);
            }
        }
        // размер
        let s = format!("{} × {}", r.w, r.h);
        let sw = ui.f.width(PX, &s) + 16;
        let ly = if r.y > 30 { r.y - 28 } else { r.y + 6 };
        let lr = R::new(r.x, ly, sw, 22);
        neri_px::orbit::panel(ui, lr, true, &BoxStyle::new(t.panel.alpha(0.95), t.border));
        ui.cv.text_center(ui.f, PX, lr, &s, t.text);
        if sn.anchor.is_some() {
            top_bar(ui, sn, w);
        } else {
            toolbar(ui, sn, r, w, h);
            editor_hint(ui, sn, w);
        }
    } else {
        top_bar(ui, sn, w);
    }
    // перекрестье и лупа
    if let Some((_, px, py)) = sn.ptr.as_ref().filter(|p| p.0 == out) {
        let (px, py) = (*px, *py);
        let on_bar = ui.zones.iter().any(|z| matches!(z.act, Act::Btn(_)) && z.r.contains(px as f64, py as f64));
        if sel.is_none() && sn.mode == Mode::Area {
            for x in (0..w).step_by(6) {
                ui.cv.fill(R::new(x, py, 3, 1), t.ember.alpha(0.55));
            }
            for y in (0..h).step_by(6) {
                ui.cv.fill(R::new(px, y, 1, 3), t.ember.alpha(0.55));
            }
        }
        if loupe_on && !on_bar && sn.drag.map(|d| !matches!(d, Drag::Move(..) | Drag::Draw)).unwrap_or(true) {
            loupe(ui, img, px, py, w, h);
        }
    }
    if let Some((s, t0)) = &sn.hint {
        if t0.elapsed().as_millis() < 1600 {
            let sw = ui.w(PX, s) + 32;
            let r = R::new((w - sw) / 2, h - 80, sw, 30);
            neri_px::orbit::panel(ui, r, true, &BoxStyle::new(t.panel.alpha(0.96), t.red).shadow(3));
            ui.text_center(PX, r, s, t.text);
            ui.anim = true;
        }
    }
    if let Some(n) = sn.note {
        read_card(ui, n, w, h);
    }
    ui.zone(R::new(0, 0, w, h), Act::Block, Cur::Default);
    // зоны кнопок должны быть поверх «фона»: переставим фон в начало
    if let Some(bg) = ui.zones.pop() {
        ui.zones.insert(0, bg);
    }
}

/// the state card of the reader: a veil over the picture, then "reading…" or "nothing found" with a way on
fn read_card(ui: &mut Ui, n: Note, w: i32, h: i32) {
    use neri_px::states::{self, Size, State};
    let k = neri_px::orbit::tok(ui);
    ui.cv.fill(R::new(0, 0, w, h), k.roles.background.alpha(0.78));
    let (cw, ch) = (440.min(w - 32), if matches!(n, Note::Reading(_)) { 230 } else { 320 }.min(h - 32));
    let card = R::new((w - cw) / 2, (h - ch) / 2, cw, ch);
    let fill = k.glass.popup_solid;
    ui.cv.glass(card, k.radii.lg + 4, fill.alpha((fill.a() as f32 / 255.0).max(0.98)), k.border.glass, k.border.highlight, 6);
    let card = card.inset(8);
    ui.zone(card, Act::Block, Cur::Default);
    match n {
        Note::Reading(qr) => {
            states::loading_state(ui, card, if qr { "ищу QR-код…" } else { "читаю текст…" });
            ui.anim = true;
        }
        Note::NotFound(qr) => {
            let (icon, title, line) = if qr { ("qr", "QR-код не найден", "в области нет кода: выбери область побольше и чётче") } else { ("text", "текст не распознан", "в области нет текста, который удалось прочитать: выбери область побольше") };
            states::show(ui, card, State::empty(icon, title, line).size(Size::Full).action("выбрать заново", Act::Btn("read_again")));
        }
    }
}

/// one cell of a magnified grid: in the Orbit look the grid's corners follow a rounded shape (`whole` is the grid's box), so a square pixel
/// block never pokes out of the rounded plate under it; elsewhere a plain block
/// a colour chip: a rounded square with a rim in Orbit, the hard box elsewhere
pub(crate) fn swatch(ui: &mut Ui, r: R, fill: C, rim: C, rad: i32) {
    if neri_px::orbit::on() {
        ui.cv.plate(r, rad, &neri_px::shape::Coat::fill(fill).with_border(rim, 1));
    } else {
        ui.cv.fill(r, fill);
        ui.cv.outline(r, rim, 1);
    }
}

pub(crate) fn magnify_cell(ui: &mut Ui, cell: R, whole: R, rad: i32, c: C) {
    let (n, z) = (cell.x - whole.x, cell.y - whole.y);
    let edge = cell.x == whole.x || cell.y == whole.y || cell.right() == whole.right() || cell.bottom() == whole.bottom();
    if !neri_px::orbit::on() || !edge {
        ui.cv.set(cell, c);
        return;
    }
    let rr = neri_px::shape::RRect::new(0.0, 0.0, whole.w as f32, whole.h as f32, rad as f32);
    ui.cv.shape(cell, c, move |x, y| rr.dist(x + n as f32, y + z as f32));
}

pub(crate) fn loupe(ui: &mut Ui, img: &Img, px: i32, py: i32, w: i32, h: i32) {
    let t = ui.t;
    let n = 15; // клеток по стороне
    let z = 8; // размер клетки
    let side = n * z;
    let mut x = px + 28;
    let mut y = py + 28;
    if x + side + 8 > w {
        x = px - 28 - side;
    }
    if y + side + 56 > h {
        y = py - 28 - side - 46;
    }
    let fr = R::new(x - 4, y - 4, side + 8, side + 52);
    neri_px::orbit::panel(ui, fr, false, &BoxStyle::new(t.panel.alpha(0.98), t.red).shadow(4));
    // масштаб снимка к экрану (HiDPI)
    let k = img.w as f32 / w.max(1) as f32;
    let (cx, cy) = ((px as f32 * k) as i32, (py as f32 * k) as i32);
    for j in 0..n {
        for i in 0..n {
            let sx = cx + i - n / 2;
            let sy = cy + j - n / 2;
            let c = if sx >= 0 && sy >= 0 && sx < img.w && sy < img.h { C(img.px[(sy * img.w + sx) as usize] | 0xff000000) } else { C::hex(0x000000) };
            magnify_cell(ui, R::new(x + i * z, y + j * z, z, z), R::new(x, y, side, side), 8, c);
        }
    }
    // сетка и центральная клетка
    for i in 1..n {
        ui.cv.fill(R::new(x + i * z, y, 1, side), C(0xff000000).alpha(0.22));
        ui.cv.fill(R::new(x, y + i * z, side, 1), C(0xff000000).alpha(0.22));
    }
    let c0 = R::new(x + (n / 2) * z, y + (n / 2) * z, z, z);
    ui.cv.outline(R::new(c0.x - 1, c0.y - 1, z + 2, z + 2), C::hex(0x0b0909), 1);
    ui.cv.outline(c0, C(0xffffffff), 1);
    let col = if cx >= 0 && cy >= 0 && cx < img.w && cy < img.h { img.px[(cy * img.w + cx) as usize] & 0xffffff } else { 0 };
    swatch(ui, R::new(x, y + side + 8, 14, 14), C::hex(col), t.border, 4);
    ui.cv.text_in(ui.f, PX, R::new(x + 20, y + side + 4, side - 20, 22), &format!("#{col:06x}"), t.text);
    ui.cv.text_in(ui.f, PX, R::new(x, y + side + 24, side, 20), &format!("{px}, {py}"), t.text_faint);
}

pub(crate) fn top_bar(ui: &mut Ui, sn: &Snap, w: i32) {
    let t = ui.t;
    let modes = [(Mode::Area, "область", "crop_", "m:area"), (Mode::Window, "окно", "window", "m:window"), (Mode::Screen, "экран", "screen", "m:screen")];
    let bw = 112;
    let rec_w = 108;
    let tw = bw * 3 + 8 * 2 + 16 + 44 + rec_w + 8;
    let r = R::new((w - tw) / 2, 18, tw, 44);
    neri_px::orbit::panel(ui, r, true, &BoxStyle::new(t.panel.alpha(0.96), t.border.lerp(t.red, 0.5)).shadow(4));
    ui.zone(r, Act::Btn("none"), Cur::Default);
    for (i, (m, label, icon, act)) in modes.iter().enumerate() {
        let br = R::new(r.x + 8 + i as i32 * (bw + 8), r.y + 7, bw, 30);
        let icon = if *icon == "crop_" { "rect" } else { icon };
        neri_px::orbit::btn(ui, br, label, icon, Tone::Ghost, sn.mode == *m, true, Act::Btn(act));
    }
    neri_px::orbit::btn(ui, R::new(r.right() - 40, r.y + 7, 32, 30), "", "timer", Tone::Ghost, false, true, Act::Btn("delay"));
    // запись экрана: область (если выделена) или весь монитор; идёт запись — кнопка её останавливает
    let on = crate::record::running().is_some();
    let rr = R::new(r.right() - 40 - 8 - rec_w, r.y + 7, rec_w, 30);
    let label = &if on { crate::tf!("стоп", "stop", "parar") } else { crate::tf!("запись", "record", "gravar") };
    neri_px::orbit::btn(ui, rr, label, "", if on { Tone::Primary } else { Tone::Ghost }, on, true, Act::Btn("record"));
    if neri_px::orbit::on() {
        ui.cv.rounded(R::new(rr.x + 12, rr.cy() - 4, 8, 8), 4, if on { C(0xffffffff) } else { C(0xffe5484d) });
    } else {
        ui.cv.fill(R::new(rr.x + 10, rr.y + 11, 8, 8), if on { C(0xffffffff) } else { C(0xffe5484d) });
    }
    let hint = &crate::keys::hint(false, sn.mode, sn.anchor.is_some());
    let hw = (ui.w(PX, hint) + 24).min(w - 16);
    let hr = R::new((w - hw) / 2, r.bottom() + 8, hw, 24);
    neri_px::orbit::panel(ui, hr, true, &BoxStyle::new(t.bg.alpha(0.85), C(0)));
    ui.text_center(PX, hr, hint, t.text_dim);
}

/// the hint line of the editor, at the top where the mode bar was
pub(crate) fn editor_hint(ui: &mut Ui, sn: &Snap, w: i32) {
    let t = ui.t;
    let hint = &crate::keys::hint(true, sn.mode, false);
    let hw = (ui.w(PX, hint) + 24).min(w - 16);
    let hr = R::new((w - hw) / 2, 18, hw, 24);
    neri_px::orbit::panel(ui, hr, true, &BoxStyle::new(t.bg.alpha(0.85), C(0)));
    ui.text_center(PX, hr, hint, t.text_dim);
}

/// the cheat sheet (`?`): every key in four groups
pub(crate) fn cheat_sheet(ui: &mut Ui, w: i32, h: i32) {
    let t = ui.t;
    ui.cv.fill(R::new(0, 0, w, h), t.bg.alpha(0.72));
    let secs = crate::keys::sheet();
    let (kw, lw, row, pad) = (150, 290, 24, 24);
    let col_w = kw + lw + 16;
    let colh = |i: usize| secs[i].1.len() as i32 * row + 40;
    let left = colh(0) + colh(1);
    let right = colh(2) + colh(3);
    let ph = left.max(right) + 2 * pad + 36;
    let pw = col_w * 2 + 3 * pad;
    let (pw, ph) = (pw.min(w - 16), ph.min(h - 16));
    let r = R::new((w - pw) / 2, (h - ph) / 2, pw, ph);
    ui.cv.fill(r.inset(2), t.panel);
    neri_px::orbit::panel(ui, r, false, &BoxStyle::new(t.panel, t.border).shadow(6));
    ui.text_in(PX, R::new(r.x + pad, r.y + 14, r.w - 2 * pad, 22), &crate::tf!("Клавиши скриншота", "Screenshot keys", "Teclas da captura"), t.text);
    let mut ys = [r.y + pad + 30, r.y + pad + 30];
    for (i, (title, rows)) in secs.iter().enumerate() {
        let c = i / 2;
        let x = r.x + pad + c as i32 * (col_w + pad);
        let y = &mut ys[c];
        ui.text_in(PX, R::new(x, *y, col_w, 20), title, t.red);
        *y += 26;
        for (k, what) in rows {
            let arrows = k.contains('←');
            let kr = R::new(x, *y, if arrows { 4 * 16 + 18 } else { ui.w(PX, k) + 14 }, 20);
            neri_px::orbit::panel(ui, kr, true, &BoxStyle::new(t.surface_hi.alpha(0.9), t.border));
            if arrows {
                // the four arrow keys: line glyphs (the text font has no arrows of its own)
                for (n, g) in ["arrow-left", "arrow-right", "arrow-up", "arrow-down"].iter().enumerate() {
                    ui.cv.icon_st(g, R::new(kr.x + 9 + n as i32 * 16, kr.y, 16, kr.h), 12, t.text, neri_px::vicon::St::FULL);
                }
            } else {
                ui.text_center(PX, kr, k, t.text);
            }
            let lx = x + kw.max(kr.w + 8);
            ui.text_in(PX, R::new(lx, *y, x + col_w - lx, 20), what, t.text_dim);
            *y += row;
        }
        *y += 14;
    }
    let foot = crate::tf!("любая клавиша — закрыть", "any key closes", "qualquer tecla fecha");
    ui.text_center(PX, R::new(r.x, r.bottom() - 30, r.w, 20), &foot, t.text_faint);
}

pub(crate) fn toolbar(ui: &mut Ui, sn: &Snap, sel: R, w: i32, h: i32) {
    let t = ui.t;
    let bs = 30;
    let colors = Snap::colors(&t);
    let n_tools = TOOLS.len() as i32;
    let extra = sn.ocr as i32 + sn.qr as i32;
    let tw = 8 + n_tools * (bs + 2) + 10 + 6 * 22 + 10 + 3 * (bs + 2) + 10 + (5 + extra) * (bs + 2) + 4;
    let th = 44;
    let mut x = sel.x + (sel.w - tw) / 2;
    x = x.clamp(6, (w - tw - 6).max(6));
    let mut y = sel.bottom() + 10;
    if y + th > h - 6 {
        y = sel.y - th - 34;
        if y < 6 {
            y = sel.bottom() - th - 10;
        }
    }
    let r = R::new(x, y, tw, th);
    neri_px::orbit::panel(ui, r, true, &BoxStyle::new(t.panel.alpha(0.97), t.border.lerp(t.red, 0.5)).shadow(4));
    ui.zone(r, Act::Btn("none"), Cur::Default);
    let by = r.y + 7;
    let mut bx = r.x + 8;
    for (tool, icon, act, _) in TOOLS {
        neri_px::orbit::btn(ui, R::new(bx, by, bs, bs), "", icon, Tone::Ghost, sn.tool == *tool, true, Act::Btn(act));
        bx += bs + 2;
    }
    bx += 4;
    ui.cv.fill(R::new(bx, by + 4, 1, bs - 8), t.border);
    bx += 6;
    for (i, c) in colors.iter().enumerate() {
        let cr = R::new(bx + 2, by + 6, 18, 18);
        let hov = ui.hover(cr);
        if neri_px::orbit::on() {
            // Orbit: a round swatch (18 px disc: a true circle) with a dark rim, the chosen one wears a ring in the accent
            let k = neri_px::orbit::tok(ui);
            if sn.color == i {
                ui.cv.round_ring(R::new(cr.x - 3, cr.y - 3, cr.w + 6, cr.h + 6), (cr.w + 6) / 2, 2, k.roles.accent);
            } else if hov {
                ui.cv.round_ring(R::new(cr.x - 2, cr.y - 2, cr.w + 4, cr.h + 4), (cr.w + 4) / 2, 1, k.border.glass_hover);
            }
            ui.cv.plate(cr, cr.w / 2, &neri_px::shape::Coat::fill(*c).with_border(C::hex(0x0b0909).alpha(0.8), 1));
            ui.zone(R::new(cr.x - 2, cr.y - 4, 22, 26), Act::Btn(COLOR_ACTS[i]), Cur::Pointer);
            bx += 22;
            continue;
        }
        if sn.color == i {
            ui.cv.outline(R::new(cr.x - 3, cr.y - 3, cr.w + 6, cr.h + 6), t.ember, 2);
        } else if hov {
            ui.cv.outline(R::new(cr.x - 2, cr.y - 2, cr.w + 4, cr.h + 4), t.border, 1);
        }
        ui.cv.fill(cr, *c);
        ui.cv.outline(cr, C::hex(0x0b0909), 1);
        ui.zone(R::new(cr.x - 2, cr.y - 4, 22, 26), Act::Btn(COLOR_ACTS[i]), Cur::Pointer);
        bx += 22;
    }
    bx += 4;
    ui.cv.fill(R::new(bx, by + 4, 1, bs - 8), t.border);
    bx += 6;
    // толщина: три точки разного размера
    for (k, sz) in [(0, 2), (1, 4), (2, 8)] {
        let br = R::new(bx, by, bs, bs);
        let on = sn.size == [2, 4, 8][k];
        neri_px::orbit::btn(ui, br, "", "", Tone::Ghost, on, true, Act::Btn(["s:2", "s:4", "s:8"][k]));
        let d = sz.max(2);
        let dot = R::new(br.x + (bs - d) / 2, br.y + (bs - d) / 2, d, d);
        let ink = if on { C(0xffffffff) } else { t.text_dim };
        if neri_px::orbit::on() {
            ui.cv.rounded(dot, d / 2, ink); // even diameters in an even button: a true, centred circle
        } else {
            ui.cv.fill(dot, ink);
        }
        bx += bs + 2;
    }
    bx += 4;
    ui.cv.fill(R::new(bx, by + 4, 1, bs - 8), t.border);
    bx += 6;
    let mut acts: Vec<(&str, &str, bool)> = vec![("left", "undo", !sn.marks.is_empty())];
    // распознать: текст (tesseract) и QR (zbarimg) — только если они есть
    if sn.ocr {
        acts.push(("text", "ocr", true));
    }
    if sn.qr {
        acts.push(("qr", "qr", true));
    }
    acts.extend([("copy", "copy", true), ("down", "save", true), ("folder", "saveas", true), ("close", "close", true)]);
    for (icon, act, on) in acts {
        let tone = if act == "save" { Tone::Primary } else { Tone::Ghost };
        neri_px::orbit::btn(ui, R::new(bx, by, bs, bs), "", icon, tone, false, on && !sn.busy, Act::Btn(act));
        bx += bs + 2;
    }
    // подсказка к кнопке под курсором
    if let Some((_, px, py)) = &sn.ptr {
        let tip = ui.zones.iter().rev().find(|z| z.r.contains(*px as f64, *py as f64)).and_then(|z| match &z.act {
            Act::Btn(a) => tip_of(a),
            _ => None,
        });
        if let Some(tip) = tip {
            let tw2 = ui.w(PX, tip) + 18;
            let tr = R::new((*px - tw2 / 2).clamp(4, w - tw2 - 4), if r.y > 40 { r.y - 28 } else { r.bottom() + 6 }, tw2, 22);
            neri_px::orbit::panel(ui, tr, true, &BoxStyle::new(t.panel, t.red));
            ui.text_center(PX, tr, tip, t.text);
        }
    }
}

pub(crate) fn tip_of(a: &str) -> Option<&'static str> {
    Some(match a {
        "t:select" => "выделение · 1",
        "t:pen" => "перо · 2",
        "t:rect" => "рамка · 3",
        "t:arrow" => "стрелка · 4",
        "t:marker" => "маркер · 5",
        "t:mosaic" => "мозаика · 6",
        "t:count" => "номерок · 7",
        "t:pick" => "пипетка: цвет в буфер · 8",
        "ocr" => "текст в буфер (tesseract)",
        "qr" => "QR-код в буфер",
        "undo" => "отменить · ctrl+z",
        "copy" => "в буфер · ctrl+c",
        "save" => "сохранить · enter",
        "saveas" => "сохранить как… · ctrl+s",
        "close" => "отмена · esc",
        "s:2" | "s:4" | "s:8" => "толщина · колесо",
        _ => return None,
    })
}
