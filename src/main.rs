// neri-shot — скриншоты для Wayland: заморозить экран, выделить, разметить, скопировать, сохранить,
// прочитать текст или QR. Работает сам по себе, на любом композиторе с layer-shell и screencopy.
//
//   neri-shot [area|window|screen] [--delay СЕК]
//   neri-shot pick                     пипетка: цвет с экрана (pick.rs)
//   neri-shot record [screen|area|stop] [--audio] [--delay СЕК]  запись экрана (повторный вызов останавливает)
//   neri-shot ocr ФАЙЛ                 текст с картинки
//   neri-shot shot [-o ПАПКА] [--lang en]   снимки оверлея в PNG без Wayland

mod pick;
mod setup;
mod app;
mod cfg;
mod convert;
mod draw;
mod i18n;
mod keys;
mod notify;
mod ocr;
mod record;
mod snap;
mod winshot;

use snap::Mode;
use std::path::PathBuf;
use neri_px::{font, gfx, icons, look, ui};

const HELP: &str = "neri-shot [area|window|screen] [--delay SECONDS]
neri-shot pick                    colour picker: a colour from the screen (Super+/)
neri-shot record [screen|area|stop] [--audio] [--delay SECONDS]   (run again to stop; needs wf-recorder)
neri-shot gif FILE [FROM TO]       a GIF from a recording (or a part of it); needs ffmpeg
neri-shot trim FILE FROM TO       cut a recording without re-encoding (times: 90, 1:30, 0:01:30.5; - for not set)
neri-shot share FILE              a copy of a recording under 16 MB for WhatsApp and the like (H.264, AAC); needs ffmpeg
neri-shot ocr FILE
neri-shot install|uninstall|deps
neri-shot shot [-o DIR] [--lang en] [--frame PNG]

settings: ~/.config/neri/shot.json, look: ~/.config/neri/style.json and style.shot.json";

fn main() {
    neri_px::paths::migrate_legacy();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Some(c) = neri_px::install::dispatch(&setup::SPEC, &args) {
        std::process::exit(c);
    }
    let mut mode = Mode::Area;
    let mut delay = 0u32;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--version" => return println!("neri-shot {}", env!("CARGO_PKG_VERSION")),
            "-h" | "--help" => return println!("{HELP}"),
            "shot" => std::process::exit(shot(&args[1..])),
            "record" => {
                i18n::set(&look::Look::load("shot").lang);
                std::process::exit(record::run(&args[1..], &cfg::Cfg::load()));
            }
            "gif" | "trim" => {
                i18n::set(&look::Look::load("shot").lang);
                std::process::exit(convert::cli(a, &args[1..]));
            }
            "share" => {
                i18n::set(&look::Look::load("shot").lang);
                std::process::exit(convert::share_cli(&args[1..]));
            }
            "ocr" => {
                i18n::set(&look::Look::load("shot").lang);
                std::process::exit(ocr::cli(&args[1..]));
            }
            "area" => mode = Mode::Area,
            "pick" => mode = Mode::Pick,
            "window" => mode = Mode::Window,
            "screen" => mode = Mode::Screen,
            "--delay" => delay = cfg::parse_delay(it.next().map(|d| d.as_str())),
            other => {
                eprintln!("neri-shot: unknown argument: {other}\n{HELP}");
                std::process::exit(2);
            }
        }
    }
    let Some(lock) = take_lock() else { return };
    let look = look::Look::load("shot");
    i18n::set(&look.lang);
    // окно на niri: без оверлея, средствами самого niri (см. winshot.rs); иначе — оверлей, как раньше
    if mode == Mode::Window {
        if delay > 0 {
            std::thread::sleep(std::time::Duration::from_secs(delay as u64));
        }
        if let Some(code) = winshot::run(&cfg::Cfg::load()) {
            std::process::exit(code);
        }
    }
    std::process::exit(app::run(mode, delay, look, cfg::Cfg::load(), lock));
}

/// Один оверлей на сеанс: повторное нажатие закрывает открытый. None — так и вышло, этому процессу
/// делать нечего; Some(None) — замка нет (нет XDG_RUNTIME_DIR), работаем без него
fn take_lock() -> Option<Option<std::fs::File>> {
    use std::io::{Read, Seek, Write};
    use std::os::unix::io::AsRawFd;
    let Some(dir) = std::env::var_os("XDG_RUNTIME_DIR") else { return Some(None) };
    let Ok(mut f) = std::fs::OpenOptions::new().create(true).truncate(false).read(true).write(true).open(PathBuf::from(dir).join("neri-shot.lock")) else { return Some(None) };
    // SAFETY: flock на своём открытом файле; снимается при закрытии
    if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let mut s = String::new();
        let _ = f.read_to_string(&mut s);
        if let Ok(pid) = s.trim().parse::<i32>() {
            // SAFETY: простой сигнал процессу из своего же файла замка
            unsafe { libc::kill(pid, libc::SIGTERM) };
        }
        return None;
    }
    let _ = f.set_len(0);
    let _ = f.rewind();
    let _ = write!(f, "{}", std::process::id());
    Some(Some(f))
}

