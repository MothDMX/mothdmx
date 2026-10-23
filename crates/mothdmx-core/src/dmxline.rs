//! Moving lights along the DMX line: where a light dropped at an address lands and which lights move along to make
//! room for it (`place`), and every light right after the one before (`close_gaps`).
//!
//! Lights that already share addresses are left sharing them unless a move pushes into them.

/// Channels in a universe.
pub const CHANNELS: usize = 512;

/// A light's channels on one universe: its start address (1-based) and how many channels it uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Block {
    pub id: u32,
    pub start: usize,
    pub len: usize,
}

impl Block {
    pub fn new(id: u32, start: usize, len: usize) -> Self {
        Self { id, start: start.max(1), len: len.max(1) }
    }

    /// Its last channel.
    pub fn end(&self) -> usize {
        self.start + self.len - 1
    }

    /// Twice its middle (whole numbers for lights with an even number of channels).
    fn mid2(&self) -> usize {
        2 * self.start + self.len - 1
    }

    fn hits(&self, start: usize, len: usize) -> bool {
        self.start < start + len && start <= self.end()
    }
}

/// Where a dropped light lands and the lights that move to make room for it (their new start addresses).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub start: usize,
    pub moved: Vec<(u32, usize)>,
}

/// A light of `len` channels dropped at `want` among `others` (the lights on that universe, without it). Lights
/// whose middle is left of the dropped light's stay where they are: when it lands on one of them it slides on to
/// just after it. The lights to the right move along as far as they have to. When that runs past channel 512 the
/// dropped light goes back as far as needed, moving the lights on its left the other way. None: no room.
pub fn place(others: &[Block], len: usize, want: usize) -> Option<Placed> {
    let len = len.max(1);
    if len > CHANNELS {
        return None;
    }
    let mut s = want.clamp(1, CHANNELS - len + 1);
    let mid = 2 * s + len - 1;
    let mut left: Vec<Block> = others.iter().copied().filter(|b| b.mid2() < mid).collect();
    let mut right: Vec<Block> = others.iter().copied().filter(|b| b.mid2() >= mid).collect();
    left.sort_by_key(|b| (b.end(), b.start));
    right.sort_by_key(|b| (b.start, b.end()));
    // slide on past the lights on the left it lands on
    while let Some(b) = left.iter().find(|b| b.hits(s, len)) {
        s = b.end() + 1;
    }
    let mut moved = Vec::new();
    let mut end = push_right(&right, s + len, &mut moved);
    if end > CHANNELS || s + len - 1 > CHANNELS {
        // no room on the right: back as far as needed, the lights on the left making room the other way
        let over = end.max(s + len - 1) - CHANNELS;
        if over >= s {
            return None;
        }
        s -= over;
        moved.clear();
        end = push_right(&right, s + len, &mut moved);
        if end > CHANNELS || !push_left(&left, s, &mut moved) {
            return None;
        }
    }
    Some(Placed { start: s, moved })
}

/// The lights (sorted by start) in the way of channels up to `from` move on; returns the last channel used.
fn push_right(blocks: &[Block], from: usize, moved: &mut Vec<(u32, usize)>) -> usize {
    let mut cursor = from;
    let mut last = from - 1;
    for b in blocks {
        if b.start < cursor {
            moved.push((b.id, cursor));
            cursor += b.len;
            last = cursor - 1;
        }
    }
    last
}

/// The lights (sorted by end) in the way of channels from `to` on move back; false when they run past channel 1.
fn push_left(blocks: &[Block], to: usize, moved: &mut Vec<(u32, usize)>) -> bool {
    // the last channel a light may use (0 = none left)
    let mut room = to - 1;
    for b in blocks.iter().rev() {
        if b.end() > room {
            if b.len > room {
                return false;
            }
            let start = room + 1 - b.len;
            moved.push((b.id, start));
            room = start - 1;
        }
    }
    true
}

/// Every light right after the one before, from channel 1, in the order of their addresses (lights sharing
/// addresses get their own). Returns the lights that move and where to; None when they don't all fit.
pub fn close_gaps(blocks: &[Block]) -> Option<Vec<(u32, usize)>> {
    let mut order: Vec<Block> = blocks.to_vec();
    order.sort_by_key(|b| (b.start, b.end()));
    let mut cursor = 1;
    let mut moved = Vec::new();
    for b in order {
        if cursor + b.len - 1 > CHANNELS {
            return None;
        }
        if b.start != cursor {
            moved.push((b.id, cursor));
        }
        cursor += b.len;
    }
    Some(moved)
}

