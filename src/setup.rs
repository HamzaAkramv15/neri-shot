// Что ставит `neri-shot install`: файлы, вшитые в бинарь, и вопросы к человеку (neri_px::install).

use neri_px::install::Spec;

pub const SPEC: Spec = Spec {
    name: "neri-shot",
    version: env!("CARGO_PKG_VERSION"),
    about: ["скриншоты: разметка, текст и QR со снимка", "screenshots: markup, text and QR from a shot", "capturas: anotações, texto e QR"], // i18n-ok
    deps: "grim, wl-clipboard; optional: tesseract, zbar, wf-recorder (recording), slurp (area recording), neri-files or zenity",
    assets: &[],
    choices: &[],
};
