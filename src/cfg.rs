// Настройки neri-shot: ~/.config/neri/shot.json (вид — отдельно, style.json и style.shot.json).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use neri_px::paths;

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, rename_all = "camelCase")]
pub struct Cfg {
    /// папка снимков; пусто — «Изображения/Screenshots»
    pub dir: String,
    pub copy: bool,
    pub save: bool,
    pub loupe: bool,
    pub notify: bool,
    /// секунды таймера (кнопка ◷)
    pub delay: u32,
    /// space — готово по пробелу или enter; instant — как только отпустил мышь
    pub confirm: String,
    /// начало имени файла
    pub prefix: String,
    /// звук записи экрана: "off", "mic" или "system"
    pub record_audio: String,
    /// папка видео записи; пусто — «Видео»
    pub record_dir: String,
    /// кадров в секунду: 0 — как у экрана
    pub record_fps: u32,
    /// качество записи: "normal", "high" или "small"
    pub record_quality: String,
    /// после записи сразу сделать копию для мессенджеров (до 16 МБ)
    pub record_share: bool,
    /// the mouse pointer is part of the picture (Ctrl+P in the overlay)
    pub pointer: bool,
}

impl Default for Cfg {
    fn default() -> Cfg {
        Cfg { dir: String::new(), copy: true, save: true, loupe: true, notify: true, delay: 3, confirm: "space".into(), prefix: "neri".into(), record_audio: "off".into(), record_dir: String::new(), record_fps: 0, record_quality: "normal".into(), record_share: false, pointer: false }
    }
}

fn path() -> PathBuf {
    paths::config_dir().join("neri/shot.json")
}

impl Cfg {
    pub fn load() -> Cfg {
        let mut c: Cfg = std::fs::read_to_string(path()).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        c.renamed();
        c
    }

    /// приставка имени файла, оставшаяся от старого названия (yami), становится нынешней: снимки назывались «yami-…»
    fn renamed(&mut self) {
        if self.prefix == "yami" {
            self.prefix = Cfg::default().prefix;
        }
    }

    pub fn save(&self) {
        let _ = paths::write_atomic(&path(), &(serde_json::to_string_pretty(self).unwrap_or_default() + "\n"));
    }

    pub fn folder(&self) -> PathBuf {
        let d = self.dir.trim();
        if d.is_empty() {
            paths::pictures().join("Screenshots")
        } else {
            paths::expand(d)
        }
    }

    pub fn instant(&self) -> bool {
        self.confirm == "instant"
    }
}

/// the longest wait before a capture or a recording starts, in seconds (a typo like 99999 must not leave a program asleep for a day)
pub const DELAY_MAX: u32 = 600;

/// what `--delay` says: not a number or a negative one is "no delay", a huge one is the longest
pub fn parse_delay(arg: Option<&str>) -> u32 {
    arg.and_then(|d| d.trim().parse::<u32>().ok()).unwrap_or(0).min(DELAY_MAX)
}

/// the timer button of the overlay steps 3 -> 5 -> 10 -> 3 seconds; anything else (also 0) starts at 3
pub fn next_delay(cur: u32) -> u32 {
    match cur {
        3 => 5,
        5 => 10,
        _ => 3,
    }
}

/// the arguments of the process that takes the capture after the wait
pub fn delayed_args(mode: crate::snap::Mode, d: u32) -> Vec<String> {
    vec![mode.word().to_string(), "--delay".to_string(), d.min(DELAY_MAX).to_string()]
}

#[cfg(test)]
mod delay_tests {
    use super::*;
    use crate::snap::Mode;

    #[test]
    fn the_delay_argument_is_a_whole_number_of_seconds_within_limits() {
        assert_eq!(parse_delay(Some("5")), 5);
        assert_eq!(parse_delay(Some(" 7 ")), 7);
        for bad in ["", "abc", "-3", "2.5", "99999999999999"] {
            assert_eq!(parse_delay(Some(bad)), 0, "{bad}");
        }
        assert_eq!(parse_delay(Some("99999")), DELAY_MAX);
        assert_eq!(parse_delay(None), 0, "--delay with nothing after it is no delay");
    }

    #[test]
    fn the_timer_button_goes_round_3_5_10_and_a_zero_in_the_file_starts_at_3() {
        let seq: Vec<u32> = std::iter::successors(Some(3), |d| Some(next_delay(*d))).take(7).collect();
        assert_eq!(seq, [3, 5, 10, 3, 5, 10, 3]);
        assert_eq!(next_delay(0), 3);
        assert_eq!(next_delay(7), 3, "a value from a hand-edited file joins the cycle");
    }

    #[test]
    fn the_new_process_is_told_the_mode_and_the_wait_and_it_parses_back() {
        for (m, w) in [(Mode::Area, "area"), (Mode::Window, "window"), (Mode::Screen, "screen")] {
            let a = delayed_args(m, 5);
            assert_eq!(a, [w, "--delay", "5"]);
            assert_eq!(parse_delay(a.get(2).map(|s| s.as_str())), 5);
        }
        assert_eq!(delayed_args(Mode::Area, 100_000)[2], DELAY_MAX.to_string());
    }

    #[test]
    fn a_settings_file_with_missing_or_odd_keys_still_loads() {
        let c: Cfg = serde_json::from_str("{}").unwrap();
        assert_eq!((c.delay, c.copy, c.save, c.prefix.as_str()), (3, true, true, "neri"));
        let c: Cfg = serde_json::from_str(r#"{"delay": 10, "recordAudio": "system", "recordFps": 30, "unknown": 1}"#).unwrap();
        assert_eq!((c.delay, c.record_audio.as_str(), c.record_fps), (10, "system", 30));
        assert!(serde_json::from_str::<Cfg>(r#"{"delay": "soon"}"#).is_err(), "a wrong type is an error here; load() then falls back to the defaults");
        assert!(!c.instant());
        let i: Cfg = serde_json::from_str(r#"{"confirm": "instant"}"#).unwrap();
        assert!(i.instant());
    }

    #[test]
    fn the_screenshot_folder_is_the_setting_or_pictures_slash_screenshots() {
        let d = Cfg::default();
        assert!(d.folder().ends_with("Screenshots"));
        let mine = Cfg { dir: "/tmp/my shots".into(), ..Default::default() };
        assert_eq!(mine.folder(), std::path::PathBuf::from("/tmp/my shots"));
        let blank = Cfg { dir: "   ".into(), ..Default::default() };
        assert!(blank.folder().ends_with("Screenshots"), "blanks are no setting");
    }
}

#[cfg(test)]
mod rename_tests {
    use super::Cfg;

    #[test]
    fn the_old_name_prefix_becomes_the_current_one() {
        let mut c = Cfg { prefix: "yami".into(), ..Default::default() };
        c.renamed();
        assert_eq!(c.prefix, Cfg::default().prefix);
        let mut mine = Cfg { prefix: "shot".into(), ..Default::default() };
        mine.renamed();
        assert_eq!(mine.prefix, "shot", "a prefix the person chose stays");
    }
}