/// `blocks` with the moves made.
pub fn apply(blocks: &[Block], moved: &[(u32, usize)]) -> Vec<Block> {
    blocks
        .iter()
        .map(|b| match moved.iter().find(|m| m.0 == b.id) {
            Some(&(_, start)) => Block { start, ..*b },
            None => *b,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn b(id: u32, start: usize, len: usize) -> Block {
        Block::new(id, start, len)
    }

    #[test]
    fn a_free_spot_moves_no_one() {
        let others = [b(1, 1, 12), b(2, 13, 8)];
        assert_eq!(place(&others, 7, 40), Some(Placed { start: 40, moved: vec![] }));
    }

    #[test]
    fn landing_on_the_right_half_of_a_light_goes_after_it() {
        let others = [b(1, 1, 12), b(2, 13, 8)];
        // its middle is right of light 1's: it slides on to 13 and pushes light 2 along
        let p = place(&others, 7, 9).unwrap();
        assert_eq!(p.start, 13);
        assert_eq!(p.moved, vec![(2, 20)]);
    }

    #[test]
    fn landing_on_the_left_half_pushes_the_light_along() {
        let others = [b(1, 1, 12), b(2, 13, 8), b(3, 30, 8)];
        let p = place(&others, 7, 1).unwrap();
        assert_eq!(p.start, 1);
        // 1 goes to 8..19, 2 to 20..27, 3 had room already
        assert_eq!(p.moved, vec![(1, 8), (2, 20)]);
    }

    #[test]
    fn lights_that_share_addresses_keep_sharing_unless_pushed() {
        let others = [b(1, 100, 8), b(2, 100, 8)];
        assert_eq!(place(&others, 4, 10).unwrap().moved, vec![]);
        let p = place(&others, 4, 98).unwrap();
        assert_eq!(p.start, 98);
        assert_eq!(p.moved, vec![(1, 102), (2, 110)]);
    }

    #[test]
    fn at_the_end_of_the_line_the_lights_on_the_left_make_room() {
        let others = [b(1, 490, 10), b(2, 505, 8)];
        let p = place(&others, 12, 500).unwrap();
        assert!(p.start + 12 - 1 <= CHANNELS);
        let all = apply(&others, &p.moved);
        let mut used = vec![false; CHANNELS + 1];
        for x in all.iter().chain([&b(0, p.start, 12)]) {
            assert!(x.start >= 1 && x.end() <= CHANNELS);
            for c in x.start..=x.end() {
                assert!(!used[c], "channel {c} used twice");
                used[c] = true;
            }
        }
    }

    #[test]
    fn a_full_universe_has_no_room() {
        let others = [b(1, 1, 256), b(2, 257, 256)];
        assert_eq!(place(&others, 1, 100), None);
        assert_eq!(place(&[], 513, 1), None);
    }

    #[test]
    fn closing_the_gaps_keeps_the_order() {
        let blocks = [b(1, 30, 8), b(2, 1, 12), b(3, 30, 8), b(4, 13, 4)];
        let moved = close_gaps(&blocks).unwrap();
        let all = apply(&blocks, &moved);
        let at = |id| all.iter().find(|x| x.id == id).unwrap().start;
        assert_eq!((at(2), at(4), at(1), at(3)), (1, 13, 17, 25));
        assert!(!moved.iter().any(|m| m.0 == 2 || m.0 == 4));
        assert_eq!(close_gaps(&[b(1, 1, 300), b(2, 1, 300)]), None);
    }

    #[test]
    fn nothing_ever_lands_off_the_line() {
        // every drop on a busy line: in range, and no new sharing
        let others = [b(1, 1, 12), b(2, 13, 8), b(3, 21, 8), b(4, 40, 16), b(5, 480, 20), b(6, 503, 10)];
        for want in 1..=CHANNELS {
            for len in [1, 7, 12, 40] {
                let p = place(&others, len, want).unwrap();
                let all = apply(&others, &p.moved);
                let mut used = vec![false; CHANNELS + 1];
                for x in all.iter().chain([&b(0, p.start, len)]) {
                    assert!(x.start >= 1 && x.end() <= CHANNELS, "{want} {len}: {x:?}");
                    for c in x.start..=x.end() {
                        assert!(!used[c], "{want} {len}: channel {c} used twice");
                        used[c] = true;
                    }
                }
            }
        }
    }
}
