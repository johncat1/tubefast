use crate::cache::OWN_LYRICS;
use crate::ytm::{Lyrics, PAUSE};

const REACTION_MS: u64 = 140;
const STEP_BACK_MS: u64 = 2_000;

pub struct Tapping {
    pub video_id: String,
    pub lines: Vec<String>,
    marks: Vec<u64>,
}

impl Tapping {
    pub fn of(video_id: &str, lyrics: &Lyrics) -> Option<Self> {
        let lines = lyrics.lines.iter().map(|(_, line)| line.trim());
        let lines: Vec<String> = lines.filter(|line| !line.is_empty() && *line != PAUSE).map(str::to_owned).collect();
        (!lines.is_empty()).then(|| Self {
            video_id: video_id.to_owned(),
            lines,
            marks: Vec::new(),
        })
    }

    pub fn next(&self) -> usize {
        self.marks.len()
    }

    pub fn mark(&mut self, position_ms: u64) -> Option<Lyrics> {
        let at = position_ms.saturating_sub(REACTION_MS);
        let after = self.marks.last().map_or(0, |last| last + 1);
        if self.marks.len() < self.lines.len() {
            self.marks.push(at.max(after));
        }
        (self.marks.len() == self.lines.len()).then(|| {
            let lines = self.marks.iter().copied().zip(self.lines.iter().cloned()).collect();
            Lyrics::new(lines, true, OWN_LYRICS.to_owned())
        })
    }

    pub fn step_back(&mut self) -> u64 {
        let undone = self.marks.pop().unwrap_or(0);
        undone.saturating_sub(STEP_BACK_MS).max(self.marks.last().copied().unwrap_or(0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_tap_times_a_line_and_the_last_one_finishes() {
        let plain = |lines: &[&str]| Lyrics::new(lines.iter().map(|line| (0, (*line).to_owned())).collect(), false, String::new());
        assert!(Tapping::of("a", &plain(&["", PAUSE])).is_none());
        let mut tapping = Tapping::of("a", &plain(&["one", "", "two", "three"])).unwrap();
        assert!(tapping.mark(5_140).is_none());
        assert!(tapping.mark(9_140).is_none());
        assert_eq!((tapping.step_back(), tapping.next()), (7_000, 1));
        assert!(tapping.mark(8_140).is_none());
        let done = tapping.mark(8_140).unwrap();
        let expected = [(5_000, "one"), (8_000, "two"), (8_001, "three")];
        assert_eq!(done.lines, expected.map(|(start, line)| (start, line.to_owned())));
        assert!(done.synced && done.source == OWN_LYRICS);
        let mut fresh = Tapping::of("a", &plain(&["one", "two"])).unwrap();
        assert_eq!(fresh.step_back(), 0);
    }
}
