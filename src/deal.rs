use crate::ytm::Item;
use std::collections::{HashMap, VecDeque};
use std::time::{SystemTime, UNIX_EPOCH};

const HEARD_KEPT: usize = 100;
const JUST_HEARD: usize = 30;
const REACH: usize = 64;
const WOBBLE: f32 = 0.4;

pub struct Dice(u64);

impl Dice {
    pub fn fresh() -> Self {
        let now = SystemTime::now().duration_since(UNIX_EPOCH);
        Self(now.map_or(1, |elapsed| elapsed.as_nanos() as u64) | 1)
    }

    fn roll(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn share(&mut self) -> f32 {
        (self.roll() >> 40) as f32 / (1u64 << 24) as f32
    }
}

#[derive(Default)]
pub struct Heard(VecDeque<String>);

impl Heard {
    pub fn from_newest<'a>(songs: impl Iterator<Item = &'a Item>) -> Self {
        Self(songs.take(HEARD_KEPT).map(|song| song.video_id.clone()).collect())
    }

    pub fn note(&mut self, video_id: &str) {
        self.0.retain(|known| known != video_id);
        self.0.push_front(video_id.to_owned());
        self.0.truncate(HEARD_KEPT);
    }
}

pub fn anywhere(count: usize) -> usize {
    (Dice::fresh().roll() % count.max(1) as u64) as usize
}

pub fn plain(items: &mut [Item], dice: &mut Dice) {
    for index in (1..items.len()).rev() {
        items.swap(index, (dice.roll() % (index as u64 + 1)) as usize);
    }
}

fn performer(song: &Item) -> &str {
    if song.artist_id.is_empty() {
        song.credit()
    } else {
        &song.artist_id
    }
}

#[derive(Clone, Copy)]
struct Card {
    from: usize,
    performer: usize,
    wait: usize,
    place: f32,
}

pub fn smart(items: &mut [Item], before: Option<&Item>, heard: &Heard, dice: &mut Dice) {
    plain(items, dice);
    let ages: HashMap<&str, usize> = heard.0.iter().enumerate().map(|(age, id)| (id.as_str(), age)).collect();
    let mut numbers = HashMap::from([(String::new(), 0)]);
    let mut number = |song: &Item| {
        let next = numbers.len();
        *numbers.entry(performer(song).to_owned()).or_insert(next)
    };
    let last = before.map_or(0, &mut number);
    let mut cards: Vec<Card> = Vec::with_capacity(items.len());
    for (from, song) in items.iter().enumerate() {
        let wait = match ages.get(song.video_id.as_str()) {
            None => 0,
            Some(age) if *age >= JUST_HEARD => 1,
            Some(_) => 2,
        };
        cards.push(Card {
            from,
            performer: number(song),
            wait,
            place: 0.0,
        });
    }
    spread(&mut cards, dice);
    cards.sort_by(|one, other| (one.wait, one.place).partial_cmp(&(other.wait, other.place)).unwrap());
    part_neighbours(&mut cards, last);
    let mut taken: Vec<Item> = items.iter_mut().map(std::mem::take).collect();
    for (slot, card) in items.iter_mut().zip(&cards) {
        *slot = std::mem::take(&mut taken[card.from]);
    }
}

fn spread(cards: &mut [Card], dice: &mut Dice) {
    let mut groups: HashMap<(usize, usize), (usize, usize, f32)> = HashMap::new();
    for card in cards.iter() {
        groups.entry((card.wait, card.performer)).or_default().0 += 1;
    }
    for card in cards {
        let (size, dealt, start) = groups.get_mut(&(card.wait, card.performer)).unwrap();
        if *dealt == 0 {
            *start = dice.share();
        }
        let wobble = if *size > 1 { (dice.share() - 0.5) * WOBBLE } else { 0.0 };
        card.place = (*dealt as f32 + *start + wobble) / *size as f32;
        *dealt += 1;
    }
}

