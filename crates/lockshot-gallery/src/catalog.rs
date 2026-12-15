//! The galleries the user has, wherever they are, and which one receives new captures.
//!
//! Kept in `lockshot.toml` next to the executable (portable use), as folder paths only: never
//! anything about the captures. Each gallery's name lives in the gallery itself.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::preferences::{CaptureSettings, GallerySettings, GeneralSettings, OverlaySettings};

/// The settings file, next to the executable.
pub const FILE: &str = "lockshot.toml";

#[derive(Debug, thiserror::Error)]
pub enum CatalogError {
    #[error("the settings file could not be read or written")]
    Io(#[from] std::io::Error),
    #[error("the settings file is malformed")]
    Malformed,
}

/// Everything in `lockshot.toml`: the galleries and the preferences. The tray, the
/// gallery program, its Preferences window and `lockshot-cli` each read the whole file and save
/// the whole file, keeping what they did not change.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub general: GeneralSettings,
    #[serde(default)]
    pub capture: CaptureSettings,
    #[serde(default)]
    pub gallery: GallerySettings,
    #[serde(default)]
    pub galleries: Catalog,
    #[serde(default)]
    pub overlay: OverlaySettings,
    #[serde(default)]
    pub view: ViewSettings,
}

/// How the gallery program looks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ViewSettings {
    #[serde(default)]
    pub theme: ThemeChoice,
    /// The thumbnails' size, in percent of the default (Ctrl + wheel).
    #[serde(default = "default_thumbnail_size")]
    pub thumbnail_size: u16,
}

impl Default for ViewSettings {
    fn default() -> Self {
        Self {
            theme: ThemeChoice::default(),
            thumbnail_size: default_thumbnail_size(),
        }
    }
}

fn default_thumbnail_size() -> u16 {
    100
}

/// The thumbnail sizes the wheel steps through, in percent.
pub const THUMBNAIL_SIZES: std::ops::RangeInclusive<u16> = 50..=250;
const THUMBNAIL_STEP: u16 = 10;

/// The thumbnail size after `notches` turns of the wheel (positive: bigger), kept in range and
/// on the steps, whatever the file held.
pub fn zoom_thumbnails(size: u16, notches: i32) -> u16 {
    let (min, max) = (*THUMBNAIL_SIZES.start(), *THUMBNAIL_SIZES.end());
    let snapped = size.clamp(min, max) / THUMBNAIL_STEP * THUMBNAIL_STEP;
    let moved = i32::from(snapped) + notches.clamp(-100, 100) * i32::from(THUMBNAIL_STEP);
    u16::try_from(moved.clamp(i32::from(min), i32::from(max))).unwrap_or(max)
}

/// The gallery's colors: the system's light or dark mode, or one of them fixed by the user.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeChoice {
    #[default]
    System,
    Light,
    Dark,
}

impl Settings {
    /// Reads the settings; a missing file gives the defaults.
    pub fn load(file: &Path) -> Result<Settings, CatalogError> {
        match std::fs::read_to_string(file) {
            Ok(text) => toml::from_str(&text).map_err(|_| CatalogError::Malformed),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
            Err(error) => Err(error.into()),
        }
    }

    /// Writes the settings through a temporary file, so a crash never leaves them half-written.
    pub fn save(&self, file: &Path) -> Result<(), CatalogError> {
        let text = toml::to_string_pretty(self).map_err(|_| CatalogError::Malformed)?;
        let temporary = file.with_extension("toml.tmp");
        std::fs::write(&temporary, text)?;
        std::fs::rename(&temporary, file)?;
        Ok(())
    }
}

/// The known galleries, in the order they were added.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalog {
    /// The gallery new captures go to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    active: Option<PathBuf>,
    #[serde(default)]
    list: Vec<PathBuf>,
    /// Each gallery's public key fingerprint (hex) as seen at its last unlock: captures are not
    /// sealed to another key, should someone change the gallery's (public data, so it may be here).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    keys: BTreeMap<PathBuf, String>,
}

/// A gallery as the tray and the gallery window list it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GalleryEntry {
    pub path: PathBuf,
    /// Its own name, or its folder's name when it has none or cannot be read.
    pub name: String,
    /// Whether the folder holds a gallery right now (a removed drive does not).
    pub available: bool,
    /// Missing, but on a drive that is there: the folder was moved or deleted, so a new gallery
    /// can be created in its place. A gallery on a disconnected drive cannot.
    pub recreatable: bool,
    pub active: bool,
}

