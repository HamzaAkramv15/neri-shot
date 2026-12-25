// The keyboard of the overlay as one table: every action of the screenshot tool can be done without the mouse.
// The map is a pure function (a key press and what the overlay is doing now -> a command), so it is tested
// without Wayland; snap.rs only carries the commands out. Letters go by the physical key (evdev code), so they
// work in any keyboard layout, Russian included.
//
// No clash with the shell's binds: the compositor's own binds (Mod+…, Alt+Tab, Alt+F4, Alt+`, Print,
// Ctrl+Print, Ctrl+Alt+Delete) all need Super, Alt or the Print key, and this map answers to none of them:
// a press with Alt or Super held is never ours (tests below walk every key).

use crate::snap::{Mode, Tool};

/// the keys the map names (the rest are looked up by their evdev code)
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sym {
    Escape,
    Enter,
    Space,
    Tab,
    Left,
    Right,
    Up,
    Down,
    PageUp,
    PageDown,
    Delete,
    Backspace,
    F1,
    Question,
    Other,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Press {
    pub sym: Sym,
    /// evdev code: the physical key, whatever the layout
    pub code: u32,
    pub ctrl: bool,
    pub shift: bool,
    pub alt: bool,
    pub logo: bool,
}

/// what the overlay is doing when the key comes
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Ctx {
    /// a region is selected (the annotation editor is open)
    pub sel: bool,
    pub mode: Mode,
    pub help: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cmd {
    None,
    /// Esc: close the cheat sheet, clear the marks, drop the selection, then leave
    Cancel,
    /// Enter: done (copy and save as set), also with nothing selected
    Confirm,
    /// Space: set the first corner, then the second (area); pick the window or screen under the pointer
    Begin,
    SelectAll,
    Mode(Mode),
    CycleMode(i32),
    /// arrows: nudge the selection; without one move the pointer; (dx, dy) in px
    Move(i32, i32),
    /// ctrl+arrows: grow or shrink the selection from its bottom right corner
    Grow(i32, i32),
    /// Page Up / Page Down (and the arrows in window mode with nothing selected): the previous or next window
    Window(i32),
    Tool(Tool),
    Colour(i32),
    Size(i32),
    Undo,
    Redo,
    Copy,
    Save,
    SaveAs,
    OpenFolder,
    /// E: open the annotation editor on the region (pen)
    Edit,
    Delay,
    Record,
    Ocr,
    Qr,
    Annotations,
    Pointer,
    Help,
}

// evdev codes of the physical keys used below
const K_1: u32 = 2;
const K_MINUS: u32 = 12;
const K_EQUAL: u32 = 13;
const K_BRACKET_L: u32 = 26;
const K_BRACKET_R: u32 = 27;
const K_SLASH: u32 = 53;
const K_Q: u32 = 16;
const K_W: u32 = 17;
const K_E: u32 = 18;
const K_R: u32 = 19;
const K_T: u32 = 20;
const K_Y: u32 = 21;
const K_I: u32 = 23;
const K_O: u32 = 24;
const K_P: u32 = 25;
const K_A: u32 = 30;
const K_S: u32 = 31;
const K_F: u32 = 33;
const K_H: u32 = 35;
const K_C: u32 = 46;
const K_V: u32 = 47;
const K_X: u32 = 45;
const K_Z: u32 = 44;
const K_N: u32 = 49;
const K_M: u32 = 50;

/// the tools by letter, in the order of the toolbar (and the digits 1…8)
pub const TOOL_KEYS: [(u32, Tool, char); 8] = [(K_V, Tool::Select, 'V'), (K_P, Tool::Pen, 'P'), (K_R, Tool::Rect, 'R'), (K_A, Tool::Arrow, 'A'), (K_M, Tool::Marker, 'M'), (K_X, Tool::Mosaic, 'X'), (K_N, Tool::Count, 'N'), (K_I, Tool::Pick, 'I')];

/// a key event of the seat as the map reads it
pub fn press(e: &smithay_client_toolkit::seat::keyboard::KeyEvent, m: &smithay_client_toolkit::seat::keyboard::Modifiers) -> Press {
    use smithay_client_toolkit::seat::keyboard::Keysym;
    let sym = match e.keysym {
        Keysym::Escape => Sym::Escape,
        Keysym::Return | Keysym::KP_Enter => Sym::Enter,
        Keysym::space => Sym::Space,
        Keysym::Tab | Keysym::ISO_Left_Tab => Sym::Tab,
        Keysym::Left => Sym::Left,
        Keysym::Right => Sym::Right,
        Keysym::Up => Sym::Up,
        Keysym::Down => Sym::Down,
        Keysym::Page_Up => Sym::PageUp,
        Keysym::Page_Down => Sym::PageDown,
        Keysym::Delete => Sym::Delete,
        Keysym::BackSpace => Sym::Backspace,
        Keysym::F1 => Sym::F1,
        Keysym::question => Sym::Question,
        _ => Sym::Other,
    };
    // ISO_Left_Tab is what Shift+Tab sends
    let shift = m.shift || e.keysym == Keysym::ISO_Left_Tab;
    Press { sym, code: e.raw_code, ctrl: m.ctrl, shift, alt: m.alt, logo: m.logo }
}

pub fn map(p: &Press, c: &Ctx) -> Cmd {
    // Alt and Super belong to the compositor (Alt+Tab, Mod+…): never ours
    if p.alt || p.logo {
        return Cmd::None;
    }
    if c.help {
        // the cheat sheet takes one key to close; the key is spent on that
        return Cmd::Help;
    }
    let step = if p.shift { 10 } else { 1 };
    match p.sym {
        Sym::Escape => return Cmd::Cancel,
        Sym::Enter => return Cmd::Confirm,
        Sym::Space => return Cmd::Begin,
        Sym::F1 | Sym::Question => return Cmd::Help,
        Sym::Tab => return Cmd::CycleMode(if p.shift { -1 } else { 1 }),
        Sym::PageUp => return Cmd::Window(-1),
        Sym::PageDown => return Cmd::Window(1),
        Sym::Delete | Sym::Backspace => return if c.sel { Cmd::Undo } else { Cmd::None },
        Sym::Left | Sym::Right | Sym::Up | Sym::Down => {
            let (dx, dy) = match p.sym {
                Sym::Left => (-1, 0),
                Sym::Right => (1, 0),
                Sym::Up => (0, -1),
                _ => (0, 1),
            };
            if p.ctrl {
                return if c.sel { Cmd::Grow(dx * step, dy * step) } else { Cmd::None };
            }
            if !c.sel && c.mode == Mode::Window {
                return Cmd::Window(dx + dy);
            }
            return Cmd::Move(dx * step, dy * step);
        }
        Sym::Other => {}
    }
    if p.code == K_SLASH && p.shift {
        return Cmd::Help;
    }
    if p.ctrl {
        return match p.code {
            K_Z => {
                if p.shift {
                    Cmd::Redo
                } else {
                    Cmd::Undo
                }
            }
            K_Y => Cmd::Redo,
            K_C => Cmd::Copy,
            K_S => {
                if p.shift {
                    Cmd::SaveAs
                } else {
                    Cmd::Save
                }
            }
            K_O => Cmd::OpenFolder,
            K_R => Cmd::Record,
            K_T => Cmd::Ocr,
            K_Q => Cmd::Qr,
            K_P => Cmd::Pointer,
            K_A => Cmd::SelectAll,
            _ => Cmd::None,
        };
    }
    // a bare letter or digit: nothing with Shift held (Shift+letter stays free for the layout's capitals)
    if p.shift {
        return Cmd::None;
    }
    match p.code {
        K_1..=9 => {
            let i = (p.code - K_1) as usize;
            return TOOL_KEYS.get(i).map_or(Cmd::None, |t| Cmd::Tool(t.1));
        }
        K_BRACKET_L => return Cmd::Colour(-1),
        K_BRACKET_R => return Cmd::Colour(1),
        K_MINUS => return Cmd::Size(-1),
        K_EQUAL => return Cmd::Size(1),
        K_O => return Cmd::OpenFolder,
        K_T => return Cmd::Delay,
        K_H => return Cmd::Annotations,
        K_E => return Cmd::Edit,
        _ => {}
    }
    if c.sel {
        // the annotation editor: a letter is a tool
        TOOL_KEYS.iter().find(|t| t.0 == p.code).map_or(Cmd::None, |t| Cmd::Tool(t.1))
    } else {
        match p.code {
            K_A => Cmd::Mode(Mode::Area),
            K_W => Cmd::Mode(Mode::Window),
            K_S | K_F => Cmd::Mode(Mode::Screen),
            K_R => Cmd::Record,
            _ => Cmd::None,
        }
    }
}

/// the one-line hint under the mode bar (nothing selected) or above the editor (a region)
pub fn hint(sel: bool, mode: Mode, anchored: bool) -> String {
    if sel {
        return crate::tf!("стрелки — сдвиг · ctrl+стрелки — размер · enter — готово · e — рисовать · ? — клавиши", "arrows move · ctrl+arrows resize · enter done · e draw · ? keys", "setas movem · ctrl+setas redimensionam · enter conclui · e desenha · ? teclas");
    }
    if anchored {
        return crate::tf!("стрелки — второй угол (shift — по 10) · пробел — закрепить · esc — отмена", "arrows set the second corner (shift: 10) · space fixes it · esc cancels", "setas ajustam o segundo canto (shift: 10) · espaço fixa · esc cancela");
    }
    match mode {
        Mode::Area => crate::tf!("тяни или пробел — угол · a w s — режим · r — запись · t — таймер · ? — клавиши", "drag or space for a corner · a w s mode · r record · t timer · ? keys", "arraste ou espaço: canto · a w s modo · r grava · t temporizador · ? teclas"),
        Mode::Window => crate::tf!("щёлкни по окну · page up/down — окно · enter — готово · ? — клавиши", "click a window · page up/down picks one · enter done · ? keys", "clique numa janela · page up/down escolhe · enter conclui · ? teclas"),
        Mode::Screen | Mode::Pick => crate::tf!("щёлкни или enter — весь монитор · a w s — режим · ? — клавиши", "click or enter for the whole monitor · a w s mode · ? keys", "clique ou enter: o monitor inteiro · a w s modo · ? teclas"),
    }
}

/// the cheat sheet: sections of (keys, what)
pub fn sheet() -> Vec<(String, Vec<(&'static str, String)>)> {
    vec![
        (
            crate::tf!("Что снимать", "What to capture", "O que capturar"),
            vec![
                ("A  W  S", crate::tf!("область · окно · экран", "area · window · screen", "área · janela · tela")),
                ("Tab  Shift+Tab", crate::tf!("режим вперёд · назад", "next · previous mode", "modo seguinte · anterior")),
                ("Space", crate::tf!("угол области · выбрать под курсором", "set a corner · pick under the pointer", "canto · escolher sob o ponteiro")),
                ("PgUp  PgDn", crate::tf!("предыдущее · следующее окно", "previous · next window", "janela anterior · seguinte")),
                ("Ctrl+A", crate::tf!("весь монитор", "the whole monitor", "o monitor inteiro")),
                ("R  Ctrl+R", crate::tf!("запись экрана", "record the screen", "gravar a tela")),
                ("T", crate::tf!("таймер 3 · 5 · 10 с", "timer 3 · 5 · 10 s", "temporizador 3 · 5 · 10 s")),
                ("Ctrl+P", crate::tf!("курсор мыши на снимке", "the mouse pointer in the shot", "o ponteiro do mouse na captura")),
            ],
        ),
        (
            crate::tf!("Выделение", "The selection", "A seleção"),
            vec![
                ("←  →  ↑  ↓", crate::tf!("сдвиг на 1 px (без выделения — точка)", "move by 1 px (with none: the point)", "mover 1 px (sem seleção: o ponto)")),
                ("Shift+arrows", crate::tf!("то же по 10 px", "the same by 10 px", "o mesmo em 10 px")),
                ("Ctrl+arrows", crate::tf!("размер 1 px · с Shift 10 px", "resize by 1 px · with Shift 10 px", "redimensionar 1 px · com Shift 10 px")),
                ("Enter", crate::tf!("готово (копия и файл)", "done (copy and file)", "concluir (cópia e arquivo)")),
                ("Esc", crate::tf!("шаг назад, затем выход", "step back, then leave", "voltar um passo e sair")),
            ],
        ),
        (
            crate::tf!("Результат", "The result", "O resultado"),
            vec![
                ("Ctrl+C", crate::tf!("в буфер", "copy", "copiar")),
                ("Ctrl+S", crate::tf!("в папку", "save to the folder", "salvar na pasta")),
                ("Ctrl+Shift+S", crate::tf!("сохранить как…", "save as…", "salvar como…")),
                ("O  Ctrl+O", crate::tf!("открыть папку снимков", "open the screenshots folder", "abrir a pasta das capturas")),
                ("Ctrl+T  Ctrl+Q", crate::tf!("текст · QR-код в буфер", "text · QR code to clipboard", "texto · código QR para a área de transferência")),
            ],
        ),
        (
            crate::tf!("Разметка", "Annotation", "Anotação"),
            vec![
                ("E", crate::tf!("рисовать на области", "draw on the region", "desenhar na região")),
                ("V P R A M X N I", crate::tf!("инструменты по буквам, как на панели", "tools by letter, as on the toolbar", "ferramentas por letra, como na barra")),
                ("1 … 8", crate::tf!("те же инструменты по номеру", "the same tools by number", "as mesmas ferramentas por número")),
                ("[  ]", crate::tf!("цвет назад · вперёд", "previous · next colour", "cor anterior · seguinte")),
                ("-  =", crate::tf!("тоньше · толще", "thinner · thicker", "mais fino · mais grosso")),
                ("Ctrl+Z  Ctrl+Y", crate::tf!("отменить · вернуть", "undo · redo", "desfazer · refazer")),
                ("Del", crate::tf!("убрать последнюю метку", "remove the last mark", "remover a última marca")),
                ("H", crate::tf!("скрыть · показать метки", "hide · show the marks", "ocultar · mostrar as marcas")),
            ],
        ),
    ]
}

/// the colour index `d` steps away, round the six
pub fn step_colour(cur: usize, d: i32, n: usize) -> usize {
    ((cur as i32 + d).rem_euclid(n.max(1) as i32)) as usize
}

/// the pen sizes the wheel and the keys walk through
pub const SIZES: [i32; 3] = [2, 4, 8];

pub fn step_size(cur: i32, d: i32) -> i32 {
    let i = SIZES.iter().position(|&s| s == cur).unwrap_or(1) as i32;
    SIZES[(i + d).clamp(0, SIZES.len() as i32 - 1) as usize]
}

/// the mode `d` steps from `cur` among area, window, screen
pub fn cycle_mode(cur: Mode, d: i32) -> Mode {
    let all = [Mode::Area, Mode::Window, Mode::Screen];
    let i = all.iter().position(|&m| m == cur).unwrap_or(0) as i32;
    all[(i + d).rem_euclid(3) as usize]
}

/// a rectangle of the selection kept on its monitor: the arrows cannot push it away
pub fn clamp_move(r: neri_px::gfx::R, dx: i32, dy: i32, w: i32, h: i32) -> neri_px::gfx::R {
    neri_px::gfx::R::new((r.x + dx).clamp(0, (w - r.w).max(0)), (r.y + dy).clamp(0, (h - r.h).max(0)), r.w, r.h)
}

/// grow or shrink from the bottom right corner: at least 4 px, never past the monitor
pub fn clamp_grow(r: neri_px::gfx::R, dx: i32, dy: i32, w: i32, h: i32) -> neri_px::gfx::R {
    neri_px::gfx::R::new(r.x, r.y, (r.w + dx).clamp(4, (w - r.x).max(4)), (r.h + dy).clamp(4, (h - r.y).max(4)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn p(sym: Sym, code: u32) -> Press {
        Press { sym, code, ctrl: false, shift: false, alt: false, logo: false }
    }
    fn ctrl(code: u32) -> Press {
        Press { ctrl: true, ..p(Sym::Other, code) }
    }
    const PICK: Ctx = Ctx { sel: false, mode: Mode::Area, help: false };
    const EDIT: Ctx = Ctx { sel: true, mode: Mode::Area, help: false };

    #[test]
    fn the_modes_are_one_letter_each_before_a_region_exists() {
        assert_eq!(map(&p(Sym::Other, K_A), &PICK), Cmd::Mode(Mode::Area));
        assert_eq!(map(&p(Sym::Other, K_W), &PICK), Cmd::Mode(Mode::Window));
        assert_eq!(map(&p(Sym::Other, K_S), &PICK), Cmd::Mode(Mode::Screen));
        assert_eq!(map(&p(Sym::Other, K_F), &PICK), Cmd::Mode(Mode::Screen), "F stays for the old habit");
        assert_eq!(map(&p(Sym::Other, K_R), &PICK), Cmd::Record);
        assert_eq!(map(&ctrl(K_R), &EDIT), Cmd::Record, "Ctrl+R records in the editor too");
    }

    #[test]
    fn in_the_editor_the_same_letters_are_tools() {
        let want = [Tool::Select, Tool::Pen, Tool::Rect, Tool::Arrow, Tool::Marker, Tool::Mosaic, Tool::Count, Tool::Pick];
        for (i, (code, tool, _)) in TOOL_KEYS.iter().enumerate() {
            assert_eq!(*tool, want[i]);
            assert_eq!(map(&p(Sym::Other, *code), &EDIT), Cmd::Tool(*tool), "letter {}", TOOL_KEYS[i].2);
            assert_eq!(map(&p(Sym::Other, K_1 + i as u32), &PICK), Cmd::Tool(*tool), "digit {}", i + 1);
        }
    }

    #[test]
    fn every_tool_of_the_toolbar_has_a_letter() {
        for (tool, ..) in crate::snap::TOOLS {
            assert!(TOOL_KEYS.iter().any(|t| t.1 == *tool), "{tool:?}");
        }
    }

    #[test]
    fn arrows_move_by_one_and_shift_by_ten_ctrl_resizes() {
        assert_eq!(map(&p(Sym::Left, 105), &EDIT), Cmd::Move(-1, 0));
        assert_eq!(map(&Press { shift: true, ..p(Sym::Down, 108) }, &EDIT), Cmd::Move(0, 10));
        assert_eq!(map(&Press { ctrl: true, ..p(Sym::Right, 106) }, &EDIT), Cmd::Grow(1, 0));
        assert_eq!(map(&Press { ctrl: true, shift: true, ..p(Sym::Up, 103) }, &EDIT), Cmd::Grow(0, -10));
        assert_eq!(map(&Press { ctrl: true, ..p(Sym::Right, 106) }, &PICK), Cmd::None, "nothing to resize yet");
    }

    #[test]
    fn in_window_mode_without_a_region_the_arrows_walk_the_windows() {
        let c = Ctx { mode: Mode::Window, ..PICK };
        assert_eq!(map(&p(Sym::Right, 106), &c), Cmd::Window(1));
        assert_eq!(map(&p(Sym::Up, 103), &c), Cmd::Window(-1));
        assert_eq!(map(&p(Sym::PageDown, 109), &c), Cmd::Window(1));
        let sel = Ctx { sel: true, ..c };
        assert_eq!(map(&p(Sym::Right, 106), &sel), Cmd::Move(1, 0), "with a region they nudge it");
    }

    #[test]
    fn enter_space_escape_tab() {
        assert_eq!(map(&p(Sym::Enter, 28), &PICK), Cmd::Confirm);
        assert_eq!(map(&p(Sym::Space, 57), &PICK), Cmd::Begin);
        assert_eq!(map(&p(Sym::Escape, 1), &EDIT), Cmd::Cancel);
        assert_eq!(map(&p(Sym::Tab, 15), &PICK), Cmd::CycleMode(1));
        assert_eq!(map(&Press { shift: true, ..p(Sym::Tab, 15) }, &PICK), Cmd::CycleMode(-1));
    }

    #[test]
    fn copy_save_save_as_open_the_folder() {
        assert_eq!(map(&ctrl(K_C), &EDIT), Cmd::Copy);
        assert_eq!(map(&ctrl(K_S), &EDIT), Cmd::Save);
        assert_eq!(map(&Press { shift: true, ..ctrl(K_S) }, &EDIT), Cmd::SaveAs);
        assert_eq!(map(&p(Sym::Other, K_O), &PICK), Cmd::OpenFolder);
        assert_eq!(map(&ctrl(K_O), &EDIT), Cmd::OpenFolder);
        assert_eq!(map(&ctrl(K_T), &EDIT), Cmd::Ocr);
        assert_eq!(map(&ctrl(K_Q), &EDIT), Cmd::Qr);
    }

    #[test]
    fn undo_redo_and_delete() {
        assert_eq!(map(&ctrl(K_Z), &EDIT), Cmd::Undo);
        assert_eq!(map(&Press { shift: true, ..ctrl(K_Z) }, &EDIT), Cmd::Redo);
        assert_eq!(map(&ctrl(K_Y), &EDIT), Cmd::Redo);
        assert_eq!(map(&p(Sym::Delete, 111), &EDIT), Cmd::Undo);
        assert_eq!(map(&p(Sym::Delete, 111), &PICK), Cmd::None);
    }

    #[test]
    fn colour_size_timer_pointer_annotations_edit_and_help() {
        assert_eq!(map(&p(Sym::Other, K_BRACKET_R), &EDIT), Cmd::Colour(1));
        assert_eq!(map(&p(Sym::Other, K_BRACKET_L), &EDIT), Cmd::Colour(-1));
        assert_eq!(map(&p(Sym::Other, K_EQUAL), &EDIT), Cmd::Size(1));
        assert_eq!(map(&p(Sym::Other, K_MINUS), &EDIT), Cmd::Size(-1));
        assert_eq!(map(&p(Sym::Other, K_T), &PICK), Cmd::Delay);
        assert_eq!(map(&ctrl(K_P), &PICK), Cmd::Pointer);
        assert_eq!(map(&p(Sym::Other, K_H), &EDIT), Cmd::Annotations);
        assert_eq!(map(&p(Sym::Other, K_E), &EDIT), Cmd::Edit);
        assert_eq!(map(&p(Sym::F1, 59), &PICK), Cmd::Help);
        assert_eq!(map(&p(Sym::Question, 53), &PICK), Cmd::Help);
        assert_eq!(map(&Press { shift: true, ..p(Sym::Other, K_SLASH) }, &PICK), Cmd::Help, "? on a US layout is Shift+/");
        assert_eq!(map(&ctrl(K_A), &PICK), Cmd::SelectAll);
    }

    #[test]
    fn any_key_closes_the_cheat_sheet_and_does_nothing_else() {
        let c = Ctx { help: true, ..EDIT };
        for code in 1..200 {
            assert_eq!(map(&p(Sym::Other, code), &c), Cmd::Help);
        }
        assert_eq!(map(&p(Sym::Escape, 1), &c), Cmd::Help);
    }

    #[test]
    fn alt_and_super_are_never_ours_so_the_compositor_binds_stay_free() {
        // Mod+…, Alt+Tab, Alt+F4, Alt+`, Alt+Print: every key with Alt or Super held
        for ctx in [PICK, EDIT, Ctx { mode: Mode::Window, ..PICK }] {
            for code in 0..300 {
                for (ctrl, shift) in [(false, false), (true, false), (false, true), (true, true)] {
                    for sym in [Sym::Other, Sym::Tab, Sym::Left, Sym::Enter, Sym::Space, Sym::Escape, Sym::F1, Sym::PageUp, Sym::Delete] {
                        for (alt, logo) in [(true, false), (false, true), (true, true)] {
                            assert_eq!(map(&Press { sym, code, ctrl, shift, alt, logo }, &ctx), Cmd::None, "{sym:?} {code} alt={alt} logo={logo}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn print_and_ctrl_print_and_the_function_row_are_left_to_the_compositor() {
        // KEY_SYSRQ (Print) is evdev 99; F2…F12 and the media keys are not bound here
        for ctx in [PICK, EDIT] {
            assert_eq!(map(&p(Sym::Other, 99), &ctx), Cmd::None);
            assert_eq!(map(&ctrl(99), &ctx), Cmd::None);
            for code in 60..=68 {
                assert_eq!(map(&p(Sym::Other, code), &ctx), Cmd::None, "F-key {code}");
            }
        }
    }

    #[test]
    fn a_shifted_letter_is_not_a_command() {
        assert_eq!(map(&Press { shift: true, ..p(Sym::Other, K_P) }, &EDIT), Cmd::None);
    }

    #[test]
    fn stepping_wraps_and_clamps() {
        assert_eq!(step_colour(5, 1, 6), 0);
        assert_eq!(step_colour(0, -1, 6), 5);
        assert_eq!(step_size(2, -1), 2);
        assert_eq!(step_size(4, 1), 8);
        assert_eq!(step_size(8, 1), 8);
        assert_eq!(step_size(5, 1), 8, "an odd size from a file joins the steps");
        assert_eq!(cycle_mode(Mode::Screen, 1), Mode::Area);
        assert_eq!(cycle_mode(Mode::Area, -1), Mode::Screen);
    }

    #[test]
    fn the_arrows_keep_the_region_on_its_monitor_and_at_least_4_px() {
        use neri_px::gfx::R;
        assert_eq!(clamp_move(R::new(2, 2, 100, 50), -10, -10, 1920, 1080), R::new(0, 0, 100, 50));
        assert_eq!(clamp_move(R::new(1800, 1000, 100, 50), 50, 50, 1920, 1080), R::new(1820, 1030, 100, 50));
        assert_eq!(clamp_grow(R::new(10, 10, 6, 6), -10, -10, 1920, 1080), R::new(10, 10, 4, 4));
        assert_eq!(clamp_grow(R::new(1900, 10, 10, 10), 50, 0, 1920, 1080), R::new(1900, 10, 20, 10));
    }

    #[test]
    fn the_cheat_sheet_names_every_command_family() {
        let text: String = sheet().iter().flat_map(|(_, rows)| rows.iter().map(|r| r.0)).collect::<Vec<_>>().join(" ");
        for k in ["Tab", "Space", "Ctrl+C", "Ctrl+S", "Ctrl+Shift+S", "Ctrl+Z", "Enter", "Esc", "Ctrl+P", "Ctrl+R", "H", "PgUp", "E", "V P R A M X N I", "T"] {
            assert!(text.contains(k), "{k}");
        }
    }

    #[test]
    fn every_hint_line_fits_a_1280_screen_in_every_language() {
        // the longest line is about 90 characters: at 7 px a glyph that is well under the 1280 px of the smallest monitor
        for sel in [false, true] {
            for mode in [Mode::Area, Mode::Window, Mode::Screen] {
                for anchored in [false, true] {
                    assert!(hint(sel, mode, anchored).chars().count() < 120);
                }
            }
        }
    }
}
