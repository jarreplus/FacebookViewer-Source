use crate::scrap::AutoScrap;
use std::{
    fs,
    io::{self, Write},
    path::Path,
};

#[derive(serde::Serialize, serde::Deserialize)]
pub struct Settings {
    #[serde(default)]
    pub alerts: crate::watcher::Options,
    #[serde(default)]
    pub language: crate::i18n::Language,
    #[serde(default)]
    pub translation: crate::i18n::Language,
    pub sound: bool,
    pub voice: bool,
    pub preview: bool,
    pub diagnostics: bool,
    pub auto_scrap: AutoScrap,
}

const LEGACY: [&str; 5] = [
    "sound.txt",
    "progress-voice.txt",
    "reading.txt",
    "diagnostics.txt",
    "auto-scrap.json",
];

fn optional(path: &Path) -> io::Result<Option<String>> {
    match fs::read_to_string(path) {
        Ok(data) => Ok(Some(data)),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

pub fn load(path: &Path) -> io::Result<Settings> {
    if let Some(data) = optional(path)? {
        return Ok(serde_json::from_str(&data)?);
    }
    let [sound, voice, reading, diagnostics, auto] = LEGACY;
    let legacy = |name: &str| optional(&path.with_file_name(name));
    let flag = |name: &str, default, yes, no| match legacy(name)?.as_deref().map(str::trim) {
        None => Ok(default),
        Some(s) if s == yes => Ok(true),
        Some(s) if s == no => Ok(false),
        _ => Err(io::Error::new(io::ErrorKind::InvalidData, name.to_owned())),
    };
    let settings = Settings {
        alerts: Default::default(),
        language: Default::default(),
        translation: Default::default(),
        sound: flag(sound, true, "on", "off")?,
        voice: flag(voice, true, "on", "off")?,
        preview: flag(reading, false, "preview", "full")?,
        diagnostics: flag(diagnostics, false, "on", "off")?,
        auto_scrap: legacy(auto)?
            .as_deref()
            .map(serde_json::from_str)
            .transpose()?
            .unwrap_or_default(),
    };
    save(path, &settings)?;
    let backup = path.with_file_name("LegacySettings");
    for name in LEGACY {
        let source = path.with_file_name(name);
        // Keep originals in place if the backup cannot be made safely.
        if source.is_file() && fs::create_dir_all(&backup).is_ok() && !backup.join(name).exists() {
            let _ = fs::rename(source, backup.join(name));
        }
    }
    Ok(settings)
}

pub fn update(path: &Path, change: impl FnOnce(&mut Settings)) -> io::Result<()> {
    let mut settings = load(path)?;
    change(&mut settings);
    save(path, &settings)
}

fn save(path: &Path, settings: &Settings) -> io::Result<()> {
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::File::create_new(&temp)?;
    let result = (|| {
        file.write_all(&serde_json::to_vec_pretty(settings)?)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result
}
