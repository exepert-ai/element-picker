//! Hotkeys written as text, such as `Ctrl+Shift+C`.

/// Modifier flags, as RegisterHotKey takes them.
pub const ALT: u32 = 0x1;
pub const CONTROL: u32 = 0x2;
pub const SHIFT: u32 = 0x4;
pub const WIN: u32 = 0x8;

/// A parsed hotkey: modifier flags and a virtual-key code.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Hotkey {
    pub mods: u32,
    pub vk: u32,
}

/// Ctrl+Alt+Shift+F12: no default shortcut of Windows, Chrome, Edge, VS Code
/// or Cursor uses it (F12 is the browsers' developer-tools key, which makes
/// it easy to remember). Ctrl+Shift+C, the first choice, is the browsers'
/// own "inspect element" key.
pub const DEFAULT: &str = "Ctrl+Alt+Shift+F12";

/// Two-modifier combinations that common programs already use and that a
/// global hotkey would take from them everywhere.
const TAKEN: &[(u32, char, &str)] = &[
    (CONTROL | SHIFT, 'C', "inspect element in browsers, copy in terminals"),
    (CONTROL | SHIFT, 'I', "developer tools in browsers"),
    (CONTROL | SHIFT, 'J', "the browser console"),
    (CONTROL | SHIFT, 'N', "a private window, a new window in editors"),
    (CONTROL | SHIFT, 'P', "the command palette in VS Code and Cursor"),
    (CONTROL | SHIFT, 'T', "reopen the closed tab"),
    (CONTROL | SHIFT, 'V', "paste as plain text, paste in terminals"),
    (CONTROL | SHIFT, 'W', "close the window"),
    (CONTROL | SHIFT, 'Z', "redo"),
    (WIN | SHIFT, 'S', "the Windows screenshot tool"),
    (CONTROL | ALT | SHIFT, 'C', "a VS Code and Cursor default"),
    (CONTROL | ALT | SHIFT, 'I', "a VS Code and Cursor default"),
    (CONTROL | ALT | SHIFT, 'Y', "a VS Code and Cursor default"),
];

impl Hotkey {
    /// Parses `Ctrl+Shift+C`, `Alt+F2`, `Win+Shift+X`… Needs at least one
    /// modifier and one key (A–Z, 0–9, F1–F24).
    pub fn parse(text: &str) -> Result<Hotkey, String> {
        let mut mods = 0;
        let mut vk = None;
        for part in text.split('+').map(str::trim) {
            let lower = part.to_ascii_lowercase();
            match lower.as_str() {
                "ctrl" | "control" => mods |= CONTROL,
                "shift" => mods |= SHIFT,
                "alt" => mods |= ALT,
                "win" | "windows" | "super" => mods |= WIN,
                _ if vk.is_some() => return Err(format!("{text:?}: more than one key")),
                _ => {
                    let upper = part.to_ascii_uppercase();
                    let code = if upper.len() == 1 && upper.as_bytes()[0].is_ascii_alphanumeric() {
                        upper.as_bytes()[0] as u32
                    } else if let Some(n) = upper.strip_prefix('F').and_then(|n| n.parse::<u32>().ok()) {
                        if !(1..=24).contains(&n) {
                            return Err(format!("{text:?}: no key F{n}"));
                        }
                        0x70 + n - 1
                    } else {
                        return Err(format!("{text:?}: unknown key {part:?} (use A–Z, 0–9 or F1–F24)"));
                    };
                    vk = Some(code);
                }
            }
        }
        let vk = vk.ok_or_else(|| format!("{text:?}: no key"))?;
        if mods & (CONTROL | ALT | WIN) == 0 {
            return Err(format!("{text:?}: needs Ctrl, Alt or Win"));
        }
        let high_f_key = (0x7C..=0x87).contains(&vk); // F13 to F24
        if mods.count_ones() < 2 && !high_f_key {
            return Err(format!(
                "{text:?}: one modifier with this key would take a common shortcut from every app; use two modifiers (or F13 to F24)"
            ));
        }
        if let Some((_, _, what)) = TAKEN.iter().find(|(m, k, _)| *m == mods && *k as u32 == vk) {
            return Err(format!("{text:?} is already {what}; choose another"));
        }
        Ok(Hotkey { mods, vk })
    }

    /// The canonical text, such as `Ctrl+Shift+C`.
    pub fn display(self) -> String {
        let mut parts = Vec::new();
        for (flag, name) in [(CONTROL, "Ctrl"), (ALT, "Alt"), (SHIFT, "Shift"), (WIN, "Win")] {
            if self.mods & flag != 0 {
                parts.push(name.to_string());
            }
        }
        parts.push(if (0x70..=0x87).contains(&self.vk) {
            format!("F{}", self.vk - 0x70 + 1)
        } else {
            char::from_u32(self.vk).map(String::from).unwrap_or_default()
        });
        parts.join("+")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_prints() {
        let k = Hotkey::parse(DEFAULT).unwrap();
        assert_eq!(
            k,
            Hotkey {
                mods: CONTROL | ALT | SHIFT,
                vk: 0x7B
            }
        );
        assert_eq!(k.display(), "Ctrl+Alt+Shift+F12");
        assert_eq!(Hotkey::parse("alt + shift + f2").unwrap().display(), "Alt+Shift+F2");
        assert_eq!(Hotkey::parse("Win+Shift+x").unwrap().display(), "Shift+Win+X");
        assert_eq!(Hotkey::parse("Ctrl+Alt+P").unwrap().display(), "Ctrl+Alt+P");
        assert_eq!(Hotkey::parse("Win+F13").unwrap().vk, 0x7C);
    }

    #[test]
    fn refuses_mistakes() {
        for bad in ["C", "Ctrl", "Ctrl+C+D", "Ctrl+Alt+F25", "Ctrl+Alt+Space", ""] {
            assert!(Hotkey::parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn refuses_shortcuts_that_belong_to_others() {
        for bad in [
            "Ctrl+V",
            "Shift+A",
            "Alt+F4",
            "Win+L",
            "Ctrl+Shift+C",
            "ctrl+shift+p",
            "Win+Shift+S",
            "Shift+F12",
        ] {
            assert!(Hotkey::parse(bad).is_err(), "{bad}");
        }
    }
}
