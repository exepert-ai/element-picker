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

pub const DEFAULT: &str = "Ctrl+Shift+C";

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
        if mods == 0 {
            return Err(format!("{text:?}: needs Ctrl, Alt, Shift or Win"));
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
                mods: CONTROL | SHIFT,
                vk: b'C' as u32
            }
        );
        assert_eq!(k.display(), "Ctrl+Shift+C");
        assert_eq!(Hotkey::parse("alt + f2").unwrap().display(), "Alt+F2");
        assert_eq!(Hotkey::parse("Win+Shift+x").unwrap().display(), "Shift+Win+X");
        assert_eq!(Hotkey::parse("Ctrl+Alt+Shift+F12").unwrap().vk, 0x7B);
    }

    #[test]
    fn refuses_mistakes() {
        for bad in ["C", "Ctrl", "Ctrl+C+D", "Ctrl+F25", "Ctrl+Space", ""] {
            assert!(Hotkey::parse(bad).is_err(), "{bad}");
        }
    }
}
