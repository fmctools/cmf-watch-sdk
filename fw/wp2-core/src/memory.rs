//! Memory service framing and admission policy for one additional app arena.
use crate::heap::SLACK;

pub const OP: u8 = 0x1d;
pub const VERSION: u8 = 1;
pub const ALIGN: u32 = 64;
pub const RECORD_LEN: usize = 24;
pub const PAYLOAD: u8 = (RECORD_LEN - 4) as u8;

// Provisional headroom for the shared RES/FB heap. The stock face picker has
// requested a single 651,548-byte block (docs/recon.md).
pub const STOCK_MIN_FREE: u32 = 1024 * 1024;
pub const STOCK_MIN_LARGEST: u32 = 640 * 1024;

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Caps,
    Stats,
    Take { min: u32, preferred: u32 },
    Release(u32),
}

pub fn word(buf: &[u8], index: usize) -> u32 {
    let at = 8 + 4 * index;
    u32::from_le_bytes(buf[at..at + 4].try_into().unwrap())
}

pub fn request(buf: &[u8]) -> Option<Command> {
    if buf.len() != RECORD_LEN
        || buf[..4] != [OP, PAYLOAD, 0, 0]
        || buf[5..8] != [VERSION, 0, 0]
        || buf[16..].iter().any(|&b| b != 0)
    {
        return None;
    }
    let a = word(buf, 0);
    let b = word(buf, 1);
    match (buf[4], a, b) {
        (0, 0, 0) => Some(Command::Caps),
        (1, 0, 0) => Some(Command::Stats),
        (2, min, preferred) if min != 0 && min <= preferred => {
            Some(Command::Take { min, preferred })
        }
        (3, token, 0) if token != 0 => Some(Command::Release(token)),
        _ => None,
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct HeapSnapshot {
    pub free: u32,
    pub largest: u32,
    pub second_largest: u32,
}

impl HeapSnapshot {
    pub fn keeps_stock_reserve(&self) -> bool {
        self.free >= STOCK_MIN_FREE && self.largest >= STOCK_MIN_LARGEST
    }

    pub fn grantable(&self, align: u32) -> u32 {
        // With two reserve-sized holes, an allocation can affect at most one.
        // Otherwise preserve enough space in the largest hole for the reserve
        // even if alignment splits what is left into two separate fragments.
        let room = if self.second_largest >= STOCK_MIN_LARGEST {
            self.largest
        } else {
            self.largest.saturating_sub(2 * STOCK_MIN_LARGEST)
        };
        room.min(self.free.saturating_sub(STOCK_MIN_FREE))
            .saturating_sub(SLACK.saturating_add(align))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_single_large_hole_preserves_the_reserve_even_after_a_split() {
        let extra = SLACK + ALIGN;
        let heap = HeapSnapshot {
            free: 2 * STOCK_MIN_LARGEST + 32 * 1024 + extra,
            largest: 2 * STOCK_MIN_LARGEST + 32 * 1024 + extra,
            second_largest: 0,
        };
        assert_eq!(heap.grantable(ALIGN), 32 * 1024);
    }

    #[test]
    fn with_two_large_holes_the_total_free_floor_can_be_the_limit() {
        let extra = SLACK + ALIGN;
        let mut heap = HeapSnapshot {
            free: 2 * STOCK_MIN_LARGEST,
            largest: STOCK_MIN_LARGEST,
            second_largest: STOCK_MIN_LARGEST,
        };
        assert_eq!(heap.grantable(ALIGN), heap.free - STOCK_MIN_FREE - extra);
        heap.second_largest -= 1;
        assert_eq!(heap.grantable(ALIGN), 0);
    }

    #[test]
    fn take_validates_the_range_padding_and_version() {
        let mut b = [0; RECORD_LEN];
        b[..8].copy_from_slice(&[OP, PAYLOAD, 0, 0, 2, VERSION, 0, 0]);
        b[8..12].copy_from_slice(&10u32.to_le_bytes());
        b[12..16].copy_from_slice(&16u32.to_le_bytes());
        assert_eq!(
            request(&b),
            Some(Command::Take {
                min: 10,
                preferred: 16
            })
        );
        b[16] = 1;
        assert_eq!(request(&b), None);
        b[16] = 0;
        b[12] = 9;
        assert_eq!(request(&b), None);
        b[12] = 16;
        b[5] = 2;
        assert_eq!(request(&b), None);
    }
}