impl Catalog {
    /// Reads the catalog; a missing file is an empty catalog.
    pub fn load(file: &Path) -> Result<Catalog, CatalogError> {
        Settings::load(file).map(|settings| settings.galleries)
    }

    /// Writes the catalog, keeping the other settings in the file as they are.
    pub fn save(&self, file: &Path) -> Result<(), CatalogError> {
        let mut settings = Settings::load(file)?;
        settings.galleries = self.clone();
        settings.save(file)
    }

    /// Adds a gallery; the first one becomes active. Paths are kept absolute.
    pub fn add(&mut self, root: &Path) {
        let root = absolute(root);
        if !self.list.contains(&root) {
            self.list.push(root.clone());
        }
        if self.active.is_none() {
            self.active = Some(root);
        }
    }

    /// Forgets a gallery (its files stay); the next one in the list becomes active if needed.
    pub fn remove(&mut self, root: &Path) {
        let root = absolute(root);
        self.list.retain(|path| *path != root);
        self.keys.remove(&root);
        if self.active.as_ref() == Some(&root) {
            self.active = self.list.first().cloned();
        }
    }

    /// Makes a known gallery the one new captures go to; `false` if it is not in the list.
    pub fn set_active(&mut self, root: &Path) -> bool {
        let root = absolute(root);
        let known = self.list.contains(&root);
        if known {
            self.active = Some(root);
        }
        known
    }

    /// The key fingerprint pinned for a gallery, if any.
    pub fn key(&self, root: &Path) -> Option<[u8; 32]> {
        let text = self.keys.get(&absolute(root))?;
        let bytes: Vec<u8> = (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
            .collect::<Option<_>>()?;
        bytes.try_into().ok()
    }

    /// Pins a gallery's key fingerprint, seen at an unlock that found the header intact.
    pub fn set_key(&mut self, root: &Path, fingerprint: &[u8; 32]) {
        let text = fingerprint.iter().map(|b| format!("{b:02x}")).collect();
        self.keys.insert(absolute(root), text);
    }

    pub fn active(&self) -> Option<&Path> {
        self.active.as_deref()
    }

    pub fn paths(&self) -> &[PathBuf] {
        &self.list
    }

    /// Every gallery with its name; reading names needs no password.
    pub fn entries(&self) -> Vec<GalleryEntry> {
        self.list
            .iter()
            .map(|path| {
                let available = lockshot_vault::exists(path);
                let own_name = available
                    .then(|| lockshot_vault::name(path).ok().flatten())
                    .flatten();
                let folder_name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.to_string_lossy().into_owned());
                GalleryEntry {
                    path: path.clone(),
                    name: own_name.unwrap_or(folder_name),
                    available,
                    recreatable: !available && drive_present(path),
                    active: self.active.as_ref() == Some(path),
                }
            })
            .collect()
    }

    /// What the gallery program opens with: the active gallery, or the creation screen when
    /// there is none yet.
    pub fn start(&self) -> Start {
        self.entries()
            .into_iter()
            .find(|entry| entry.active)
            .map_or(Start::Create, Start::Unlock)
    }
}

/// The first screen of the gallery program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Start {
    /// No gallery yet: create one.
    Create,
    /// Unlock the active gallery, which may be on a drive that is not connected.
    Unlock(GalleryEntry),
}

/// The folder a new gallery named `name` gets inside `place`: a folder of its own, named after
/// the gallery, with the characters a folder name cannot hold turned into `-`. `None` when
/// nothing of the name is left.
pub fn gallery_folder(place: &Path, name: &str) -> Option<PathBuf> {
    const FORBIDDEN: &str = "\\/:*?\"<>|";
    let cleaned: String = name
        .trim()
        .chars()
        .map(|c| {
            if c.is_control() || FORBIDDEN.contains(c) {
                '-'
            } else {
                c
            }
        })
        .collect();
    // Windows drops trailing dots and spaces from folder names.
    let cleaned = cleaned.trim_end_matches(['.', ' ']);
    (!cleaned.is_empty()).then(|| place.join(cleaned))
}

