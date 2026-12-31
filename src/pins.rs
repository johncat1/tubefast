use crate::ytm::Item;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

const FILE: &str = "pins.json";

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    pub list: Item,
    pub songs: Vec<Item>,
}

#[derive(Debug, Default)]
pub struct Pins {
    list: Vec<Pin>,
}

impl Pins {
    pub fn open() -> Self {
        file().map(|file| Self::read(&file)).unwrap_or_default()
    }

    fn read(file: &Path) -> Self {
        let list = std::fs::read(file).ok().and_then(|bytes| serde_json::from_slice(&bytes).ok());
        Self {
            list: list.unwrap_or_default(),
        }
    }

    pub fn wanted(&self) -> impl Iterator<Item = &str> {
        let songs = self.list.iter().flat_map(|pin| &pin.songs);
        songs.filter(|song| song.is_song()).map(|song| song.video_id.as_str())
    }
}

fn file() -> Option<PathBuf> {
    Some(eframe::storage_dir(crate::app_id())?.join(FILE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pinned_songs_are_wanted_in_the_order_they_were_pinned() {
        let folder = crate::songs::folder_for_tests("pins");
        std::fs::create_dir_all(&folder).unwrap();
        let file = folder.join(FILE);
        assert_eq!(Pins::read(&file).wanted().count(), 0);
        let song = |id: &str| Item {
            video_id: id.to_owned(),
            ..Item::default()
        };
        let pin = |songs: &[&str]| Pin {
            songs: songs.iter().map(|id| song(id)).collect(),
            ..Pin::default()
        };
        let written = serde_json::to_vec(&[pin(&["b", "", "a"]), pin(&["c"])]).unwrap();
        std::fs::write(&file, &written).unwrap();
        assert_eq!(Pins::read(&file).wanted().collect::<Vec<_>>(), ["b", "a", "c"]);
        std::fs::write(&file, &written[..written.len() / 2]).unwrap();
        assert_eq!(Pins::read(&file).wanted().count(), 0);
        let _ = std::fs::remove_dir_all(&folder);
    }
}
