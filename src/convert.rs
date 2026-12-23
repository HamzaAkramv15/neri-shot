// После записи: GIF из видео и обрезка начала и конца. Всё делает ffmpeg (если он стоит); здесь — только то, что можно проверить без него:
// разбор времени, имена файлов и командные строки. `neri-shot gif ФАЙЛ [С ДО]`, `neri-shot trim ФАЙЛ С ДО`.

use std::path::{Path, PathBuf};

/// «90», «1:30», «01:02:03.5», «1:30.25» -> секунды. Минуты и секунды меньше 60, когда есть старшая часть; пусто, минус, NaN — нет
pub fn parse_time(s: &str) -> Option<f64> {
    let s = s.trim();
    if s.is_empty() || s.starts_with('-') || s.starts_with('+') {
        return None;
    }
    let parts: Vec<&str> = s.split(':').collect();
    if parts.len() > 3 {
        return None;
    }
    let mut total = 0.0;
    for (i, p) in parts.iter().enumerate() {
        let last = i == parts.len() - 1;
        // только цифры; точка (доли секунды) — лишь в последней части
        let ok = !p.is_empty() && p.chars().all(|c| c.is_ascii_digit() || (last && c == '.')) && p.matches('.').count() <= 1 && *p != ".";
        if !ok {
            return None;
        }
        let v: f64 = p.parse().ok()?;
        if i > 0 && v >= 60.0 && !(i == 0) {
            // 1:75 — не время; но «90» одной частью — 90 секунд
            return None;
        }
        total = total * 60.0 + v;
    }
    total.is_finite().then_some(total)
}

/// секунды для ffmpeg: ЧЧ:ММ:СС.ммм
pub fn ffmpeg_time(t: f64) -> String {
    let ms = (t.max(0.0) * 1000.0).round() as u64;
    format!("{:02}:{:02}:{:02}.{:03}", ms / 3_600_000, ms / 60_000 % 60, ms / 1000 % 60, ms % 1000)
}

/// имя рядом с исходным: `rec.mp4` -> `rec-trim.mp4`; занято — `rec-trim-2.mp4`…
pub fn sibling(input: &Path, suffix: &str, ext: &str, taken: &dyn Fn(&Path) -> bool) -> PathBuf {
    let stem = input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "recording".into());
    for n in 1..1000 {
        let name = if n == 1 { format!("{stem}-{suffix}.{ext}") } else { format!("{stem}-{suffix}-{n}.{ext}") };
        let p = input.with_file_name(name);
        if !taken(&p) {
            return p;
        }
    }
    input.with_file_name(format!("{stem}-{suffix}-x.{ext}"))
}

/// начало и конец: `from` < `to`; хотя бы одно задано
fn range_args(from: Option<f64>, to: Option<f64>) -> Result<Vec<String>, String> {
    if from.is_none() && to.is_none() {
        return Err("no start and no end".into());
    }
    if let (Some(a), Some(b)) = (from, to) {
        if b <= a {
            return Err("the end must be after the start".into());
        }
    }
    let mut a = vec![];
    if let Some(f) = from {
        a.extend(["-ss".to_string(), ffmpeg_time(f)]);
    }
    if let Some(t) = to {
        a.extend(["-to".to_string(), ffmpeg_time(t)]);
    }
    Ok(a)
}

/// обрезка без перекодирования (`-c copy`): мгновенно и без потерь, но начало падает на ближайший ключевой кадр до указанного времени
pub fn trim_args(input: &Path, output: &Path, from: Option<f64>, to: Option<f64>) -> Result<Vec<String>, String> {
    let mut a: Vec<String> = ["-hide_banner", "-loglevel", "error", "-n"].iter().map(|s| s.to_string()).collect();
    a.extend(range_args(from, to)?);
    a.extend(["-i".to_string(), input.display().to_string(), "-c".into(), "copy".into(), "-avoid_negative_ts".into(), "make_zero".into(), output.display().to_string()]);
    Ok(a)
}

