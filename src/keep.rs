use serde::Serialize;
use serde::de::DeserializeOwned;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::thread::JoinHandle;

pub const APP_KEY: &str = "app";
const FILE: &str = "app.ron";

#[cfg(windows)]
fn home() -> Option<PathBuf> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::System::Com::CoTaskMemFree;
    use windows_sys::Win32::UI::Shell::{FOLDERID_RoamingAppData, KF_FLAG_DONT_VERIFY, SHGetKnownFolderPath};
    let mut path = std::ptr::null_mut();
    let found = unsafe {
        SHGetKnownFolderPath(
            &FOLDERID_RoamingAppData,
            KF_FLAG_DONT_VERIFY as u32,
            std::ptr::null_mut(),
            &mut path,
        )
    };
    let folder = (found == 0 && !path.is_null()).then(|| {
        let length = (0..).take_while(|at| unsafe { *path.add(*at) } != 0).count();
        PathBuf::from(std::ffi::OsString::from_wide(unsafe { std::slice::from_raw_parts(path, length) }))
    });
    unsafe { CoTaskMemFree(path.cast()) };
    folder
}

#[cfg(windows)]
pub fn folder(app: &str) -> Option<PathBuf> {
    Some(home()?.join(app).join("data"))
}

#[cfg(target_os = "macos")]
pub fn folder(app: &str) -> Option<PathBuf> {
    Some(
        PathBuf::from(std::env::var_os("HOME")?)
            .join("Library/Application Support")
            .join(app),
    )
}

#[cfg(all(unix, not(target_os = "macos")))]
pub fn folder(app: &str) -> Option<PathBuf> {
    let chosen = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .filter(|path| path.is_absolute());
    let home = || Some(PathBuf::from(std::env::var_os("HOME")?).join(".local/share"));
    Some(chosen.or_else(home)?.join(app))
}

#[derive(Default)]
pub struct Shelf {
    file: Option<PathBuf>,
    kept: HashMap<String, String>,
    changed: bool,
    writing: Option<JoinHandle<()>>,
}

impl Shelf {
    pub fn open(app: &str) -> Self {
        folder(app).map(|folder| Self::at(folder.join(FILE))).unwrap_or_default()
    }

    fn at(file: PathBuf) -> Self {
        let kept = std::fs::read_to_string(&file)
            .ok()
            .and_then(|text| ron::from_str(&text).ok())
            .unwrap_or_default();
        Self {
            file: Some(file),
            kept,
            changed: false,
            writing: None,
        }
    }

    pub fn text(&self, key: &str) -> Option<&str> {
        self.kept.get(key).map(String::as_str)
    }

    pub fn put(&mut self, key: &str, text: String) {
        if self.text(key) != Some(text.as_str()) {
            self.kept.insert(key.to_owned(), text);
            self.changed = true;
        }
    }

    pub fn read<T: DeserializeOwned>(&self, key: &str) -> Option<T> {
        ron::from_str(self.text(key)?).ok()
    }

    pub fn write(&mut self, key: &str, value: &impl Serialize) {
        if let Ok(text) = ron::ser::to_string(value) {
            self.put(key, text);
        }
    }

    pub fn flush(&mut self) {
        let Some(file) = self.file.clone().filter(|_| std::mem::take(&mut self.changed)) else {
            return;
        };
        self.settle();
        let kept = self.kept.clone();
        self.writing = std::thread::Builder::new()
            .name("library".into())
            .spawn(move || write_whole(&file, &kept))
            .ok();
    }

    fn settle(&mut self) {
        if let Some(writing) = self.writing.take() {
            let _ = writing.join();
        }
    }

    #[cfg(test)]
    pub fn holding(key: &str, text: &str) -> Self {
        let mut shelf = Self::default();
        shelf.put(key, text.to_owned());
        shelf
    }

    #[cfg(test)]
    pub fn clear(&mut self) -> bool {
        self.changed = false;
        let held = !self.kept.is_empty();
        self.kept.clear();
        held
    }
}

impl Drop for Shelf {
    fn drop(&mut self) {
        self.settle();
    }
}

fn write_whole(file: &Path, kept: &HashMap<String, String>) {
    let Some(folder) = file.parent() else { return };
    let _ = std::fs::create_dir_all(folder);
    let Ok(text) = ron::ser::to_string_pretty(kept, ron::ser::PrettyConfig::default()) else {
        return;
    };
    let part = file.with_extension("ron.part");
    if std::fs::write(&part, text).is_ok() && std::fs::rename(&part, file).is_err() {
        let _ = std::fs::copy(&part, file);
        let _ = std::fs::remove_file(&part);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_kept_is_read_back_and_half_written_files_never_replace_it() {
        let folder = std::env::temp_dir().join(format!("nightboat-shelf-{}", std::process::id()));
        let file = folder.join(FILE);
        let mut shelf = Shelf::at(file.clone());
        shelf.write(APP_KEY, &("a \"quoted\" name", 7));
        shelf.put("window", "(maximized:true)".to_owned());
        shelf.flush();
        drop(shelf);
        let back = Shelf::at(file.clone());
        assert_eq!(back.read::<(String, i32)>(APP_KEY), Some(("a \"quoted\" name".to_owned(), 7)));
        assert_eq!(back.text("window"), Some("(maximized:true)"));
        assert!(!file.with_extension("ron.part").exists());
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_library_written_by_the_earlier_window_still_opens() {
        let file = std::env::temp_dir().join(format!("nightboat-earlier-{}.ron", std::process::id()));
        std::fs::write(
            &file,
            "{\n    \"app\": \"(volume:0.25,shuffle:true)\",\n    \"window\": \"(maximized:false)\",\n}",
        )
        .unwrap();
        let shelf = Shelf::at(file.clone());
        let saved: crate::app::Saved = shelf.read(APP_KEY).unwrap();
        assert!(saved.volume == 0.25 && saved.shuffle);
        let _ = std::fs::remove_file(file);
    }
}
