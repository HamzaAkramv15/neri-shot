// Запись экрана: `neri-shot record [screen|area] [--audio] [--delay СЕК]` начинает, повторный `neri-shot record` (или `record stop`)
// заканчивает. Пишет wf-recorder (тот же screencopy, что у grim): видео в папку записей, в имени .mp4. Выбор области — slurp, если он есть.
// Состояние — файл $XDG_RUNTIME_DIR/neri-record.pid «pid путь»: по нему красная точка в баре шелла (shell/src/recording.rs) знает, что запись идёт,
// и тем же вызовом шелл останавливает её при блокировке. Формат файла — договор с шеллом, менять его нельзя.
// Вся работа идёт через `Deps` (где файл состояния, какие программы есть, как запустить): настоящие берёт `run`, проверки — подставные.

use crate::cfg::Cfg;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

/// имя процесса записи в /proc: по нему отличаем свой wf-recorder от чужого процесса, получившего тот же pid
const RECORDER: &str = "wf-recorder";

fn state_file() -> PathBuf {
    PathBuf::from(std::env::var("XDG_RUNTIME_DIR").unwrap_or_else(|_| "/tmp".into())).join("neri-record.pid")
}

#[derive(Debug, PartialEq)]
struct State {
    pid: i32,
    file: String,
}

fn parse_state(text: &str) -> Option<State> {
    let (pid, file) = text.trim().split_once(' ')?;
    let pid: i32 = pid.parse().ok().filter(|p| *p > 1)?;
    (!file.is_empty()).then(|| State { pid, file: file.to_string() })
}

fn render_state(pid: u32, file: &Path) -> String {
    format!("{pid} {}", file.display())
}

/// живёт ли процесс `pid` и зовётся ли он `comm` (зомби не в счёт: он уже закончил). Чужой процесс с тем же номером — не наша запись:
/// ему нельзя слать SIGINT
fn alive_as(pid: i32, comm: &str, proc_root: &Path) -> bool {
    let Ok(stat) = std::fs::read_to_string(proc_root.join(pid.to_string()).join("stat")) else { return false };
    // «pid (имя) S …»: имя может содержать пробелы и скобки, поэтому режем по первой «(» и последней «)»
    let (Some(a), Some(b)) = (stat.find('('), stat.rfind(')')) else { return false };
    let state = stat[b + 1..].trim_start().chars().next();
    stat[a + 1..b] == *comm && !matches!(state, Some('Z' | 'X') | None)
}

/// pid и файл идущей записи
pub fn running() -> Option<(i32, String)> {
    running_at(&state_file(), RECORDER, Path::new("/proc"))
}

fn running_at(state: &Path, comm: &str, proc_root: &Path) -> Option<(i32, String)> {
    let s = parse_state(&std::fs::read_to_string(state).ok()?)?;
    alive_as(s.pid, comm, proc_root).then_some((s.pid, s.file))
}

/// a note about a recording: a click opens the file when the body is one, else the Videos folder
fn say(summary: &str, body: &str) {
    let file = Path::new(body);
    let target = file.is_absolute().then_some(file);
    crate::notify::send_open(summary, body, None, &[], 0, target, &out_dir(&Cfg::load()));
}

/// видео ложатся в recordDir (пусто — «Видео»); папка снимков им больше не служит
fn out_dir(cfg: &Cfg) -> PathBuf {
    let d = cfg.record_dir.trim();
    if d.is_empty() {
        neri_px::paths::home().join("Videos")
    } else {
        neri_px::paths::expand(d)
    }
}

/// монитор выхода по умолчанию (то, что играет): имя приёмника из pactl + «.monitor»
fn default_monitor() -> Option<String> {
    let o = Command::new("pactl").arg("get-default-sink").output().ok()?;
    let s = String::from_utf8_lossy(&o.stdout).trim().to_string();
    (o.status.success() && !s.is_empty()).then(|| format!("{s}.monitor"))
}

#[derive(Debug, PartialEq, Default)]
struct Opts {
    area: bool,
    audio: bool,
    delay: u32,
    stop: bool,
    output: Option<String>,
    region: Option<String>,
}

fn parse_args(args: &[String]) -> Result<Opts, String> {
    let mut o = Opts::default();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "area" => o.area = true,
            "screen" => {}
            "stop" => o.stop = true,
            "--audio" => o.audio = true,
            "--delay" => o.delay = crate::cfg::parse_delay(it.next().map(|d| d.as_str())),
            // из оверлея: монитор и область в общих координатах ("x,y WxH")
            "--output" => o.output = Some(it.next().cloned().ok_or("--output needs a monitor name")?),
            "--region" => o.region = Some(it.next().cloned().ok_or("--region needs an area")?),
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    Ok(o)
}

