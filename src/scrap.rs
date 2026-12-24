use crate::feed::Post;
use std::{
    fs::{self, OpenOptions},
    io::{self, Write},
    path::PathBuf,
    ptr::null_mut,
};
use windows_sys::Win32::{
    System::SystemInformation::GetLocalTime,
    UI::Shell::{FOLDERID_Documents, SHGetKnownFolderPath},
};

#[derive(Clone, Copy, Default, serde::Serialize, serde::Deserialize)]
pub struct AutoScrap {
    pub append: bool,
    pub separate: bool,
}
impl AutoScrap {
    pub fn enabled(self) -> bool {
        self.append || self.separate
    }
}

// Keep only session-local fingerprints, never a second copy of the feed on disk.
#[derive(Default)]
pub struct History {
    hash: std::hash::RandomState,
    saved: [std::collections::HashSet<u64>; 2],
}

#[derive(Default)]
pub struct Batch {
    counts: [usize; 2],
    incomplete: std::collections::HashSet<u64>,
    failures: std::collections::HashSet<(u64, usize)>,
}
impl Batch {
    pub fn failures(&self) -> usize {
        self.failures.len()
    }
    pub fn summary(&self) -> String {
        let [a, s] = self.counts;
        if a + s == 0 && self.incomplete.is_empty() && self.failures.is_empty() {
            return String::new();
        }
        let mut message = tr!(auto_save_a_s, a, s);
        if !self.incomplete.is_empty() {
            message.push_str(&tr!(incomplete_posts_skipped, self.incomplete.len()));
        }
        if !self.failures.is_empty() {
            message.push_str(&tr!(save_failures, self.failures.len()));
        }
        message
    }
}
impl History {
    pub fn manual(&mut self, batch: &mut Batch, post: &Post, separate: bool, auto: AutoScrap) {
        use std::hash::BuildHasher;
        if [auto.append, auto.separate][separate as usize] {
            let key = self.hash.hash_one(post.scrap_key());
            self.saved[separate as usize].insert(key);
            batch.incomplete.remove(&key);
        }
    }
    pub fn resolved(&self, batch: &mut Batch, old_key: &str) {
        use std::hash::BuildHasher;
        batch.incomplete.remove(&self.hash.hash_one(old_key));
    }
    pub fn recovered(
        &mut self,
        batch: &mut Batch,
        options: AutoScrap,
        post: &Post,
        dir: &std::path::Path,
    ) -> [bool; 2] {
        let before = batch.counts;
        self.capture(batch, options, std::slice::from_ref(post), dir);
        [batch.counts[0] > before[0], batch.counts[1] > before[1]]
    }

    pub fn capture(
        &mut self,
        batch: &mut Batch,
        options: AutoScrap,
        posts: &[Post],
        dir: &std::path::Path,
    ) -> [bool; 2] {
        use std::hash::BuildHasher;
        let mut notify = [false; 2];
        for post in posts {
            let id = self.hash.hash_one(post.scrap_key());
            if post.partial {
                batch.incomplete.insert(id);
                continue;
            }
            batch.incomplete.remove(&id);
            for (i, enabled) in [options.append, options.separate].into_iter().enumerate() {
                if !enabled || self.saved[i].contains(&id) || batch.failures.contains(&(id, i)) {
                    continue;
                }
                let key = if i == 0 { "A" } else { "S" };
                let start = std::time::Instant::now();
                trace!("자동 스크랩 저장 시작 키={key}");
                match save(dir, post, i == 1) {
                    Ok(()) => {
                        self.saved[i].insert(id);
                        notify[i] |= batch.counts[i] == 0;
                        batch.counts[i] += 1;
                        trace!(
                            "자동 스크랩 저장 완료 키={key} 경과_ms={}",
                            start.elapsed().as_millis()
                        );
                    }
                    Err(e) => {
                        batch.failures.insert((id, i));
                        trace!(
                            "자동 스크랩 저장 실패 키={key} 오류={:?} 코드={:?}",
                            e.kind(),
                            e.raw_os_error()
                        );
                    }
                }
            }
        }
        notify
    }
}

#[derive(serde::Deserialize)]
pub struct Profile {
    pub key: String,
    pub name: String,
}
impl Profile {
    pub fn url(&self) -> Option<String> {
        self.key
            .strip_prefix("id:")
            .map(|id| format!("https://www.facebook.com/profile.php?id={id}"))
            .or_else(|| {
                self.key
                    .strip_prefix("path:")
                    .map(|path| format!("https://www.facebook.com{path}"))
            })
    }
    pub fn fingerprint(&self) -> String {
        let value = self.key.bytes().fold(0xcbf29ce484222325u64, |v, b| {
            (v ^ u64::from(b)).wrapping_mul(0x100000001b3)
        });
        format!("{value:016x}")
    }
}

