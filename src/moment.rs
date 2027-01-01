use crate::app::Saved;
use crate::plugins::DataUsed;
use serde::{Deserialize, Serialize};
use std::hash::{DefaultHasher, Hasher};
use std::io::{self, BufWriter, Write};
use std::path::{Path, PathBuf};

const FILE: &str = "moment.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Moment {
    saved_position_ms: u64,
    position_ms: u64,
    video_id: String,
    data_used: DataUsed,
}

struct Digest(DefaultHasher);

impl Write for Digest {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.write(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn current(saved: &Saved) -> &str {
    let song = saved.current.and_then(|current| saved.queue.get(current));
    song.map_or("", |song| song.video_id.as_str())
}

pub fn file() -> Option<PathBuf> {
    crate::keep::folder(crate::app_id()).map(|folder| folder.join(FILE))
}

pub fn library_mark(saved: &mut Saved) -> Option<u64> {
    let (position_ms, data_used) = (std::mem::take(&mut saved.position_ms), std::mem::take(&mut saved.data_used));
    let mut writer = BufWriter::with_capacity(16 * 1024, Digest(DefaultHasher::new()));
    let written = serde_json::to_writer(&mut writer, saved).is_ok() && writer.flush().is_ok();
    (saved.position_ms, saved.data_used) = (position_ms, data_used);
    written.then(|| writer.get_ref().0.finish())
}

impl Moment {
    pub fn of(saved: &Saved, saved_position_ms: u64) -> Self {
        Self {
            saved_position_ms,
            position_ms: saved.position_ms,
            video_id: current(saved).to_owned(),
            data_used: saved.data_used.clone(),
        }
    }

    pub fn write(&self, file: &Path) {
        let part = file.with_extension("part");
        let text = serde_json::to_string(self).unwrap_or_default();
        if std::fs::write(&part, text).is_ok() {
            let _ = std::fs::rename(part, file);
        }
    }

    pub fn read(file: &Path) -> Option<Self> {
        serde_json::from_slice(&std::fs::read(file).ok()?).ok()
    }

    pub fn restore(self, saved: &mut Saved) {
        if self.saved_position_ms == saved.position_ms && self.video_id == current(saved) {
            saved.position_ms = self.position_ms;
            saved.data_used = self.data_used;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ytm::Item;

    fn listening(position_ms: u64) -> Saved {
        let song = Item {
            video_id: "a".into(),
            ..Item::default()
        };
        Saved {
            queue: vec![song],
            current: Some(0),
            position_ms,
            ..Saved::default()
        }
    }

    #[test]
    fn listening_does_not_change_the_mark_but_any_choice_does() {
        let mut saved = listening(1_000);
        let mark = library_mark(&mut saved);
        saved.position_ms = 90_000;
        saved.data_used.bytes += 5;
        assert!(mark.is_some() && library_mark(&mut saved) == mark);
        assert_eq!((saved.position_ms, saved.data_used.bytes), (90_000, 5));
        saved.volume *= 0.5;
        assert_ne!(library_mark(&mut saved), mark);
    }

    #[test]
    fn the_newest_place_in_the_song_comes_back() {
        let folder = std::env::temp_dir().join(format!("nightboat-moment-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join(FILE);
        Moment::of(&listening(90_000), 1_000).write(&file);
        let mut saved = listening(1_000);
        Moment::read(&file).unwrap().restore(&mut saved);
        assert_eq!(saved.position_ms, 90_000);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_place_left_behind_by_another_version_or_song_is_ignored() {
        let mut newer = listening(55_000);
        Moment::of(&listening(90_000), 1_000).restore(&mut newer);
        assert_eq!(newer.position_ms, 55_000);
        let mut other = listening(1_000);
        other.queue[0].video_id = "b".into();
        Moment::of(&listening(90_000), 1_000).restore(&mut other);
        assert_eq!(other.position_ms, 1_000);
    }
}
