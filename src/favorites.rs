use crate::{feed::Post, scrap::Profile};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
};

#[derive(Serialize, Deserialize, Clone)]
pub struct Favorite {
    pub name: String,
    pub url: String,
}

impl Favorite {
    const HOME: &'static str = "https://www.facebook.com/";

    pub fn home() -> Self {
        Self {
            name: "홈 타임라인".into(),
            url: Self::HOME.into(),
        }
    }

    pub fn is_home(&self) -> bool {
        self.url == Self::HOME
    }

    pub fn from_post(post: &Post) -> Self {
        Self {
            name: post.author.clone(),
            url: post.author_url.clone(),
        }
    }

    // A portable copy may contain edited JSON. Only reopen validated Facebook profile and group links.
    pub fn valid(&self) -> bool {
        if self.is_home() {
            return self.name == "홈 타임라인";
        }
        let Some(path) = self.url.strip_prefix("https://www.facebook.com/") else {
            return false;
        };
        if self.name.trim().is_empty() || self.name.chars().any(char::is_control) || path.is_empty()
        {
            return false;
        }
        let numeric = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
        if let Some(id) = path.strip_prefix("profile.php?id=") {
            return numeric(id);
        }
        if let Some(group) = path.strip_prefix("groups/") {
            return group.bytes().any(|b| b.is_ascii_alphanumeric())
                && group
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
        }
        if let ["people" | "pages", name, id] = path.split('/').collect::<Vec<_>>().as_slice() {
            return !matches!(*name, "" | "." | "..")
                && !name.contains(['?', '#', '\\'])
                && numeric(id);
        }
        path.bytes().any(|b| b.is_ascii_alphanumeric())
            && path.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'.')
            && !path.to_ascii_lowercase().ends_with(".php")
    }
}

pub struct Favorites {
    path: PathBuf,
    pub entries: Vec<Favorite>,
}
impl Favorites {
    pub fn load(settings: &Path, profile: Option<&Profile>) -> io::Result<Self> {
        let id = profile
            .filter(|p| !p.key.is_empty())
            .ok_or_else(|| io::Error::other(tr!(account_unverified_press_f5_on_home)))?
            .fingerprint();
        let path = settings
            .with_file_name("Favorites")
            .join(format!("{id}.json"));
        let entries: Vec<Favorite> = match fs::read(&path) {
            Ok(data) => serde_json::from_slice(&data)
                .map_err(|_| io::Error::other(tr!(check_favorites_file_format)))?,
            Err(e) if e.kind() == io::ErrorKind::NotFound => vec![],
            Err(e) => return Err(e),
        };
        if !entries.iter().all(Favorite::valid) {
            return Err(io::Error::other(tr!(invalid_profile_in_favorites)));
        }
        Ok(Self { path, entries })
    }
    pub fn add(&mut self, entry: Favorite) -> io::Result<bool> {
        if self
            .entries
            .iter()
            .any(|e| e.url.eq_ignore_ascii_case(&entry.url))
        {
            return Ok(false);
        }
        self.entries.push(entry);
        self.save()?;
        Ok(true)
    }
    pub fn remove(&mut self, index: usize) -> io::Result<()> {
        let entry = self.entries.remove(index);
        if let Err(e) = self.save() {
            self.entries.insert(index, entry);
            return Err(e);
        }
        Ok(())
    }
    fn save(&self) -> io::Result<()> {
        fs::create_dir_all(self.path.parent().unwrap())?;
        let tmp = self
            .path
            .with_extension(format!("{}.tmp", std::process::id()));
        let mut file = fs::File::create(&tmp)?;
        let result = (|| {
            file.write_all(&serde_json::to_vec_pretty(&self.entries)?)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&tmp, &self.path)
        })();
        if result.is_err() {
            let _ = fs::remove_file(tmp);
        }
        result
    }
}
