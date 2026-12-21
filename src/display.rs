use iced::{Font, widget::text};
use std::path::{Path, PathBuf};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Family {
    #[default]
    Mona,
    System,
    Plex,
}

impl Family {
    pub const ALL: [Self; 3] = [Self::Mona, Self::System, Self::Plex];
    pub fn font(self) -> Font {
        match self {
            Self::Mona => Font::with_name("Mona Sans"),
            Self::System => Font::DEFAULT,
            Self::Plex => Font::with_name("IBM Plex Mono"),
        }
    }
}
impl std::fmt::Display for Family {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Mona => "Mona Sans",
            Self::System => "System sans",
            Self::Plex => "IBM Plex Mono",
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Display {
    pub family: Family,
    pub appearance: Appearance,
    pub system: iced::theme::Mode,
    pub size: u8,
}
impl Default for Display {
    fn default() -> Self {
        Self {
            family: Family::Mona,
            appearance: Appearance::System,
            system: Default::default(),
            size: 16,
        }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}
impl Appearance {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];
}
impl std::fmt::Display for Appearance {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        })
    }
}
impl Display {
    pub fn colors(self) -> &'static super::colors::Colors {
        if self.appearance == Appearance::Light
            || (self.appearance == Appearance::System && self.system == iced::theme::Mode::Light)
        {
            &super::colors::LIGHT
        } else {
            &super::colors::DARK
        }
    }

    pub const SIZES: [u8; 5] = [14, 16, 18, 20, 24];
    pub fn px(self, base: u8) -> f32 {
        f32::from(base) * f32::from(self.size) / 16.
    }
    pub fn bold(self) -> Font {
        if self.family == Family::Mona {
            super::BOLD
        } else {
            Font {
                weight: iced::font::Weight::Semibold,
                ..self.family.font()
            }
        }
    }
    pub fn text<'a>(self, s: impl text::IntoFragment<'a>) -> text::Text<'a> {
        text(s).font(self.family.font()).size(self.size as f32)
    }
    pub fn small(self, s: &str) -> text::Text<'_> {
        self.text(s).size(self.px(14)).color(self.colors().muted)
    }
    pub fn label(self, s: &str) -> text::Text<'_> {
        self.text(s).font(self.bold()).color(self.colors().text)
    }
    pub fn path() -> Option<PathBuf> {
        dirs::config_dir()
            .filter(|p| p.is_absolute())
            .map(|p| p.join("rustify/display.json"))
    }
    pub fn load(path: &Path) -> Option<Self> {
        let bytes = std::fs::read(path).ok()?;
        let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
        let data: serde_json::Value = serde_json::from_slice(bytes).ok()?;
        let family = Family::ALL
            .into_iter()
            .find(|f| data["font"] == f.to_string())?;
        let size = Self::SIZES.into_iter().find(|&s| data["size"] == s)?;
        let appearance = Appearance::ALL
            .into_iter()
            .find(|a| data["appearance"] == a.to_string())
            .unwrap_or_default();
        Some(Self {
            family,
            size,
            appearance,
            ..Self::default()
        })
    }
    pub fn save(self, path: &Path) -> std::io::Result<()> {
        let dir = path.parent().ok_or(std::io::ErrorKind::InvalidInput)?;
        std::fs::create_dir_all(dir)?;
        let mut tmp = tempfile::NamedTempFile::new_in(dir)?;
        serde_json::to_writer(
            &mut tmp,
            &serde_json::json!({"font":self.family.to_string(),"size":self.size,"appearance":self.appearance.to_string()}),
        )?;
        tmp.persist(path)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_selection_overrides_system_changes() {
        let mut display = Display {
            system: iced::theme::Mode::Light,
            ..Default::default()
        };
        assert_eq!(display.colors().bg, crate::colors::LIGHT.bg);
        display.appearance = Appearance::Dark;
        assert_eq!(display.colors().bg, crate::colors::DARK.bg);
        display.system = iced::theme::Mode::Dark;
        display.appearance = Appearance::Light;
        assert_eq!(display.colors().bg, crate::colors::LIGHT.bg);
    }
    #[test]
    fn display_roundtrip_and_validation() {
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("prefs/display.json");
        for family in Family::ALL {
            for size in Display::SIZES {
                let display = Display {
                    family,
                    size,
                    appearance: Appearance::Light,
                    ..Default::default()
                };
                display.save(&path).unwrap();
                assert_eq!(Display::load(&path), Some(display));
                assert_eq!(display.px(16), size as f32);
            }
        }
        for bad in [
            "bad",
            r#"{"font":"Mona Sans","size":0}"#,
            r#"{"font":"unknown","size":16}"#,
        ] {
            std::fs::write(&path, bad).unwrap();
            assert_eq!(Display::load(&path), None);
        }
        std::fs::write(
            &path,
            b"\xEF\xBB\xBF{\"font\":\"IBM Plex Mono\",\"size\":18}",
        )
        .unwrap();
        assert_eq!(
            Display::load(&path),
            Some(Display {
                family: Family::Plex,
                size: 18,
                ..Default::default()
            })
        );
    }
}