/// фильтр кадра: чётные размеры (yuv420p иных не знает), RGB -> YUV по bt709 в «телевизионном» диапазоне 16..235.
/// Без него wf-recorder отдаёт кодеку полный диапазон без пометок, и плеер показывает «выцветшую» картинку
pub const VIDEO_FILTER: &str = "crop=trunc(iw/2)*2:trunc(ih/2)*2,scale=out_color_matrix=bt709:out_range=tv:flags=accurate_rnd+full_chroma_int,format=yuv420p";

/// crf по настройке качества: чем меньше, тем лучше и больше файл
fn crf(quality: &str) -> u32 {
    match quality {
        "high" => 16,
        "small" => 26,
        _ => 21,
    }
}

/// кодек и цвет: H.264 High, yuv420p, уровень 4.2, bt709 с пометками (телефоны и WhatsApp принимают только это; по умолчанию
/// wf-recorder пишет VP9 в mp4, и такой файл не открывается)
fn video_args(cfg: &Cfg) -> Vec<String> {
    let mut a: Vec<String> = ["-c", "libx264", "-x", "yuv420p", "-F", VIDEO_FILTER].iter().map(|s| s.to_string()).collect();
    for p in ["preset=veryfast".to_string(), format!("crf={}", crf(&cfg.record_quality)), "profile=high".into(), "level=4.2".into(), "colorspace=bt709".into(), "color_primaries=bt709".into(), "color_trc=bt709".into(), "color_range=tv".into()] {
        a.extend(["-p".to_string(), p]);
    }
    a
}

/// командная строка wf-recorder: файл, кодек, частота, звук (флаг --audio или настройка recordAudio: mic — источник по умолчанию,
/// system — монитор выхода по умолчанию), область главнее монитора
fn recorder_args(file: &Path, cfg: &Cfg, o: &Opts, geom: Option<&str>, monitor: Option<&str>) -> Vec<String> {
    let mut a = vec!["-y".to_string(), "-f".to_string(), file.display().to_string()];
    a.extend(video_args(cfg));
    if cfg.record_fps > 0 {
        a.extend(["-r".to_string(), cfg.record_fps.to_string()]);
    }
    let audio = matches!((o.audio, cfg.record_audio.as_str()), (_, "system") | (true, _) | (_, "mic"));
    if audio {
        a.extend(["-C".to_string(), "aac".to_string()]);
    }
    match (o.audio, cfg.record_audio.as_str()) {
        (_, "system") => a.push(match monitor {
            Some(d) => format!("--audio={d}"),
            None => "--audio".to_string(),
        }),
        (true, _) | (_, "mic") => a.push("--audio".to_string()),
        _ => {}
    }
    if let Some(g) = geom {
        a.extend(["-g".to_string(), g.to_string()]);
    } else if let Some(out) = &o.output {
        a.extend(["-o".to_string(), out.clone()]);
    }
    a
}

/// всё, чем запись касается мира
struct Deps<'a> {
    state: PathBuf,
    proc_root: PathBuf,
    comm: &'a str,
    /// есть ли программа в системе
    have: &'a dyn Fn(&str) -> bool,
    /// выбор области: Ok(Some) — выбрана, Ok(None) — отменили, Err — slurp не запустился
    slurp: &'a dyn Fn() -> Result<Option<String>, ()>,
    /// запустить запись, вернуть pid
    spawn: &'a dyn Fn(&[String]) -> std::io::Result<u32>,
    say: &'a dyn Fn(&str, &str),
    /// запись сохранена (файл): уведомление, к которому при ffmpeg добавляется кнопка «в GIF»
    saved: &'a dyn Fn(&str),
    wait: &'a dyn Fn(Duration),
    /// сколько ждать, пока wf-recorder дописывает файл после SIGINT
    patience: Duration,
    /// сколько ждать после запуска, прежде чем считать, что запись пошла
    settle: Duration,
}