/// GIF: одна палитра на весь ролик, не шире `width` (меньший кадр остаётся как есть), `fps` кадров в секунду; весь ролик или его часть
pub fn gif_args(input: &Path, output: &Path, from: Option<f64>, to: Option<f64>, fps: u32, width: u32) -> Result<Vec<String>, String> {
    let mut a: Vec<String> = ["-hide_banner", "-loglevel", "error", "-n"].iter().map(|s| s.to_string()).collect();
    if from.is_some() || to.is_some() {
        a.extend(range_args(from, to)?);
    }
    let fps = fps.clamp(1, 30);
    let width = width.clamp(64, 3840);
    let vf = format!("fps={fps},scale='min({width},iw)':-2:flags=lanczos,split[a][b];[a]palettegen[p];[b][p]paletteuse");
    a.extend(["-i".to_string(), input.display().to_string(), "-vf".into(), vf, "-loop".into(), "0".into(), output.display().to_string()]);
    Ok(a)
}

/// предел размера видео в WhatsApp и многих мессенджерах, МБ; целимся ниже, чтобы остался запас на контейнер и разброс кодека
pub const SHARE_LIMIT_MB: f64 = 16.0;
const SHARE_TARGET_MB: f64 = 14.5;
const SHARE_AUDIO_KBPS: u32 = 96;

/// moov в начало файла без перекодирования
pub fn faststart_args(input: &Path, output: &Path) -> Vec<String> {
    ["-hide_banner", "-loglevel", "error", "-y", "-i", &input.display().to_string(), "-map", "0", "-c", "copy", "-movflags", "+faststart", &output.display().to_string()].iter().map(|s| s.to_string()).collect()
}

/// видеобитрейт (кбит/с) для файла длиной `secs` секунд, чтобы всё вместе вошло в SHARE_TARGET_MB; None — не влезет и на минимуме
pub fn share_video_kbps(secs: f64, audio: bool) -> Option<u32> {
    if secs <= 0.0 || !secs.is_finite() {
        return None;
    }
    let total = SHARE_TARGET_MB * 8.0 * 1024.0 * 1024.0 / 1000.0 / secs; // кбит/с на всё
    let v = total - if audio { SHARE_AUDIO_KBPS as f64 } else { 0.0 };
    (v >= 100.0).then(|| v.min(6000.0) as u32)
}

/// высота кадра не больше той, что этот битрейт ещё выдерживает
fn share_max_height(kbps: u32) -> u32 {
    match kbps {
        0..=250 => 360,
        251..=600 => 480,
        601..=1500 => 720,
        _ => 1080,
    }
}

/// две прохода x264 под битрейт: те же H.264 High / yuv420p / bt709, что и у записи. Первый — анализ, второй — файл
pub fn share_passes(input: &Path, output: &Path, kbps: u32, audio: bool, log: &Path) -> [Vec<String>; 2] {
    let h = share_max_height(kbps);
    let vf = format!("scale=-2:'min({h},ih)':flags=lanczos:out_color_matrix=bt709:out_range=tv,format=yuv420p");
    let mut common: Vec<String> = ["-hide_banner", "-loglevel", "error", "-y", "-i"].iter().map(|s| s.to_string()).collect();
    common.push(input.display().to_string());
    for s in ["-vf", &vf, "-c:v", "libx264", "-preset", "medium", "-profile:v", "high", "-level", "4.2", "-b:v", &format!("{kbps}k"), "-maxrate", &format!("{}k", kbps * 3 / 2), "-bufsize", &format!("{}k", kbps * 2), "-colorspace", "bt709", "-color_primaries", "bt709", "-color_trc", "bt709", "-color_range", "tv", "-pix_fmt", "yuv420p", "-passlogfile", &log.display().to_string()] {
        common.push(s.to_string());
    }
    let mut p1 = common.clone();
    p1.extend(["-pass", "1", "-an", "-f", "null", "/dev/null"].iter().map(|s| s.to_string()));
    let mut p2 = common;
    p2.extend(["-pass", "2"].iter().map(|s| s.to_string()));
    if audio {
        p2.extend(["-c:a", "aac", "-b:a", &format!("{SHARE_AUDIO_KBPS}k"), "-ac", "2"].iter().map(|s| s.to_string()));
    } else {
        p2.push("-an".into());
    }
    p2.extend(["-movflags", "+faststart", &output.display().to_string()].iter().map(|s| s.to_string()));
    [p1, p2]
}

fn probe(input: &Path, entries: &str, stream: &str) -> Option<String> {
    let o = std::process::Command::new("ffprobe").args(["-v", "error", "-select_streams", stream, "-show_entries", entries, "-of", "default=nw=1:nk=1"]).arg(input).stdin(std::process::Stdio::null()).output().ok()?;
    let s = String::from_utf8_lossy(&o.stdout).lines().next()?.trim().to_string();
    (o.status.success() && !s.is_empty()).then_some(s)
}

