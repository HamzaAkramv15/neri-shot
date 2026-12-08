// Настройки nemo-shot: ~/.config/nemo/shot.json (вид — отдельно, style.json и style.shot.json).

use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use nemo_px::paths;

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
}

impl Default for Cfg {
    fn default() -> Cfg {
        Cfg { dir: String::new(), copy: true, save: true, loupe: true, notify: true, delay: 3, confirm: "space".into(), prefix: "nemo".into(), record_audio: "off".into(), record_dir: String::new(), record_fps: 0 }
    }
}

fn path() -> PathBuf {
    paths::config_dir().join("nemo/shot.json")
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