/// закончить запись: SIGINT (wf-recorder дописывает файл), ждать до `patience`. true — закончилась
fn stop_running(pid: i32, d: &Deps) -> bool {
    // SAFETY: SIGINT — штатный способ закончить wf-recorder; номер проверен alive_as: это наш wf-recorder, а не чужой процесс
    unsafe { libc::kill(pid, libc::SIGINT) };
    let step = Duration::from_millis(100);
    let mut waited = Duration::ZERO;
    while alive_as(pid, d.comm, &d.proc_root) && waited < d.patience {
        (d.wait)(step);
        waited += step;
    }
    !alive_as(pid, d.comm, &d.proc_root)
}

fn run_with(args: &[String], cfg: &Cfg, d: &Deps) -> i32 {
    let o = match parse_args(args) {
        Ok(o) => o,
        Err(e) => {
            eprintln!("neri-shot record: {e}");
            return 2;
        }
    };
    // уже идёт: любое повторное обращение останавливает
    if let Some((pid, file)) = running_at(&d.state, d.comm, &d.proc_root) {
        if stop_running(pid, d) {
            let _ = std::fs::remove_file(&d.state);
            (d.saved)(&file);
            return 0;
        }
        // не закончилась: файл состояния остаётся, повторный вызов попробует снова; «сохранена» тут была бы неправдой
        (d.say)(&crate::tf!("запись не остановилась", "recording did not stop", "a gravação não parou"), &crate::tf!("wf-recorder (pid {}) ещё дописывает {}; повтори жест через минуту", "wf-recorder (pid {}) is still finishing {}; run the shortcut again in a minute", "o wf-recorder (pid {}) ainda está terminando {}; use o atalho de novo em um minuto", pid, file));
        return 1;
    }
    // от прошлой записи остался файл с мёртвым pid: красная точка в баре не должна гореть из-за него
    let _ = std::fs::remove_file(&d.state);
    if o.stop {
        (d.say)(&crate::tf!("запись не идёт", "no recording in progress", "nenhuma gravação em andamento"), "");
        return 1;
    }
    if !(d.have)(RECORDER) {
        (d.say)(&crate::tf!("запись экрана не установлена", "screen recording is not installed", "a gravação de tela não está instalada"), &crate::tf!("нужна программа wf-recorder (sudo dnf install wf-recorder)", "needs wf-recorder (sudo dnf install wf-recorder)", "precisa do wf-recorder (sudo dnf install wf-recorder)"));
        return 1;
    }
    let mut geom = o.region.clone();
    if o.area && geom.is_none() {
        match (d.slurp)() {
            Ok(Some(g)) => geom = Some(g),
            Ok(None) => return 1, // выбор отменили
            Err(()) => {
                (d.say)(&crate::tf!("запись области не установлена", "area recording is not installed", "a gravação de área não está instalada"), &crate::tf!("для выбора области нужна программа slurp", "choosing an area needs slurp", "escolher uma área precisa do slurp"));
                return 1;
            }
        }
    }
    if o.delay > 0 {
        (d.wait)(Duration::from_secs(o.delay as u64));
    }
    let dir = out_dir(cfg);
    if let Err(e) = std::fs::create_dir_all(&dir) {
        (d.say)(&crate::tf!("запись не началась", "recording did not start", "a gravação não começou"), &format!("{}: {e}", dir.display()));
        return 1;
    }
    let file = dir.join(crate::snap::name_at(&cfg.prefix, &neri_px::time::local_now(), "mp4"));
    let monitor = if cfg.record_audio == "system" { default_monitor() } else { None };
    let argv = recorder_args(&file, cfg, &o, geom.as_deref(), monitor.as_deref());
    match (d.spawn)(&argv) {
        Ok(pid) => {
            if let Err(e) = neri_px::paths::write_atomic(&d.state, &render_state(pid, &file)) {
                // без файла состояния ни бар, ни повторный вызов не найдут запись: лучше не начинать вслепую
                // SAFETY: SIGINT своему только что запущенному wf-recorder
                unsafe { libc::kill(pid as i32, libc::SIGINT) };
                (d.say)(&crate::tf!("запись не началась", "recording did not start", "a gravação não começou"), &format!("{}: {e}", d.state.display()));
                return 1;
            }
            // wf-recorder, который не смог начать (нет доступа к экрану, занят диск), умирает сразу: честно скажем это, а не «запись идёт»
            (d.wait)(d.settle);
            if !alive_as(pid as i32, d.comm, &d.proc_root) {
                let _ = std::fs::remove_file(&d.state);
                (d.say)(&crate::tf!("запись не началась", "recording did not start", "a gravação não começou"), &crate::tf!("wf-recorder сразу закончил работу: проверь папку {} и разрешён ли захват экрана", "wf-recorder stopped at once: check the folder {} and that screen capture is allowed", "o wf-recorder parou na hora: verifique a pasta {} e se a captura de tela é permitida", dir.display()));
                return 1;
            }
            (d.say)(&crate::tf!("запись идёт", "recording", "gravando"), &crate::tf!("тот же жест — остановить", "run the same shortcut to stop", "use o mesmo atalho para parar"));
            0
        }
        Err(e) => {
            (d.say)(&crate::tf!("запись не началась", "recording did not start", "a gravação não começou"), &e.to_string());
            1
        }
    }
}

