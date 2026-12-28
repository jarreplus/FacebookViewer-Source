use std::{
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::{mpsc, Arc, Weak},
    thread::{self, JoinHandle},
};
use windows_sys::Win32::Media::Audio::{
    PlaySoundW, SND_ASYNC, SND_FILENAME, SND_FLAGS, SND_NODEFAULT, SND_SYNC,
};

pub struct Sounds {
    dir: PathBuf,
    worker: JoinHandle<()>,
    // Only the UI owns a strong reference. Muting invalidates every queued
    // request, even when sound is turned back on before the queue drains.
    session: Option<Arc<()>>,
    queue: mpsc::Sender<(Weak<()>, &'static str)>,
}

impl Sounds {
    pub fn new(dir: PathBuf, enabled: bool) -> Self {
        let (queue, files) = mpsc::channel::<(Weak<()>, &'static str)>();
        let playback_dir = dir.clone();
        let worker = thread::spawn(move || {
            for (session, file) in files {
                if session.strong_count() != 0 {
                    play_file(&playback_dir, file, SND_SYNC);
                }
            }
        });
        Self {
            dir,
            session: enabled.then(|| Arc::new(())),
            queue,
            worker,
        }
    }

    pub fn finish(self) {
        self.play("exit.wav");
        self.drain();
    }

    pub fn drain(self) {
        // Keep the session alive until the worker has played the final sound.
        drop(self.queue);
        let _ = self.worker.join();
    }

    pub fn enabled(&self) -> bool {
        self.session.is_some()
    }

    pub fn set_enabled(&mut self, enabled: bool) {
        if enabled == self.enabled() {
            return;
        }
        self.session = enabled.then(|| Arc::new(()));
        if !enabled {
            // Stop any effect already playing, including immediate notifications.
            unsafe {
                PlaySoundW(null(), null_mut(), 0);
            }
        }
    }

    pub fn play(&self, file: &'static str) {
        if let Some(session) = &self.session {
            let _ = self.queue.send((Arc::downgrade(session), file));
        }
    }

    pub fn play_now(&self, file: &'static str) {
        if self.enabled() {
            play_file(&self.dir, file, SND_ASYNC);
        }
    }
}

fn play_file(dir: &Path, file: &str, mode: SND_FLAGS) {
    let path: Vec<u16> = dir
        .join(file)
        .as_os_str()
        .encode_wide()
        .chain([0])
        .collect();
    trace!("알림음 재생 시작 파일={file}");
    let played = unsafe {
        PlaySoundW(
            path.as_ptr(),
            null_mut(),
            SND_FILENAME | SND_NODEFAULT | mode,
        )
    };
    if played == 0 {
        trace!("알림음 재생 실패 파일={file}");
    }
}
