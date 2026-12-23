// Снимок окна на niri без оверлея. Окна для выбора мышью берут положение плитки из `niri msg windows`, а
// niri 26.04 его не отдаёт (tile_pos_in_workspace_view = null у всех окон), так что выбор окна давно
// не находил ни одного. Вместо этого просим сам niri: `screenshot-window` снимает сфокусированное окно
// точно (со скруглёнными углами, даже если оно частично за экраном) и кладёт его в буфер обмена; отсюда мы
// берём PNG, пишем в папку по настройкам и говорим об этом тем же уведомлением. None — niri нет или не
// вышло: тогда работает обычный оверлей.

use crate::cfg::Cfg;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};
use neri_px::paths::find_exe;

/// картинка из буфера обмена (PNG); None — там не картинка
fn clipboard_png() -> Option<Vec<u8>> {
    let o = Command::new("wl-paste").args(["--no-newline", "--type", "image/png"]).stderr(Stdio::null()).output().ok()?;
    (o.status.success() && o.stdout.starts_with(b"\x89PNG")).then_some(o.stdout)
}

/// niri, wl-paste и сеанс niri на месте
pub fn available() -> bool {
    std::env::var_os("NIRI_SOCKET").is_some() && find_exe("niri").is_some() && find_exe("wl-paste").is_some()
}

/// номер окна из ответа `niri msg -j pick-window`: окно или null (Esc — выбор отменён)
pub(crate) fn picked_id(json: &[u8]) -> Option<u64> {
    serde_json::from_slice::<serde_json::Value>(json).ok()?.get("id")?.as_u64()
}

/// снимок окна, по которому щёлкнут: niri сам показывает перекрестие и ждёт щелчка (Esc — отмена).
/// Оверлей своих окон не видит (niri не отдаёт положение окон в ленте), поэтому режим «окно» идёт сюда,
/// а не снимает весь монитор. Some(0) и при отмене: отменить — не ошибка
pub fn pick(cfg: &Cfg) -> Option<i32> {
    if !available() {
        return None;
    }
    let o = Command::new("niri").args(["msg", "-j", "pick-window"]).stderr(Stdio::null()).output().ok()?;
    if !o.status.success() {
        return None;
    }
    match picked_id(&o.stdout) {
        Some(id) => shoot(cfg, Some(id)),
        None => Some(0),
    }
}

/// один снимок окна в фокусе; Some(код выхода), если этим путём всё сделано
pub fn run(cfg: &Cfg) -> Option<i32> {
    if !available() {
        return None;
    }
    shoot(cfg, None)
}

fn shoot(cfg: &Cfg, id: Option<u64>) -> Option<i32> {
    let before = clipboard_png();
    let mut args: Vec<String> = ["msg", "action", "screenshot-window", "--write-to-disk", "false", "--show-pointer", "false"].map(String::from).to_vec();
    if let Some(id) = id {
        args.extend(["--id".to_string(), id.to_string()]);
    }
    let ok = Command::new("niri")
        .args(&args)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success());
    if !ok {
        return None;
    }
    // niri кладёт картинку в буфер на следующем кадре: ждём, пока она там изменится
    let t0 = Instant::now();
    let png = loop {
        if let Some(p) = clipboard_png() {
            if before.as_ref() != Some(&p) {
                break p;
            }
        }
        if t0.elapsed() > Duration::from_millis(2500) {
            return None;
        }
        std::thread::sleep(Duration::from_millis(60));
    };
    let mut saved = None;
    if cfg.save || !cfg.copy {
        let dir = cfg.folder();
        let path = dir.join(crate::snap::file_name(&cfg.prefix));
        let _ = std::fs::create_dir_all(&dir);
        // a name that is taken becomes "…-2.png": two window shots in one second must not overwrite each other
        match crate::snap::write_new(&path, &png) {
            Ok(path) => saved = Some(path),
            Err(e) => {
                crate::notify::send(crate::i18n::tr("скриншот не сохранился"), &e.to_string(), None, &[], 0);
                return Some(1);
            }
        }
    }
    if cfg.notify {
        let summary = if saved.is_some() { crate::i18n::tr("скриншот сохранён") } else { crate::i18n::tr("скриншот в буфере обмена") };
        let body = saved.as_ref().map(|p| neri_px::paths::pretty(p)).unwrap_or_default();
        // как у области и экрана: миниатюра снятого окна и кнопки «открыть», «в папке»
        match crate::snap::thumb_of_png(&png) {
            Some(thumb) => crate::snap::announce(summary, &body, &thumb, saved.clone()),
            None => {
                crate::notify::send(summary, &body, None, &[], 0);
            }
        }
    }
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::picked_id;

    /// снимок окна получает миниатюру для уведомления, как область и экран
    #[test]
    fn a_window_shot_gets_a_thumbnail() {
        let mut png = vec![];
        image::RgbaImage::from_pixel(944, 1028, image::Rgba([40, 40, 40, 255])).write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png).unwrap();
        let t = crate::snap::thumb_of_png(&png).expect("a thumbnail");
        assert!(t.w <= crate::notify::THUMB_W && t.h <= crate::notify::THUMB_H && t.w > 0);
        assert!(crate::snap::thumb_of_png(b"not a png").is_none());
    }

    #[test]
    fn the_picked_window_or_a_cancel() {
        assert_eq!(picked_id(br#"{"id":42,"title":"x","app_id":"kitty"}"#), Some(42));
        assert_eq!(picked_id(b"null"), None, "Esc: nothing picked");
        assert_eq!(picked_id(b""), None);
    }
}