fn saved_title() -> String {
    crate::tf!("запись сохранена", "recording saved", "gravação salva")
}

/// «запись сохранена»; если есть ffmpeg — moov в начало файла (+faststart: проигрывается и отправляется без докачки конца), кнопки
/// «в GIF» и «для мессенджера» (до 16 МБ) на 20 секунд; recordShare делает копию для мессенджера сразу
fn announce_saved(file: &str, cfg: &Cfg) {
    if !crate::convert::available() {
        say(&saved_title(), file);
        return;
    }
    let path = Path::new(file);
    if let Err(e) = crate::convert::make_faststart(path) {
        eprintln!("neri-shot: faststart: {e}");
    }
    if cfg.record_share {
        share_notice(path);
        return;
    }
    let actions = vec![("gif".to_string(), crate::tf!("в GIF", "to GIF", "para GIF")), ("share".to_string(), crate::tf!("для мессенджера", "to share", "para compartilhar"))];
    match crate::notify::send_open(&saved_title(), file, None, &actions, 20, Some(path), &out_dir(cfg)).as_deref() {
        Some("gif") => match crate::convert::make_gif(path, None, None) {
            Ok(p) => say(&crate::tf!("GIF готов", "GIF ready", "GIF pronto"), &p.display().to_string()),
            Err(e) => say(&crate::tf!("GIF не получился", "the GIF failed", "o GIF falhou"), &e),
        },
        Some("share") => share_notice(path),
        _ => {}
    }
}

fn share_notice(file: &Path) {
    match crate::convert::make_share(file) {
        Ok((p, mb)) => say(&crate::tf!("копия для мессенджера готова", "share copy ready", "cópia para compartilhar pronta"), &format!("{} ({mb:.1} MB)", p.display())),
        Err(e) => say(&crate::tf!("копия не получилась", "the share copy failed", "a cópia falhou"), &e),
    }
}