/// Whether a new gallery can go to `folder`: it does not exist yet, or it is an empty folder.
pub fn folder_free(folder: &Path) -> bool {
    match std::fs::read_dir(folder) {
        Ok(mut entries) => entries.next().is_none(),
        Err(error) => error.kind() == std::io::ErrorKind::NotFound,
    }
}

/// Whether the drive (or share) of an absolute path is there: `D:\` for `D:\Galleries\Work`.
fn drive_present(path: &Path) -> bool {
    let root: PathBuf = path
        .components()
        .take_while(|part| matches!(part, Component::Prefix(_) | Component::RootDir))
        .collect();
    root.as_os_str().is_empty() || root.exists()
}

fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_file(tag: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "lockshot-catalog-{}-{tag}.toml",
            std::process::id()
        ))
    }

    #[test]
    fn the_first_gallery_becomes_active_and_the_list_keeps_order() {
        let mut catalog = Catalog::default();
        catalog.add(Path::new("/galleries/work"));
        catalog.add(Path::new("/galleries/home"));
        catalog.add(Path::new("/galleries/work"));
        assert_eq!(catalog.paths().len(), 2);
        assert_eq!(catalog.active(), Some(Path::new("/galleries/work")));
        assert!(catalog.set_active(Path::new("/galleries/home")));
        assert!(!catalog.set_active(Path::new("/elsewhere")));
        assert_eq!(catalog.active(), Some(Path::new("/galleries/home")));
        catalog.remove(Path::new("/galleries/home"));
        assert_eq!(catalog.active(), Some(Path::new("/galleries/work")));
    }

    #[test]
    fn keeps_a_key_fingerprint_per_gallery() {
        let file = temp_file("keys");
        let mut catalog = Catalog::default();
        catalog.add(Path::new("/galleries/work"));
        assert_eq!(catalog.key(Path::new("/galleries/work")), None);
        catalog.set_key(Path::new("/galleries/work"), &[0xab; 32]);
        catalog.save(&file).unwrap();
        let loaded = Catalog::load(&file).unwrap();
        assert_eq!(loaded.key(Path::new("/galleries/work")), Some([0xab; 32]));
        let mut loaded = loaded;
        loaded.remove(Path::new("/galleries/work"));
        assert_eq!(loaded.key(Path::new("/galleries/work")), None);
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn survives_a_save_and_a_load() {
        let file = temp_file("round-trip");
        assert_eq!(Catalog::load(&file).unwrap(), Catalog::default());
        let mut catalog = Catalog::default();
        catalog.add(Path::new("/galleries/Trabalho é ótimo"));
        catalog.save(&file).unwrap();
        assert_eq!(Catalog::load(&file).unwrap(), catalog);
        std::fs::write(&file, "galleries = 3").unwrap();
        assert!(matches!(Catalog::load(&file), Err(CatalogError::Malformed)));
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn saving_the_catalog_keeps_the_other_settings() {
        let file = temp_file("keep");
        let mut settings = Settings::load(&file).unwrap();
        assert!(settings.overlay.wheel_down_grows);
        settings.overlay.wheel_down_grows = false;
        settings.save(&file).unwrap();
        let mut catalog = Catalog::load(&file).unwrap();
        catalog.add(Path::new("/galleries/work"));
        catalog.save(&file).unwrap();
        let settings = Settings::load(&file).unwrap();
        assert!(!settings.overlay.wheel_down_grows);
        assert_eq!(settings.galleries.paths().len(), 1);
        // A file from an earlier version: its overlay animation option is dropped, the rest kept.
        std::fs::write(
            &file,
            "[overlay]\nanimate = false\nwheel_down_grows = false\n",
        )
        .unwrap();
        let settings = Settings::load(&file).unwrap();
        assert!(!settings.overlay.wheel_down_grows);
        settings.save(&file).unwrap();
        assert!(!std::fs::read_to_string(&file).unwrap().contains("animate"));
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn the_theme_follows_the_system_until_the_user_fixes_it() {
        let file = temp_file("theme");
        let mut settings = Settings::load(&file).unwrap();
        assert_eq!(settings.view.theme, ThemeChoice::System);
        settings.view.theme = ThemeChoice::Dark;
        settings.save(&file).unwrap();
        let text = std::fs::read_to_string(&file).unwrap();
        assert!(text.contains("theme = \"dark\""), "{text}");
        let mut catalog = Catalog::load(&file).unwrap();
        catalog.add(Path::new("/galleries/work"));
        catalog.save(&file).unwrap();
        assert_eq!(Settings::load(&file).unwrap().view.theme, ThemeChoice::Dark);
        std::fs::write(&file, "[view]\ntheme = \"light\"\n").unwrap();
        assert_eq!(
            Settings::load(&file).unwrap().view.theme,
            ThemeChoice::Light
        );
        std::fs::write(&file, "[view]\ntheme = \"purple\"\n").unwrap();
        assert!(matches!(
            Settings::load(&file),
            Err(CatalogError::Malformed)
        ));
        let _ = std::fs::remove_file(&file);
    }

    #[test]
    fn the_program_opens_the_active_gallery_or_the_creation_screen() {
        let mut catalog = Catalog::default();
        assert_eq!(catalog.start(), Start::Create);
        catalog.add(Path::new("/nowhere/Pessoal"));
        catalog.add(Path::new("/nowhere/Trabalho"));
        let Start::Unlock(entry) = catalog.start() else {
            panic!("the first gallery added is active");
        };
        assert_eq!(entry.name, "Pessoal");
        assert!(catalog.set_active(Path::new("/nowhere/Trabalho")));
        let Start::Unlock(entry) = catalog.start() else {
            panic!("a gallery is active");
        };
        assert_eq!(entry.name, "Trabalho");
        assert!(!entry.available);
        catalog.remove(Path::new("/nowhere/Pessoal"));
        catalog.remove(Path::new("/nowhere/Trabalho"));
        assert_eq!(catalog.start(), Start::Create);
    }

    #[test]
    fn thumbnails_zoom_in_steps_within_range() {
        assert_eq!(Settings::default().view.thumbnail_size, 100);
        assert_eq!(zoom_thumbnails(100, 1), 110);
        assert_eq!(zoom_thumbnails(100, -3), 70);
        assert_eq!(zoom_thumbnails(60, -5), 50);
        assert_eq!(zoom_thumbnails(240, 4), 250);
        assert_eq!(zoom_thumbnails(9999, 0), 250);
        assert_eq!(zoom_thumbnails(123, 0), 120);
        assert_eq!(zoom_thumbnails(100, i32::MIN), 50);
        let text = "[view]
theme = \"dark\"
";
        let settings: Settings = toml::from_str(text).unwrap();
        assert_eq!(settings.view.thumbnail_size, 100);
    }

    #[test]
    fn unreachable_galleries_are_listed_by_folder_name() {
        let mut catalog = Catalog::default();
        catalog.add(Path::new("/nowhere/Pessoal"));
        let entries = catalog.entries();
        assert_eq!(entries[0].name, "Pessoal");
        assert!(!entries[0].available);
        assert!(entries[0].active);
    }

    #[test]
    fn a_new_gallery_gets_a_folder_named_after_it() {
        let place = Path::new("/galleries");
        assert_eq!(
            gallery_folder(place, "  Pessoal  "),
            Some(place.join("Pessoal"))
        );
        assert_eq!(
            gallery_folder(place, "Work: 2026/12"),
            Some(place.join("Work- 2026-12"))
        );
        assert_eq!(gallery_folder(place, "Notes..."), Some(place.join("Notes")));
        assert_eq!(gallery_folder(place, " ... "), None);
        assert_eq!(gallery_folder(place, ""), None);
    }

    #[test]
    fn only_a_missing_or_empty_folder_is_free() {
        let base = std::env::temp_dir().join(format!("lockshot-free-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        assert!(folder_free(&base.join("new")));
        std::fs::create_dir_all(base.join("empty")).unwrap();
        assert!(folder_free(&base.join("empty")));
        std::fs::write(base.join("empty").join("file"), b"x").unwrap();
        assert!(!folder_free(&base.join("empty")));
        std::fs::write(base.join("plain-file"), b"x").unwrap();
        assert!(!folder_free(&base.join("plain-file")));
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn a_deleted_gallery_on_a_present_drive_can_be_created_again() {
        let mut catalog = Catalog::default();
        let gone = std::env::temp_dir().join(format!("lockshot-gone-{}", std::process::id()));
        catalog.add(&gone);
        let entry = &catalog.entries()[0];
        assert!(!entry.available);
        assert!(
            entry.recreatable,
            "the drive of {} is there",
            gone.display()
        );
        assert!(drive_present(Path::new("/")));
        assert!(drive_present(Path::new("relative/folder")));
    }
}