fn folder_name(name: &str) -> io::Result<String> {
    let clean: String = name
        .chars()
        .take(64)
        .map(|c| {
            if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                '_'
            } else {
                c
            }
        })
        .collect();
    let name = clean.trim_matches(|c: char| c == '.' || c.is_whitespace());
    if name.is_empty() {
        return Err(io::Error::other(tr!(profile_missing)));
    }
    let stem = name
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_ascii_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n));
    Ok(if device {
        format!("_{name}")
    } else {
        name.to_owned()
    })
}

pub fn directory(profile: Option<&Profile>) -> io::Result<PathBuf> {
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    let profile = profile
        .filter(|p| !p.key.is_empty() && !p.name.is_empty())
        .ok_or_else(|| io::Error::other(tr!(profile_retry)))?;
    let base = documents()?.join("Facebook Viewer").join("Scrap");
    let name = folder_name(&profile.name)?;
    fs::create_dir_all(&base)?;
    // A stable marker keeps equal display names separate without storing a profile URL.
    let marker_value = profile.fingerprint();
    for n in 1..=10000 {
        let path = base.join(if n == 1 {
            name.clone()
        } else {
            format!("{name} ({n})")
        });
        match fs::create_dir(&path) {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                let meta = path.symlink_metadata()?;
                if !meta.is_dir() || meta.file_attributes() & 0x400 != 0 {
                    continue;
                }
            }
            Err(e) => return Err(e),
        }
        let marker = path.join(".viewer-profile");
        match OpenOptions::new()
            .create_new(true)
            .write(true)
            .attributes(2)
            .open(&marker)
        {
            Ok(mut file) => {
                file.write_all(marker_value.as_bytes())?;
                return Ok(path);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                if fs::read_to_string(marker)? == marker_value {
                    return Ok(path);
                }
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other(tr!(folder_error)))
}

fn documents() -> io::Result<PathBuf> {
    unsafe {
        let mut ptr = null_mut();
        let hr = SHGetKnownFolderPath(&FOLDERID_Documents, 0, null_mut(), &mut ptr);
        if hr < 0 {
            return Err(io::Error::other(tr!(documents_missing)));
        }
        let path = windows::core::PWSTR(ptr).to_string();
        windows::Win32::System::Com::CoTaskMemFree(Some(ptr.cast()));
        Ok(PathBuf::from(path.map_err(io::Error::other)?))
    }
}

pub fn save(dir: &std::path::Path, post: &Post, separate: bool) -> io::Result<()> {
    if post.partial {
        return Err(io::Error::other(tr!(missing_text)));
    }
    save_text(
        dir,
        &post.author,
        &post.heading(),
        &post.body,
        &post.url,
        &post.links,
        separate,
    )
}

pub fn save_text(
    dir: &std::path::Path,
    name: &str,
    heading: &str,
    body: &str,
    url: &str,
    links: &[crate::feed::Link],
    separate: bool,
) -> io::Result<()> {
    let mut t = Default::default();
    unsafe { GetLocalTime(&mut t) };
    let stamp = format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02}",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond
    );
    let body = body
        .replace("\r\n", "\n")
        .replace('\r', "\n")
        .replace('\n', "\r\n");
    let mut entry = format!("{stamp}\r\n{heading}\r\n{body}\r\n");
    let mut seen = std::collections::HashSet::new();
    for link in links {
        if link.allowed() && link.url != url && seen.insert(link.url.as_str()) {
            entry.push_str(&tr!(saved_link, seen.len(), link.url));
        }
    }
    let source = if url.is_empty() {
        tr!(source_missing)
    } else {
        url
    };
    entry.push_str(&tr!(source_label, source));
    let mut file = if separate {
        let name: String = name
            .chars()
            .take(72)
            .map(|c| {
                if c.is_control() || r#"<>:"/\|?*"#.contains(c) {
                    '_'
                } else {
                    c
                }
            })
            .collect();
        let base = format!("{} {}", stamp.replace(':', "-"), name.trim());
        let mut n = 1;
        loop {
            let filename = if n == 1 {
                format!("{base}.txt")
            } else {
                format!("{base} ({n}).txt")
            };
            match OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(dir.join(filename))
            {
                Ok(f) => break f,
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => n += 1,
                Err(e) => return Err(e),
            }
        }
    } else {
        OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join("Scrap.txt"))?
    };
    file.write_all(entry.as_bytes())?;
    file.sync_data()
}