pub fn run(args: &[String], cfg: &Cfg) -> i32 {
    let have = |p: &str| neri_px::paths::find_exe(p).is_some();
    let slurp = || match Command::new("slurp").output() {
        Ok(o) if o.status.success() && !o.stdout.is_empty() => Ok(Some(String::from_utf8_lossy(&o.stdout).trim().to_string())),
        Ok(_) => Ok(None),
        Err(_) => Err(()),
    };
    let spawn = |argv: &[String]| {
        let mut c = Command::new(RECORDER);
        c.args(argv).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        c.spawn().map(|child| child.id())
    };
    let wait = |t: Duration| std::thread::sleep(t);
    let deps = Deps { state: state_file(), proc_root: PathBuf::from("/proc"), comm: RECORDER, have: &have, slurp: &slurp, spawn: &spawn, say: &say, saved: &|f: &str| announce_saved(f, cfg), wait: &wait, patience: Duration::from_secs(10), settle: Duration::from_millis(700) };
    run_with(args, cfg, &deps)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn s(v: &[&str]) -> Vec<String> {
        v.iter().map(|x| x.to_string()).collect()
    }

    fn temp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("neri-record-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// a test world: a state file in a private folder, "recorders" that are `sleep` (or `true`) processes, every notice written down
    struct World {
        dir: PathBuf,
        said: RefCell<Vec<String>>,
        spawned: RefCell<Vec<Vec<String>>>,
        waited: RefCell<Duration>,
        recorder: &'static str,
        have: bool,
        slurp: Result<Option<String>, ()>,
        patience: Duration,
    }

    impl World {
        fn new(name: &str, recorder: &'static str) -> World {
            World { dir: temp(name), said: RefCell::new(vec![]), spawned: RefCell::new(vec![]), waited: RefCell::new(Duration::ZERO), recorder, have: true, slurp: Ok(Some("10,20 300x200".into())), patience: Duration::from_secs(5) }
        }

        fn state(&self) -> PathBuf {
            self.dir.join("neri-record.pid")
        }

        fn cfg(&self) -> Cfg {
            Cfg { record_dir: self.dir.join("videos").display().to_string(), ..Default::default() }
        }

        fn go(&self, args: &[&str]) -> i32 {
            let have = |_: &str| self.have;
            let slurp = || self.slurp.clone();
            let spawn = |argv: &[String]| -> std::io::Result<u32> {
                self.spawned.borrow_mut().push(argv.to_vec());
                // a stand-in recorder: `sleep` lives until SIGINT, `true` dies at once; a thread reaps it as init would
                let mut c = Command::new(self.recorder);
                match self.recorder {
                    "sleep" => {
                        c.arg("30");
                    }
                    "sh" => {
                        c.args(["-c", "trap '' INT; while :; do sleep 1; done"]);
                    }
                    _ => {}
                }
                let mut child = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()?;
                let pid = child.id();
                std::thread::spawn(move || {
                    let _ = child.wait();
                });
                Ok(pid)
            };
            let say = |a: &str, b: &str| self.said.borrow_mut().push(format!("{a}|{b}"));
            // real waiting for the short polls (the process must really end), none for the long start delay
            let wait = |t: Duration| {
                *self.waited.borrow_mut() += t;
                if t < Duration::from_secs(1) {
                    std::thread::sleep(t);
                }
            };
            let saved = |f: &str| self.said.borrow_mut().push(format!("{}|{f}", saved_title()));
            let d = Deps { state: self.state(), proc_root: PathBuf::from("/proc"), comm: self.recorder, have: &have, slurp: &slurp, spawn: &spawn, say: &say, saved: &saved, wait: &wait, patience: self.patience, settle: Duration::from_millis(300) };
            run_with(&s(args), &self.cfg(), &d)
        }

        fn last_said(&self) -> String {
            self.said.borrow().last().cloned().unwrap_or_default()
        }
    }

    impl Drop for World {
        fn drop(&mut self) {
            if let Some(st) = std::fs::read_to_string(self.state()).ok().and_then(|t| parse_state(&t)) {
                // SAFETY: SIGKILL to a stand-in `sleep` this test started
                unsafe { libc::kill(st.pid, libc::SIGKILL) };
            }
            let _ = std::fs::remove_dir_all(&self.dir);
        }
    }

    #[test]
    fn the_state_file_is_pid_space_path_and_a_path_with_spaces_survives() {
        let t = render_state(4242, Path::new("/home/me/My Videos/neri 1.mp4"));
        assert_eq!(t, "4242 /home/me/My Videos/neri 1.mp4");
        assert_eq!(parse_state(&t), Some(State { pid: 4242, file: "/home/me/My Videos/neri 1.mp4".into() }));
        assert_eq!(parse_state(&format!("{t}\n")).unwrap().pid, 4242, "a trailing newline is fine");
    }

    #[test]
    fn a_broken_state_file_is_no_recording() {
        for bad in ["", "abc", "123", "abc /x.mp4", "0 /x.mp4", "1 /x.mp4", "-5 /x.mp4", "12 ", "  "] {
            assert_eq!(parse_state(bad), None, "{bad:?}: pid 0 and 1 are never ours, and kill(-n) would hit a group");
        }
    }

    #[test]
    fn only_a_live_process_with_the_recorders_name_counts() {
        let mut c = Command::new("sleep").arg("30").spawn().unwrap();
        let pid = c.id() as i32;
        assert!(alive_as(pid, "sleep", Path::new("/proc")));
        assert!(!alive_as(pid, RECORDER, Path::new("/proc")), "another program with this number is not our recording");
        assert!(!alive_as(999_999_999, "sleep", Path::new("/proc")), "no such process");
        c.kill().unwrap();
        // killed but not yet reaped: a zombie has finished
        let t0 = std::time::Instant::now();
        while alive_as(pid, "sleep", Path::new("/proc")) && t0.elapsed() < Duration::from_secs(3) {
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(!alive_as(pid, "sleep", Path::new("/proc")));
        c.wait().unwrap();
    }

    #[test]
    fn the_process_name_may_hold_spaces_and_brackets() {
        let d = temp("proc");
        std::fs::create_dir_all(d.join("77")).unwrap();
        std::fs::write(d.join("77/stat"), "77 (we ird) name) S 1 77 77 0 -1 0").unwrap();
        assert!(alive_as(77, "we ird) name", &d));
        std::fs::write(d.join("77/stat"), "77 (we ird) name) Z 1 77 77 0 -1 0").unwrap();
        assert!(!alive_as(77, "we ird) name", &d), "zombie");
        std::fs::write(d.join("77/stat"), "garbage").unwrap();
        assert!(!alive_as(77, "x", &d));
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn arguments_are_read_and_a_wrong_one_is_refused() {
        assert_eq!(parse_args(&s(&["area", "--audio", "--delay", "4"])).unwrap(), Opts { area: true, audio: true, delay: 4, ..Default::default() });
        let o = parse_args(&s(&["--output", "eDP-1", "--region", "0,0 10x10", "stop"])).unwrap();
        assert!(o.stop && o.output.as_deref() == Some("eDP-1") && o.region.as_deref() == Some("0,0 10x10"));
        assert!(parse_args(&s(&["--bogus"])).unwrap_err().contains("--bogus"));
        assert!(parse_args(&s(&["--output"])).is_err(), "a flag without its value");
        assert_eq!(parse_args(&s(&["--delay", "99999"])).unwrap().delay, crate::cfg::DELAY_MAX);
    }

    /// the recorder line without the video part (checked on its own): file, rate, sound, place
    fn rest(v: Vec<String>) -> Vec<String> {
        let mut out = vec![];
        let mut it = v.into_iter().peekable();
        while let Some(x) = it.next() {
            if matches!(x.as_str(), "-c" | "-x" | "-F" | "-p") {
                it.next();
            } else {
                out.push(x);
            }
        }
        out
    }

    #[test]
    fn the_recorder_gets_the_file_the_rate_the_sound_and_the_place() {
        let f = Path::new("/v/a.mp4");
        let none = Opts::default();
        let cfg = Cfg::default();
        assert_eq!(rest(recorder_args(f, &cfg, &none, None, None)), ["-y", "-f", "/v/a.mp4"]);
        let fps = Cfg { record_fps: 30, ..Default::default() };
        assert_eq!(rest(recorder_args(f, &fps, &none, None, None)), ["-y", "-f", "/v/a.mp4", "-r", "30"]);
        let mic = Opts { audio: true, ..Default::default() };
        assert_eq!(rest(recorder_args(f, &cfg, &mic, None, None)), ["-y", "-f", "/v/a.mp4", "-C", "aac", "--audio"]);
        let sys = Cfg { record_audio: "system".into(), ..Default::default() };
        assert_eq!(rest(recorder_args(f, &sys, &none, None, Some("out.monitor"))), ["-y", "-f", "/v/a.mp4", "-C", "aac", "--audio=out.monitor"]);
        assert_eq!(rest(recorder_args(f, &sys, &none, None, None)), ["-y", "-f", "/v/a.mp4", "-C", "aac", "--audio"], "no monitor found: the default source");
        let both = Opts { output: Some("DP-1".into()), ..Default::default() };
        assert_eq!(rest(recorder_args(f, &cfg, &both, None, None)), ["-y", "-f", "/v/a.mp4", "-o", "DP-1"]);
        assert_eq!(rest(recorder_args(f, &cfg, &both, Some("1,2 3x4"), None)), ["-y", "-f", "/v/a.mp4", "-g", "1,2 3x4"], "an area wins over a monitor");
    }

    #[test]
    fn the_video_is_h264_high_yuv420p_bt709_limited_range_with_even_sides() {
        let a = recorder_args(Path::new("/v/a.mp4"), &Cfg::default(), &Opts::default(), None, None).join(" ");
        for must in ["-c libx264", "-x yuv420p", "-p profile=high", "-p level=4.2", "-p colorspace=bt709", "-p color_primaries=bt709", "-p color_trc=bt709", "-p color_range=tv", "-p crf=21", "-p preset=veryfast"] {
            assert!(a.contains(must), "{must} in {a}");
        }
        assert!(VIDEO_FILTER.contains("out_color_matrix=bt709") && VIDEO_FILTER.contains("out_range=tv") && VIDEO_FILTER.contains("trunc(iw/2)*2") && VIDEO_FILTER.ends_with("format=yuv420p"));
        assert!(!a.contains("vp9") && !a.contains("yuv444"));
        let hi = Cfg { record_quality: "high".into(), ..Default::default() };
        assert!(recorder_args(Path::new("/v/a.mp4"), &hi, &Opts::default(), None, None).join(" ").contains("crf=16"));
        let small = Cfg { record_quality: "small".into(), ..Default::default() };
        assert!(recorder_args(Path::new("/v/a.mp4"), &small, &Opts::default(), None, None).join(" ").contains("crf=26"));
        let odd = Cfg { record_quality: "nonsense".into(), ..Default::default() };
        assert!(recorder_args(Path::new("/v/a.mp4"), &odd, &Opts::default(), None, None).join(" ").contains("crf=21"), "an unknown quality means normal");
    }

    #[test]
    fn videos_go_where_the_setting_says_or_into_videos() {
        assert!(out_dir(&Cfg::default()).ends_with("Videos"));
        assert_eq!(out_dir(&Cfg { record_dir: "/tmp/rec".into(), ..Default::default() }), PathBuf::from("/tmp/rec"));
        assert!(out_dir(&Cfg { record_dir: "  ".into(), ..Default::default() }).ends_with("Videos"));
    }

    #[test]
    fn start_writes_the_state_and_the_next_call_stops_cleanly() {
        let w = World::new("cycle", "sleep");
        assert_eq!(w.go(&["screen"]), 0);
        let (pid, file) = running_at(&w.state(), "sleep", Path::new("/proc")).expect("the state file points at a live recorder");
        assert!(file.starts_with(w.dir.join("videos").to_str().unwrap()) && file.ends_with(".mp4"), "{file}");
        assert!(w.dir.join("videos").is_dir(), "the video folder is made");
        assert!(w.last_said().starts_with("recording") || w.last_said().contains("запись идёт"), "the person is told it records: {}", w.last_said()); // i18n-ok
        // the indicator the bar draws reads exactly this file: pid space path
        assert_eq!(std::fs::read_to_string(w.state()).unwrap(), format!("{pid} {file}"));
        // the same call again is the stop
        assert_eq!(w.go(&["screen"]), 0);
        assert!(!alive_as(pid, "sleep", Path::new("/proc")), "the recorder got its SIGINT and finished");
        assert!(!w.state().exists(), "the state file is gone, so the indicator goes out");
        assert!(w.last_said().contains(&file) && (w.last_said().starts_with("recording saved") || w.last_said().contains("запись сохранена")), "{}", w.last_said()); // i18n-ok
        assert_eq!(w.spawned.borrow().len(), 1, "stopping does not start another recording");
    }

    #[test]
    fn stop_stops_and_a_second_stop_says_nothing_is_recording() {
        let w = World::new("stop", "sleep");
        assert_eq!(w.go(&[]), 0);
        assert_eq!(w.go(&["stop"]), 0);
        assert!(!w.state().exists());
        let n = w.said.borrow().len();
        assert_eq!(w.go(&["stop"]), 1, "nothing runs now");
        assert!(w.said.borrow().len() == n + 1 && (w.last_said().starts_with("no recording") || w.last_said().contains("запись не идёт")), "{}", w.last_said()); // i18n-ok
        assert_eq!(w.spawned.borrow().len(), 1, "`stop` never starts one");
    }

    #[test]
    fn a_stale_state_file_is_not_a_recording_and_is_cleaned() {
        let w = World::new("stale", "sleep");
        std::fs::write(w.state(), "999999999 /v/old.mp4").unwrap();
        assert_eq!(w.go(&["stop"]), 1);
        assert!(!w.state().exists(), "the dead file is removed, the bar's dot goes out");
    }

    #[test]
    fn a_live_program_with_the_old_pid_is_not_signalled() {
        let w = World::new("reuse", "sleep");
        let mut other = Command::new("sleep").arg("30").spawn().unwrap();
        std::fs::write(w.state(), format!("{} /v/old.mp4", other.id())).unwrap();
        // the recorder's name is wf-recorder: a `sleep` that got the number after a crash is somebody else's
        assert!(running_at(&w.state(), RECORDER, Path::new("/proc")).is_none());
        // SAFETY: signal 0 only checks that the process is still there
        assert_eq!(unsafe { libc::kill(other.id() as i32, 0) }, 0);
        other.kill().unwrap();
        other.wait().unwrap();
    }

    #[test]
    fn a_new_recording_replaces_the_stale_file() {
        let w = World::new("replace", "sleep");
        std::fs::write(w.state(), "999999999 /v/old.mp4").unwrap();
        assert_eq!(w.go(&[]), 0);
        let (_, file) = running_at(&w.state(), "sleep", Path::new("/proc")).unwrap();
        assert!(!file.contains("old.mp4"));
    }

    #[test]
    fn without_wf_recorder_the_person_is_told_what_to_install_and_nothing_starts() {
        let mut w = World::new("nowf", "sleep");
        w.have = false;
        assert_eq!(w.go(&[]), 1);
        assert!(w.spawned.borrow().is_empty() && !w.state().exists());
        assert!(w.last_said().contains("wf-recorder"), "{}", w.last_said());
        assert!(w.last_said().contains("dnf install"), "it says how to fix it: {}", w.last_said());
    }

    #[test]
    fn choosing_an_area_without_slurp_says_so_and_a_cancelled_choice_starts_nothing() {
        let mut w = World::new("noslurp", "sleep");
        w.slurp = Err(());
        assert_eq!(w.go(&["area"]), 1);
        assert!(w.spawned.borrow().is_empty());
        assert!(w.last_said().contains("slurp"), "{}", w.last_said());
        let mut c = World::new("cancel", "sleep");
        c.slurp = Ok(None);
        assert_eq!(c.go(&["area"]), 1);
        assert!(c.spawned.borrow().is_empty() && c.said.borrow().is_empty() && !c.state().exists(), "Esc is quiet");
    }

    #[test]
    fn an_area_from_slurp_or_from_the_overlay_goes_to_the_recorder() {
        let w = World::new("area", "sleep");
        assert_eq!(w.go(&["area"]), 0);
        let a = w.spawned.borrow()[0].clone();
        assert!(a.windows(2).any(|p| p == ["-g", "10,20 300x200"]), "{a:?}");
        let w2 = World::new("region", "sleep");
        assert_eq!(w2.go(&["area", "--region", "5,6 70x80"]), 0);
        let a = w2.spawned.borrow()[0].clone();
        assert!(a.windows(2).any(|p| p == ["-g", "5,6 70x80"]), "the overlay's area is used without asking slurp: {a:?}");
    }

    #[test]
    fn the_start_delay_is_waited_before_the_recorder_starts() {
        let w = World::new("delay", "sleep");
        assert_eq!(w.go(&["--delay", "3"]), 0);
        assert!(*w.waited.borrow() >= Duration::from_secs(3), "waited {:?}", w.waited.borrow());
    }

    #[test]
    fn a_recorder_that_dies_at_once_is_reported_and_leaves_no_state() {
        let w = World::new("dies", "true");
        assert_eq!(w.go(&[]), 1);
        assert!(!w.state().exists(), "no dot in the bar for a recording that never ran");
        assert!(w.last_said().contains("stopped at once") || w.last_said().contains("сразу"), "{}", w.last_said()); // i18n-ok
        assert!(!w.said.borrow().iter().any(|m| m.starts_with("recording|") || m.starts_with("запись идёт|")), "\"recording\" was never said"); // i18n-ok
    }

    #[test]
    fn a_video_folder_that_cannot_be_made_is_an_error_with_its_name() {
        let w = World::new("nodir", "sleep");
        std::fs::write(w.dir.join("videos"), b"a file where the folder should be").unwrap();
        assert_eq!(w.go(&[]), 1);
        assert!(w.spawned.borrow().is_empty());
        assert!(w.last_said().contains("videos"), "{}", w.last_said());
    }

    #[test]
    fn a_recorder_that_will_not_finish_is_not_called_saved_and_can_be_asked_again() {
        // a stand-in that ignores SIGINT
        let mut w = World::new("stuck", "sh");
        w.patience = Duration::from_millis(300);
        assert_eq!(w.go(&[]), 0);
        assert_eq!(w.go(&[]), 1, "it did not finish in the time given");
        assert!(w.state().exists(), "still recording: the file stays so the next call can finish it");
        let said = w.last_said();
        assert!(said.contains("did not stop") || said.contains("не остановилась"), "{said}"); // i18n-ok
        assert!(!said.contains("saved") && !said.contains("сохранена"), "{said}"); // i18n-ok
    }

    #[test]
    fn an_unknown_argument_is_refused_before_anything_happens() {
        let w = World::new("badarg", "sleep");
        assert_eq!(w.go(&["--nonsense"]), 2);
        assert!(w.spawned.borrow().is_empty() && w.said.borrow().is_empty() && !w.state().exists());
    }

    #[test]
    fn a_start_that_cannot_launch_the_program_says_why() {
        let w = World::new("nolaunch", "this-program-does-not-exist-neri");
        assert_eq!(w.go(&[]), 1);
        assert!(!w.state().exists());
        assert!(w.last_said().contains("No such file") || w.last_said().contains("not found") || w.last_said().contains("os error"), "{}", w.last_said());
    }
}