/// offscreen: выбор области и разметка на нарисованном «рабочем столе»
fn shot(args: &[String]) -> i32 {
    let mut out = PathBuf::from("shots");
    let mut lang = String::new();
    let mut frame = None;
    let mut scale = 1.0f32;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "-o" => out = it.next().map(PathBuf::from).unwrap_or(out),
            "--lang" => lang = it.next().cloned().unwrap_or_default(),
            "--scale" => scale = it.next().and_then(|v| v.parse().ok()).unwrap_or(1.0),
            // настоящий кадр экрана под оверлеем (картинки для README)
            "--frame" => frame = it.next().and_then(|f| image::open(f).ok()).map(|i| i.to_rgb8()),
            _ => {}
        }
    }
    let (w, h) = frame.as_ref().map_or((1280, 720), |f| (f.width() as i32, f.height() as i32));
    let frame_px = frame.map(|f| f.pixels().map(|p| 0xff000000 | (p[0] as u32) << 16 | (p[1] as u32) << 8 | p[2] as u32).collect::<Vec<u32>>());
    let mut look = look::Look::load("shot");
    look.animations = false;
    if !lang.is_empty() {
        look.lang = lang.clone();
    }
    i18n::set(&look.lang);
    // русская надпись без перевода — ошибка на любом языке, кроме русского; `--fit`: надписи, которым тесно
    let audit = !matches!(neri_px::i18n::normalize(&lang), "ru" | "");
    i18n::audit(audit);
    neri_px::gfx::watch_text(args.iter().any(|a| a == "--fit"));
    let _ = std::fs::create_dir_all(&out);
    let mut fonts = font::Fonts::with(look.font("shot"));
    let mut ic = icons::Icons::new("");
    let t0 = std::time::Instant::now();
    let mut bad = 0;
    for (name, edit) in [("pick", false), ("edit", true), ("colour", false), ("help", true), ("anchor", false), ("reading", true), ("qr-none", true), ("text-none", true)] {
        let mut sn = snap::Snap::mock(w, h, edit, &look.theme, frame_px.clone());
        // пипетка: лента выбранных, формат, надпись «скопировано»
        if name == "colour" {
            sn.pick = Some(pick::PickState { fmt: pick::Fmt::Hex, history: vec![0x7e82a8, 0xc82828, 0x1a1622, 0xeceaf2, 0x3a9fd0], at: None, note: Some(("copied #7e82a8".into(), std::time::Instant::now())) });
        }
        if name == "help" {
            sn.help = true;
        }
        // an area drawn from the keyboard: the first corner set, the arrows pull the second
        if name == "anchor" {
            let k = |v: i32| v * w / 1280;
            sn.anchor = Some((k(300), k(200)));
            sn.sel = Some((String::new(), neri_px::gfx::R::new(k(300), k(200), k(420), k(260))));
            sn.ptr = Some((String::new(), k(719), k(459)));
        }
        match name {
            "reading" => sn.note = Some(snap::Note::Reading(true)),
            "qr-none" => sn.note = Some(snap::Note::NotFound(true)),
            "text-none" => sn.note = Some(snap::Note::NotFound(false)),
            _ => {}
        }
        let (pw, ph) = neri_px::gfx::phys(w, h, scale as f64);
        let mut buf = vec![0u32; (pw * ph) as usize];
        let mut ui = ui::Ui { cv: gfx::Canvas::scaled(&mut buf, w, h, scale), f: &mut fonts, ic: &mut ic, t: look.theme, zones: vec![], ptr: None, down: false, anim: false, blink: false, tr: i18n::tr };
        draw::draw(&mut ui, &sn, true, t0, "", w, h);
        drop(ui);
        let rgba: Vec<u8> = buf.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8, 255]).collect();
        let f = out.join(format!("{name}.png"));
        if image::save_buffer(&f, &rgba, pw as u32, ph as u32, image::ExtendedColorType::Rgba8).is_err() {
            bad += 1;
        }
        println!("{}", f.display());
        for p in neri_px::gfx::fit_report() {
            println!("  layout [{name}]: {p}");
            bad += 1;
        }
    }
    let missed = i18n::take_missed();
    for m in &missed {
        eprintln!("no translation: {m}");
    }
    i32::from(bad > 0 || !missed.is_empty())
}