/// длительность: у записей с переменной частотой кадров её даёт контейнер
fn duration(input: &Path) -> Option<f64> {
    let o = std::process::Command::new("ffprobe").args(["-v", "error", "-show_entries", "format=duration", "-of", "default=nw=1:nk=1"]).arg(input).stdin(std::process::Stdio::null()).output().ok()?;
    String::from_utf8_lossy(&o.stdout).trim().parse().ok()
}

/// moov в начало на месте: во временный файл рядом, затем переименование; при ошибке исходный файл не тронут
pub fn make_faststart(input: &Path) -> Result<(), String> {
    let tmp = input.with_file_name(format!(".{}.tmp.mp4", input.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()));
    let r = run_ffmpeg(&faststart_args(input, &tmp)).and_then(|_| std::fs::rename(&tmp, input).map_err(|e| e.to_string()));
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// копия для мессенджера: ≤ SHARE_LIMIT_MB, H.264/AAC mp4; (путь, размер в МБ). Не влезает на минимальном битрейте — честная ошибка
pub fn make_share(input: &Path) -> Result<(PathBuf, f64), String> {
    if !available() || neri_px::paths::find_exe("ffprobe").is_none() {
        return Err(crate::tf!("нужны ffmpeg и ffprobe", "ffmpeg and ffprobe are needed", "ffmpeg e ffprobe são necessários"));
    }
    let secs = duration(input).ok_or_else(|| crate::tf!("не удалось узнать длительность", "cannot read the duration", "não foi possível ler a duração"))?;
    let audio = probe(input, "stream=codec_type", "a").is_some();
    let kbps = share_video_kbps(secs, audio).ok_or_else(|| crate::tf!("запись слишком длинная для 16 МБ", "the recording is too long for 16 MB", "a gravação é longa demais para 16 MB"))?;
    let out = sibling(input, "share", "mp4", &|p| p.exists());
    let log = std::env::temp_dir().join(format!("neri-share-{}", std::process::id()));
    let passes = share_passes(input, &out, kbps, audio, &log);
    let r = passes.iter().try_for_each(|a| run_ffmpeg(a));
    for ext in ["-0.log", "-0.log.mbtree"] {
        let _ = std::fs::remove_file(format!("{}{ext}", log.display()));
    }
    if let Err(e) = r {
        let _ = std::fs::remove_file(&out);
        return Err(e);
    }
    let mb = std::fs::metadata(&out).map(|m| m.len() as f64 / 1024.0 / 1024.0).map_err(|e| e.to_string())?;
    if mb > SHARE_LIMIT_MB {
        let _ = std::fs::remove_file(&out);
        return Err(format!("{mb:.1} MB > {SHARE_LIMIT_MB} MB"));
    }
    Ok((out, mb))
}

/// ffmpeg есть?
pub fn available() -> bool {
    neri_px::paths::find_exe("ffmpeg").is_some()
}

fn run_ffmpeg(args: &[String]) -> Result<(), String> {
    let o = std::process::Command::new("ffmpeg").args(args).stdin(std::process::Stdio::null()).output().map_err(|e| e.to_string())?;
    if o.status.success() {
        return Ok(());
    }
    // последняя строка ошибки ffmpeg — то, что надо показать
    let err = String::from_utf8_lossy(&o.stderr);
    Err(err.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("ffmpeg failed").trim().to_string())
}

fn say(summary: &str, body: &str) {
    crate::notify::send(summary, body, None, &[], 0);
}

fn need_ffmpeg() {
    say(&crate::tf!("нужен ffmpeg", "ffmpeg is needed", "o ffmpeg é necessário"), &crate::tf!("для GIF и обрезки нужна программа ffmpeg (sudo dnf install ffmpeg)", "GIFs and trimming need ffmpeg (sudo dnf install ffmpeg)", "GIFs e cortes precisam do ffmpeg (sudo dnf install ffmpeg)"));
}

/// GIF из файла (или его части); путь результата
pub fn make_gif(input: &Path, from: Option<f64>, to: Option<f64>) -> Result<PathBuf, String> {
    let out = sibling(input, "gif", "gif", &|p| p.exists());
    let args = gif_args(input, &out, from, to, 12, 720)?;
    run_ffmpeg(&args).map(|_| out)
}

pub fn make_trim(input: &Path, from: Option<f64>, to: Option<f64>) -> Result<PathBuf, String> {
    let ext = input.extension().map(|e| e.to_string_lossy().into_owned()).unwrap_or_else(|| "mp4".into());
    let out = sibling(input, "trim", &ext, &|p| p.exists());
    let args = trim_args(input, &out, from, to)?;
    run_ffmpeg(&args).map(|_| out)
}

/// `neri-shot share ФАЙЛ`
pub fn share_cli(args: &[String]) -> i32 {
    let Some(file) = args.first().map(PathBuf::from) else {
        eprintln!("neri-shot share: a file is needed");
        return 2;
    };
    if !file.is_file() {
        say(&crate::tf!("файла нет", "no such file", "arquivo não encontrado"), &file.display().to_string());
        return 1;
    }
    match make_share(&file) {
        Ok((p, mb)) => {
            println!("{} ({mb:.1} MB)", p.display());
            say(&crate::tf!("копия для мессенджера готова", "share copy ready", "cópia para compartilhar pronta"), &format!("{} ({mb:.1} MB)", p.display()));
            0
        }
        Err(e) => {
            say(&crate::tf!("копия не получилась", "the share copy failed", "a cópia falhou"), &e);
            1
        }
    }
}

/// `-` или пусто — «не задано»
fn time_arg(s: Option<&String>) -> Result<Option<f64>, String> {
    match s.map(|s| s.as_str()) {
        None | Some("") | Some("-") => Ok(None),
        Some(t) => parse_time(t).map(Some).ok_or_else(|| format!("not a time: {t} (use seconds, m:ss or h:mm:ss)")),
    }
}

/// `neri-shot gif|trim ФАЙЛ [С ДО]`
pub fn cli(kind: &str, args: &[String]) -> i32 {
    let Some(file) = args.first().map(PathBuf::from) else {
        eprintln!("neri-shot {kind}: a file is needed");
        return 2;
    };
    let (from, to) = match (time_arg(args.get(1)), time_arg(args.get(2))) {
        (Ok(a), Ok(b)) => (a, b),
        (Err(e), _) | (_, Err(e)) => {
            eprintln!("neri-shot {kind}: {e}");
            return 2;
        }
    };
    if !file.is_file() {
        say(&crate::tf!("файла нет", "no such file", "arquivo não encontrado"), &file.display().to_string());
        return 1;
    }
    if !available() {
        need_ffmpeg();
        return 1;
    }
    let r = if kind == "gif" { make_gif(&file, from, to) } else { make_trim(&file, from, to) };
    match r {
        Ok(p) => {
            say(&if kind == "gif" { crate::tf!("GIF готов", "GIF ready", "GIF pronto") } else { crate::tf!("запись обрезана", "recording trimmed", "gravação cortada") }, &p.display().to_string());
            0
        }
        Err(e) => {
            say(&if kind == "gif" { crate::tf!("GIF не получился", "the GIF failed", "o GIF falhou") } else { crate::tf!("обрезка не удалась", "trimming failed", "o corte falhou") }, &e);
            1
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn share_bitrate_fits_the_limit_and_refuses_what_cannot_fit() {
        // 60 s with sound: (14.5 MB * 8 / 60 s) - 96 kbit/s, never above 6000
        let k = share_video_kbps(60.0, true).unwrap();
        assert!((1800..2000).contains(&k), "{k}");
        assert_eq!(share_video_kbps(5.0, false), Some(6000), "a short clip is capped");
        // whatever the bitrate: size = (video + audio) * seconds stays under 16 MB
        for secs in [10.0, 60.0, 300.0, 900.0] {
            if let Some(k) = share_video_kbps(secs, true) {
                let mb = (k + SHARE_AUDIO_KBPS) as f64 * 1000.0 * secs / 8.0 / 1024.0 / 1024.0;
                assert!(mb <= SHARE_LIMIT_MB, "{secs}: {mb}");
            }
        }
        assert_eq!(share_video_kbps(3600.0, true), None, "an hour does not fit in 16 MB");
        assert_eq!(share_video_kbps(0.0, true), None);
        assert_eq!(share_video_kbps(f64::NAN, true), None);
    }

    #[test]
    fn share_passes_keep_the_phone_safe_format() {
        let [p1, p2] = share_passes(Path::new("/v/a.mp4"), Path::new("/v/a-share.mp4"), 1000, true, Path::new("/tmp/log"));
        let (a, b) = (p1.join(" "), p2.join(" "));
        for s in [&a, &b] {
            assert!(s.contains("-c:v libx264") && s.contains("-profile:v high") && s.contains("-pix_fmt yuv420p") && s.contains("-colorspace bt709") && s.contains("-color_range tv") && s.contains("-b:v 1000k"));
            assert!(s.contains("min(720,ih)"), "{s}");
        }
        assert!(a.contains("-pass 1") && a.contains("-an") && a.ends_with("/dev/null"));
        assert!(b.contains("-pass 2") && b.contains("-c:a aac") && b.contains("+faststart") && b.ends_with("/v/a-share.mp4"));
        let [_, silent] = share_passes(Path::new("/v/a.mp4"), Path::new("/v/o.mp4"), 200, false, Path::new("/tmp/log"));
        let s = silent.join(" ");
        assert!(s.contains("-an") && !s.contains("aac") && s.contains("min(360,ih)"));
    }

    #[test]
    fn faststart_copies_the_streams_and_moves_the_index() {
        let a = faststart_args(Path::new("/v/a.mp4"), Path::new("/v/.a.tmp.mp4")).join(" ");
        assert!(a.contains("-c copy") && a.contains("-movflags +faststart") && a.contains("-map 0"));
    }

    use super::*;

    #[test]
    fn times_are_seconds_minutes_or_hours() {
        for (s, want) in [("90", 90.0), ("0", 0.0), ("1:30", 90.0), ("01:02:03", 3723.0), ("1:30.25", 90.25), ("2.5", 2.5), (" 7 ", 7.0), ("0:00:00.5", 0.5), ("100", 100.0), ("1:00:00", 3600.0)] {
            assert_eq!(parse_time(s), Some(want), "{s}");
        }
        for bad in ["", " ", "-5", "+5", "abc", "1:75", "1:2:3:4", "1::2", ":30", "1:", ".", "1.2.3", "1:30.5.5", "1e3", "NaN", "inf", "1,5", "0x10"] {
            assert_eq!(parse_time(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn ffmpeg_gets_hours_minutes_seconds_and_milliseconds() {
        assert_eq!(ffmpeg_time(0.0), "00:00:00.000");
        assert_eq!(ffmpeg_time(3723.5), "01:02:03.500");
        assert_eq!(ffmpeg_time(59.9996), "00:01:00.000", "rounding carries");
        assert_eq!(ffmpeg_time(-4.0), "00:00:00.000");
        assert_eq!(parse_time(&ffmpeg_time(125.25)), Some(125.25), "what we print we can read");
    }

    #[test]
    fn a_result_never_takes_a_name_that_exists() {
        let input = Path::new("/v/rec 1.mp4");
        assert_eq!(sibling(input, "trim", "mp4", &|_| false), PathBuf::from("/v/rec 1-trim.mp4"));
        let taken = |p: &Path| matches!(p.file_name().and_then(|n| n.to_str()), Some("rec 1-trim.mp4" | "rec 1-trim-2.mp4"));
        assert_eq!(sibling(input, "trim", "mp4", &taken), PathBuf::from("/v/rec 1-trim-3.mp4"));
        assert_eq!(sibling(Path::new("/v/a.mkv"), "gif", "gif", &|_| false), PathBuf::from("/v/a-gif.gif"));
    }

    #[test]
    fn trim_copies_the_streams_between_the_two_times_and_never_overwrites() {
        let a = trim_args(Path::new("/v/in.mp4"), Path::new("/v/in-trim.mp4"), Some(3.0), Some(10.5)).unwrap();
        assert_eq!(a, ["-hide_banner", "-loglevel", "error", "-n", "-ss", "00:00:03.000", "-to", "00:00:10.500", "-i", "/v/in.mp4", "-c", "copy", "-avoid_negative_ts", "make_zero", "/v/in-trim.mp4"]);
        let only_start = trim_args(Path::new("a.mp4"), Path::new("b.mp4"), Some(5.0), None).unwrap();
        assert!(only_start.contains(&"-ss".to_string()) && !only_start.contains(&"-to".to_string()));
        let only_end = trim_args(Path::new("a.mp4"), Path::new("b.mp4"), None, Some(5.0)).unwrap();
        assert!(!only_end.contains(&"-ss".to_string()) && only_end.contains(&"-to".to_string()));
        assert!(a.contains(&"-n".to_string()), "-n: ffmpeg refuses to overwrite");
        // both options come before -i, so ffmpeg seeks instead of reading the whole file
        let i = a.iter().position(|x| x == "-i").unwrap();
        assert!(a.iter().position(|x| x == "-ss").unwrap() < i && a.iter().position(|x| x == "-to").unwrap() < i);
    }

    #[test]
    fn a_trim_with_a_backwards_or_empty_range_is_refused_before_ffmpeg_runs() {
        let p = Path::new("a.mp4");
        assert!(trim_args(p, p, Some(10.0), Some(10.0)).is_err());
        assert!(trim_args(p, p, Some(10.0), Some(2.0)).is_err());
        assert!(trim_args(p, p, None, None).is_err());
        assert!(gif_args(p, p, Some(4.0), Some(1.0), 12, 720).is_err());
    }

    #[test]
    fn a_gif_uses_one_palette_a_frame_rate_and_a_width_limit() {
        let a = gif_args(Path::new("/v/in.mp4"), Path::new("/v/in-gif.gif"), None, None, 12, 720).unwrap();
        assert!(!a.contains(&"-ss".to_string()), "the whole video when no times are given");
        let vf = &a[a.iter().position(|x| x == "-vf").unwrap() + 1];
        assert!(vf.starts_with("fps=12,") && vf.contains("min(720,iw)") && vf.contains("palettegen") && vf.contains("paletteuse"), "{vf}");
        assert_eq!(a.last().unwrap(), "/v/in-gif.gif");
        assert!(a.windows(2).any(|w| w == ["-loop", "0"]), "it loops");
        let part = gif_args(Path::new("a.mp4"), Path::new("a.gif"), Some(1.0), Some(3.0), 15, 480).unwrap();
        assert!(part.windows(2).any(|w| w == ["-ss", "00:00:01.000"]) && part.windows(2).any(|w| w == ["-to", "00:00:03.000"]));
        // silly numbers are held to sane ones
        let wild = gif_args(Path::new("a.mp4"), Path::new("a.gif"), None, None, 0, 99999).unwrap();
        let vf = &wild[wild.iter().position(|x| x == "-vf").unwrap() + 1];
        assert!(vf.starts_with("fps=1,") && vf.contains("min(3840,iw)"), "{vf}");
    }

    #[test]
    fn the_time_fields_of_the_command_line_are_checked() {
        let s = |x: &str| Some(x.to_string());
        assert_eq!(time_arg(None), Ok(None));
        assert_eq!(time_arg(s("-").as_ref()), Ok(None), "a dash is \"not set\"");
        assert_eq!(time_arg(s("1:05").as_ref()), Ok(Some(65.0)));
        assert!(time_arg(s("soon").as_ref()).unwrap_err().contains("soon"));
        assert_eq!(cli("trim", &[]), 2);
        assert_eq!(cli("trim", &["x.mp4".into(), "later".into()]), 2);
    }

    /// the real ffmpeg, when it is there: a 3 second test clip is trimmed and turned into a GIF
    #[test]
    fn with_ffmpeg_a_clip_is_trimmed_and_becomes_a_gif() {
        if !available() {
            eprintln!("no ffmpeg: the end-to-end conversion test is skipped");
            return;
        }
        let d = std::env::temp_dir().join(format!("neri-shot-conv-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let clip = d.join("clip.mp4");
        let made = std::process::Command::new("ffmpeg").args(["-hide_banner", "-loglevel", "error", "-f", "lavfi", "-i", "testsrc=size=320x240:rate=10:duration=3", "-g", "5", "-pix_fmt", "yuv420p"]).arg(&clip).status().map(|s| s.success()).unwrap_or(false);
        if !made {
            eprintln!("this ffmpeg cannot make the test clip: skipped");
            return;
        }
        let t = make_trim(&clip, Some(1.0), Some(2.0)).expect("trims");
        assert_eq!(t, d.join("clip-trim.mp4"));
        assert!(std::fs::metadata(&t).unwrap().len() > 0);
        let t2 = make_trim(&clip, Some(1.0), Some(2.0)).unwrap();
        assert_eq!(t2, d.join("clip-trim-2.mp4"), "a second trim does not overwrite the first");
        let g = make_gif(&clip, None, None).expect("makes a gif");
        let head = std::fs::read(&g).unwrap();
        assert!(head.starts_with(b"GIF8"), "it is a GIF file");
        assert!(make_trim(&d.join("missing.mp4"), Some(0.0), Some(1.0)).is_err(), "a missing input is an error with a reason");
        let _ = std::fs::remove_dir_all(&d);
    }
}