fn part_neighbours(cards: &mut [Card], last: usize) {
    for index in 0..cards.len() {
        if !clashes(cards, index, last) {
            continue;
        }
        let near = (1..REACH).flat_map(|step| [index.checked_add(step), index.checked_sub(step)]);
        for other in near.flatten() {
            if cards.get(other).is_none_or(|card| card.wait != cards[index].wait) {
                continue;
            }
            cards.swap(index, other);
            let touched = [index, index + 1, other, other + 1];
            if !touched.into_iter().any(|at| clashes(cards, at, last)) {
                break;
            }
            cards.swap(index, other);
        }
    }
}

fn clashes(cards: &[Card], index: usize, last: usize) -> bool {
    let Some(card) = cards.get(index) else { return false };
    let earlier = if index == 0 { last } else { cards[index - 1].performer };
    card.performer != 0 && card.performer == earlier
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: usize, artist: &str) -> Item {
        Item {
            video_id: id.to_string(),
            artist_id: artist.to_owned(),
            ..Item::default()
        }
    }

    fn library(sizes: &[(&str, usize)]) -> Vec<Item> {
        let artists = sizes.iter().flat_map(|(artist, songs)| std::iter::repeat_n(*artist, *songs));
        artists.enumerate().map(|(id, artist)| song(id, artist)).collect()
    }

    fn ids(songs: &[Item]) -> Vec<usize> {
        songs.iter().map(|song| song.video_id.parse().unwrap()).collect()
    }

    #[test]
    fn every_song_comes_up_once_and_the_same_artist_never_twice_in_a_row() {
        let songs = library(&[("a", 28), ("b", 25), ("c", 15), ("d", 8), ("e", 1), ("f", 1)]);
        let playing = song(999, "a");
        for seed in 1..200 {
            let mut dealt = songs.clone();
            smart(&mut dealt, Some(&playing), &Heard::default(), &mut Dice(seed * 7919));
            let mut sorted = ids(&dealt);
            sorted.sort_unstable();
            assert_eq!(sorted, ids(&songs));
            assert_ne!(dealt[0].artist_id, "a");
            assert!(dealt.windows(2).all(|pair| pair[0].artist_id != pair[1].artist_id), "{seed}");
        }
    }

    #[test]
    fn songs_heard_lately_wait_until_the_others_have_played() {
        let songs = library(&[("a", 60), ("b", 60)]);
        let mut heard = Heard::default();
        (0..50).for_each(|id| heard.note(&id.to_string()));
        let mut dealt = songs;
        smart(&mut dealt, None, &heard, &mut Dice(77));
        let order = ids(&dealt);
        assert!(order[..70].iter().all(|id| *id >= 50));
        assert!(order[70..90].iter().all(|id| *id < 20));
        assert!(order[90..].iter().all(|id| (20..50).contains(id)));
    }

    #[test]
    fn it_is_different_each_time_and_copes_with_odd_lists() {
        let mut dice = Dice(5);
        let songs = library(&[("a", 20), ("b", 20)]);
        let mut deal = || {
            let mut dealt = songs.clone();
            smart(&mut dealt, None, &Heard::default(), &mut dice);
            ids(&dealt)
        };
        assert_ne!(deal(), deal());
        for list in [library(&[]), library(&[("a", 1)]), library(&[("a", 9)]), library(&[("", 9)])] {
            let mut dealt = list.clone();
            smart(&mut dealt, None, &Heard::default(), &mut dice);
            assert_eq!(dealt.len(), list.len());
        }
    }

    #[test]
    fn a_huge_playlist_is_dealt_in_a_blink() {
        let mut songs: Vec<Item> = (0..20_000).map(|id| song(id, &(id * id % 900).to_string())).collect();
        let started = std::time::Instant::now();
        smart(&mut songs, None, &Heard::default(), &mut Dice(3));
        assert!(started.elapsed() < std::time::Duration::from_secs(1), "{:?}", started.elapsed());
        println!("{:?}", started.elapsed());
    }
}
