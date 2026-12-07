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

    pub fn enqueue_batch(&mut self, tracks: &[TrackId]) {
        if tracks.is_empty() {
            return;
        }
        self.ordered.extend_from_slice(tracks);
        self.active.extend_from_slice(tracks);
        if self.current_index.is_none() {
            self.current_index = Some(0);
        }
    }

    pub fn play_next(&mut self, track: TrackId) {
        self.play_next_batch(&[track]);
    }

    pub fn play_next_batch(&mut self, tracks: &[TrackId]) {
        if tracks.is_empty() {
            return;
        }
        match self.current_index {
            Some(idx) => {
                let insert_at = (idx + 1).min(self.active.len());
                self.active
                    .splice(insert_at..insert_at, tracks.iter().copied());
                if let Some(cur_id) = self.current()
                    && let Some(ord_idx) = self.ordered.iter().position(|&t| t == cur_id)
                {
                    self.ordered
                        .splice((ord_idx + 1)..(ord_idx + 1), tracks.iter().copied());
                } else {
                    self.ordered.extend_from_slice(tracks);
                }
            }
            None => {
                self.ordered.extend_from_slice(tracks);
                self.active.extend_from_slice(tracks);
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

    pub fn insert_batch_at(&mut self, index: usize, tracks: &[TrackId]) {
        if tracks.is_empty() {
            return;
        }
        let clamped = index.min(self.active.len());
        self.active.splice(clamped..clamped, tracks.iter().copied());
        if let Some(cur) = self.current_index {
            if cur >= clamped {
                self.current_index = Some(cur + tracks.len());
            }
        } else {
            self.current_index = Some(0);
        }
        if !self.shuffle {
            self.ordered = self.active.clone();
        } else {
            let ord_pos = clamped.min(self.ordered.len());
            self.ordered
                .splice(ord_pos..ord_pos, tracks.iter().copied());
        }
    }

    pub fn upcoming_count(&self) -> usize {
        match self.current_index {
            Some(cur) if cur + 1 < self.active.len() => self.active.len() - (cur + 1),
            Some(_) => 0,
            None => self.active.len(),
        }
    }

    pub fn duplicate_count(&self) -> usize {
        let mut seen = std::collections::HashSet::with_capacity(self.active.len());
        let mut dups = 0usize;
        for &id in &self.active {
            if !seen.insert(id) {
                dups += 1;
            }
        }
        dups
    }

    pub fn clear_upcoming(&mut self) -> usize {
        match self.current_index {
            Some(cur) if cur + 1 < self.active.len() => {
                let removed = self.active.len() - (cur + 1);
                self.active.truncate(cur + 1);
                if !self.shuffle {
                    self.ordered = self.active.clone();
                } else {
                    let keep: std::collections::HashSet<TrackId> =
                        self.active.iter().copied().collect();
                    self.ordered.retain(|id| keep.contains(id));
                }
                removed
            }
            Some(_) => 0,
            None => {
                let removed = self.active.len();
                self.clear();
                removed
            }
        }
    }

    pub fn shuffle_remaining(&mut self) -> bool {
        let start = match self.current_index {
            Some(cur) => cur + 1,
            None => 0,
        };
        if start + 1 >= self.active.len() {
            return false;
        }
        for i in (start + 1..self.active.len()).rev() {
            let span = (i - start + 1) as u64;
            let j = start + (self.next_rand() % span) as usize;
            self.active.swap(i, j);
        }
        if !self.shuffle {
            self.ordered = self.active.clone();
        }
        true
    }

    pub fn deduplicate(&mut self) -> usize {
        if self.active.len() <= 1 {
            return 0;
        }
        let cur_idx = self.current_index;
        let cur_id = cur_idx.and_then(|i| self.active.get(i).copied());
        let mut seen = std::collections::HashSet::with_capacity(self.active.len());
        if let Some(cid) = cur_id {
            seen.insert(cid);
        }

        let mut new_active = Vec::with_capacity(self.active.len());
        let mut new_cur = None;
        for (idx, &id) in self.active.iter().enumerate() {
            if Some(idx) == cur_idx {
                new_cur = Some(new_active.len());
                new_active.push(id);
            } else if seen.insert(id) {
                new_active.push(id);
            }
        }
        let removed = self.active.len().saturating_sub(new_active.len());
        if removed == 0 {
            return 0;
        }
        self.active = new_active;
        self.current_index = new_cur;

        if !self.shuffle {
            self.ordered = self.active.clone();
        } else {
            let mut ord_seen = std::collections::HashSet::with_capacity(self.ordered.len());
            self.ordered.retain(|id| ord_seen.insert(*id));
        }
        removed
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

    #[test]
    fn batch_play_next_and_enqueue_preserve_order() {
        let mut q = PlaybackQueue::new();
        q.replace(ids(1..=4), 1); // current = TrackId(2) @ idx 1
        q.play_next_batch(&[TrackId(10), TrackId(11), TrackId(12)]);
        assert_eq!(
            q.items(),
            &[
                TrackId(1),
                TrackId(2),
                TrackId(10),
                TrackId(11),
                TrackId(12),
                TrackId(3),
                TrackId(4),
            ]
        );
        q.enqueue_batch(&[TrackId(20), TrackId(21)]);
        assert_eq!(
            q.items(),
            &[
                TrackId(1),
                TrackId(2),
                TrackId(10),
                TrackId(11),
                TrackId(12),
                TrackId(3),
                TrackId(4),
                TrackId(20),
                TrackId(21),
            ]
        );

        let mut empty_q = PlaybackQueue::new();
        empty_q.play_next_batch(&[TrackId(7), TrackId(8)]);
        assert_eq!(empty_q.items(), &[TrackId(7), TrackId(8)]);
        assert_eq!(empty_q.current(), Some(TrackId(7)));
    }

    #[test]
    fn insert_batch_clear_upcoming_shuffle_remaining_and_deduplicate_work() {
        let mut q = PlaybackQueue::new();
        q.set_seed(12345);
        q.replace(ids(1..=5), 1); // current = TrackId(2) @ idx 1

        // Insert before current shifts current_index
        q.insert_batch_at(1, &[TrackId(90), TrackId(91)]);
        assert_eq!(q.current(), Some(TrackId(2)));
        assert_eq!(q.current_index(), Some(3));
        assert_eq!(q.upcoming_count(), 3);

        // Shuffle remaining leaves 0..=3 intact
        let prefix_before = q.items()[..=3].to_vec();
        assert!(q.shuffle_remaining());
        assert_eq!(&q.items()[..=3], prefix_before.as_slice());
        assert_eq!(q.current(), Some(TrackId(2)));

        // Add duplicates before and after current, then deduplicate keeping current
        q.insert_batch_at(0, &[TrackId(2), TrackId(90)]);
        q.enqueue_batch(&[TrackId(91), TrackId(2)]);
        assert!(q.duplicate_count() >= 4);
        let removed = q.deduplicate();
        assert!(removed >= 4);
        assert_eq!(q.duplicate_count(), 0);
        assert_eq!(q.current(), Some(TrackId(2)));

        // Clear upcoming keeps history + current
        let cur_idx = q.current_index().unwrap();
        let expected_rm = q.len() - (cur_idx + 1);
        assert_eq!(q.clear_upcoming(), expected_rm);
        assert_eq!(q.upcoming_count(), 0);
        assert_eq!(q.current(), Some(TrackId(2)));
    }
}
