use crate::{RepeatMode, TrackId};

#[derive(Debug, Clone)]
pub struct PlaybackQueue {
    ordered: Vec<TrackId>,
    active: Vec<TrackId>,
    current_index: Option<usize>,
    shuffle: bool,
    repeat: RepeatMode,
    rng_state: u64,
}

impl Default for PlaybackQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl PlaybackQueue {
    pub fn new() -> Self {
        Self {
            ordered: Vec::new(),
            active: Vec::new(),
            current_index: None,
            shuffle: false,
            repeat: RepeatMode::Off,
            rng_state: 0x9E37_79B9_7F4A_7C15,
        }
    }

    pub fn set_seed(&mut self, seed: u64) {
        self.rng_state = if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        };
    }

    pub fn items(&self) -> &[TrackId] {
        &self.active
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current_index
    }

    pub fn current(&self) -> Option<TrackId> {
        self.current_index
            .and_then(|idx| self.active.get(idx).copied())
    }

    pub fn is_empty(&self) -> bool {
        self.active.is_empty()
    }

    pub fn len(&self) -> usize {
        self.active.len()
    }

    pub fn shuffle(&self) -> bool {
        self.shuffle
    }

    pub fn repeat(&self) -> RepeatMode {
        self.repeat
    }

    pub fn set_repeat(&mut self, repeat: RepeatMode) {
        self.repeat = repeat;
    }

    pub fn cycle_repeat(&mut self) -> RepeatMode {
        self.repeat = self.repeat.cycle();
        self.repeat
    }

    /// Replaces the queue with `tracks` and starts at `start_index`.
    pub fn replace(&mut self, tracks: Vec<TrackId>, start_index: usize) -> Option<TrackId> {
        if tracks.is_empty() {
            self.clear();
            return None;
        }
        let clamped_start = start_index.min(tracks.len() - 1);
        self.ordered = tracks;
        if self.shuffle {
            let chosen = self.ordered[clamped_start];
            self.rebuild_shuffled_keeping(Some(chosen));
            self.current_index = Some(0);
        } else {
            self.active = self.ordered.clone();
            self.current_index = Some(clamped_start);
        }
        self.current()
    }

    pub fn clear(&mut self) {
        self.ordered.clear();
        self.active.clear();
        self.current_index = None;
    }

    pub fn toggle_shuffle(&mut self) -> bool {
        self.set_shuffle(!self.shuffle);
        self.shuffle
    }

    pub fn set_shuffle(&mut self, enabled: bool) {
        if self.shuffle == enabled {
            return;
        }
        self.shuffle = enabled;
        let current = self.current();
        if enabled {
            self.rebuild_shuffled_keeping(current);
            self.current_index = if self.active.is_empty() {
                None
            } else {
                Some(0)
            };
        } else {
            self.active = self.ordered.clone();
            self.current_index = current.and_then(|id| self.active.iter().position(|&t| t == id));
        }
    }

    pub fn enqueue(&mut self, track: TrackId) {
        self.ordered.push(track);
        self.active.push(track);
        if self.current_index.is_none() {
            self.current_index = Some(0);
        }
    }

    pub fn play_next(&mut self, track: TrackId) {
        match self.current_index {
            Some(idx) => {
                let insert_at = (idx + 1).min(self.active.len());
                self.active.insert(insert_at, track);
                if let Some(cur_id) = self.current()
                    && let Some(ord_idx) = self.ordered.iter().position(|&t| t == cur_id)
                {
                    self.ordered.insert(ord_idx + 1, track);
                } else {
                    self.ordered.push(track);
                }
            }
            None => {
                self.ordered.push(track);
                self.active.push(track);
                self.current_index = Some(0);
            }
        }
    }

    pub fn remove_at(&mut self, index: usize) -> Option<TrackId> {
        if index >= self.active.len() {
            return None;
        }
        let removed = self.active.remove(index);
        if let Some(ord_idx) = self.ordered.iter().position(|&t| t == removed) {
            self.ordered.remove(ord_idx);
        }
        if self.active.is_empty() {
            self.current_index = None;
        } else if let Some(cur) = self.current_index {
            if index < cur {
                self.current_index = Some(cur - 1);
            } else if index == cur && cur >= self.active.len() {
                self.current_index = Some(self.active.len() - 1);
            }
        }
        Some(removed)
    }

    pub fn move_item(&mut self, from: usize, to: usize) {
        if from >= self.active.len() || to >= self.active.len() || from == to {
            return;
        }
        let item = self.active.remove(from);
        self.active.insert(to, item);
        if !self.shuffle {
            self.ordered = self.active.clone();
        }
        if let Some(cur) = self.current_index {
            self.current_index = Some(if cur == from {
                to
            } else if from < cur && to >= cur {
                cur - 1
            } else if from > cur && to <= cur {
                cur + 1
            } else {
                cur
            });
        }
    }

    pub fn jump_to(&mut self, index: usize) -> Option<TrackId> {
        if index < self.active.len() {
            self.current_index = Some(index);
            self.current()
        } else {
            None
        }
    }

    /// Returns the track that should play next without mutating state (for gapless preloading).
    pub fn peek_next(&self) -> Option<TrackId> {
        let cur = self.current_index?;
        match self.repeat {
            RepeatMode::One => self.active.get(cur).copied(),
            RepeatMode::All => {
                if self.active.is_empty() {
                    None
                } else {
                    Some(self.active[(cur + 1) % self.active.len()])
                }
            }
            RepeatMode::Off => self.active.get(cur + 1).copied(),
        }
    }

    /// Advances to the next track, respecting repeat mode.
    pub fn advance(&mut self) -> Option<TrackId> {
        let cur = self.current_index?;
        match self.repeat {
            RepeatMode::One => self.current(),
            RepeatMode::All => {
                if self.active.is_empty() {
                    None
                } else {
                    self.current_index = Some((cur + 1) % self.active.len());
                    self.current()
                }
            }
            RepeatMode::Off => {
                if cur + 1 < self.active.len() {
                    self.current_index = Some(cur + 1);
                    self.current()
                } else {
                    None
                }
            }
        }
    }

    /// Advances when user presses Next (RepeatMode::One still steps forward on explicit skip).
    pub fn step_next(&mut self) -> Option<TrackId> {
        let cur = self.current_index?;
        if cur + 1 < self.active.len() {
            self.current_index = Some(cur + 1);
            self.current()
        } else if self.repeat == RepeatMode::All && !self.active.is_empty() {
            self.current_index = Some(0);
            self.current()
        } else {
            None
        }
    }

    pub fn step_prev(&mut self) -> Option<TrackId> {
        let cur = self.current_index?;
        if cur > 0 {
            self.current_index = Some(cur - 1);
            self.current()
        } else if self.repeat == RepeatMode::All && !self.active.is_empty() {
            self.current_index = Some(self.active.len() - 1);
            self.current()
        } else {
            self.current()
        }
    }

    fn next_rand(&mut self) -> u64 {
        let mut x = self.rng_state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng_state = x;
        x
    }

    fn rebuild_shuffled_keeping(&mut self, keep_first: Option<TrackId>) {
        self.active = self.ordered.clone();
        if self.active.len() <= 1 {
            return;
        }
        if let Some(first_id) = keep_first
            && let Some(pos) = self.active.iter().position(|&t| t == first_id)
        {
            self.active.swap(0, pos);
        }
        let start = if keep_first.is_some() { 1 } else { 0 };
        for i in (start + 1..self.active.len()).rev() {
            let span = (i - start + 1) as u64;
            let j = start + (self.next_rand() % span) as usize;
            self.active.swap(i, j);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(range: std::ops::RangeInclusive<i64>) -> Vec<TrackId> {
        range.map(TrackId).collect()
    }

    #[test]
    fn ordered_replace_and_advance() {
        let mut q = PlaybackQueue::new();
        assert_eq!(q.replace(ids(1..=3), 1), Some(TrackId(2)));
        assert_eq!(q.peek_next(), Some(TrackId(3)));
        assert_eq!(q.advance(), Some(TrackId(3)));
        assert_eq!(q.peek_next(), None);
        assert_eq!(q.advance(), None);
    }

    #[test]
    fn repeat_modes_behave_correctly() {
        let mut q = PlaybackQueue::new();
        q.replace(ids(1..=2), 1);

        q.set_repeat(RepeatMode::All);
        assert_eq!(q.peek_next(), Some(TrackId(1)));
        assert_eq!(q.advance(), Some(TrackId(1)));

        q.set_repeat(RepeatMode::One);
        assert_eq!(q.peek_next(), Some(TrackId(1)));
        assert_eq!(q.advance(), Some(TrackId(1)));
        assert_eq!(q.step_next(), Some(TrackId(2)));
    }

    #[test]
    fn shuffle_preserves_current_and_unshuffles_cleanly() {
        let mut q = PlaybackQueue::new();
        q.set_seed(42);
        q.replace(ids(1..=8), 4);
        assert_eq!(q.current(), Some(TrackId(5)));

        q.set_shuffle(true);
        assert_eq!(q.current(), Some(TrackId(5)));
        assert_eq!(q.current_index(), Some(0));
        assert_eq!(q.len(), 8);

        q.set_shuffle(false);
        assert_eq!(q.items(), &ids(1..=8));
        assert_eq!(q.current(), Some(TrackId(5)));
        assert_eq!(q.current_index(), Some(4));
    }

    #[test]
    fn play_next_and_remove_adjust_index() {
        let mut q = PlaybackQueue::new();
        q.replace(ids(1..=3), 1);
        q.play_next(TrackId(99));
        assert_eq!(
            q.items(),
            &[TrackId(1), TrackId(2), TrackId(99), TrackId(3)]
        );
        assert_eq!(q.current(), Some(TrackId(2)));

        q.remove_at(0);
        assert_eq!(q.current(), Some(TrackId(2)));
        assert_eq!(q.current_index(), Some(0));
    }

    #[test]
    fn move_item_updates_current_index_and_syncs_ordered() {
        let mut q = PlaybackQueue::new();
        q.replace(ids(1..=4), 1); // current = TrackId(2) @ idx 1
        // Move item after current before current (3 -> 0)
        q.move_item(3, 0);
        assert_eq!(q.items(), &[TrackId(4), TrackId(1), TrackId(2), TrackId(3)]);
        assert_eq!(q.current(), Some(TrackId(2)));
        assert_eq!(q.current_index(), Some(2));

        // Move playing item itself (2 -> 0)
        q.move_item(2, 0);
        assert_eq!(q.items(), &[TrackId(2), TrackId(4), TrackId(1), TrackId(3)]);
        assert_eq!(q.current(), Some(TrackId(2)));
        assert_eq!(q.current_index(), Some(0));

        // Shuffle on & off retains user-reordered base order
        q.set_seed(7);
        q.set_shuffle(true);
        q.set_shuffle(false);
        assert_eq!(q.items(), &[TrackId(2), TrackId(4), TrackId(1), TrackId(3)]);
        assert_eq!(q.current_index(), Some(0));
    }
}
