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
// Kept out of a TAKE offer for loader buffers allocated while the arena is
// held: audio ring 6 KiB, media OUT 512 B, storage scan ~11 KiB, their
// allocator overhead and a couple of 12 KiB menu thumbnails.
pub const SERVICE_HEADROOM: u32 = 48 * 1024;

// JHeap searches for this exact payload from the end of the free list.
const FRAMEBUFFER_BYTES: u32 = (crate::gfx::W * crate::gfx::H * 2) as u32;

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
    stock_blocks: u32,
    largest_before_stock: u32,
    largest_after_stock: u32,
}

impl HeapSnapshot {
    pub fn new(free: u32) -> Self {
        Self {
            free,
            ..Self::default()
        }
    }

    /// Record a free block in the order JHeap searches the list.
    pub fn record_block(&mut self, size: u32) {
        self.largest = self.largest.max(size);
        if size >= STOCK_MIN_LARGEST {
            self.stock_blocks += 1;
        } else if self.stock_blocks == 0 {
            self.largest_before_stock = self.largest_before_stock.max(size);
        } else {
            self.largest_after_stock = self.largest_after_stock.max(size);
        }
    }

    pub fn keeps_stock_reserve(&self) -> bool {
        self.free >= STOCK_MIN_FREE && self.largest >= STOCK_MIN_LARGEST
    }

    /// `keep` is extra total-free headroom left above the stock floor.
    pub fn grantable(&self, max_bytes: u32, align: u32, keep: u32) -> u32 {
        let overhead = SLACK.saturating_add(align);
        let free_room = self
            .free
            .saturating_sub(STOCK_MIN_FREE)
            .saturating_sub(keep)
            .saturating_sub(overhead);
        let budget = max_bytes.min(free_room);
        match self.stock_blocks {
            0 => return 0,
            1 => {}
            _ => return budget.min(self.largest.saturating_sub(overhead)),
        }

        // With a single reserve-sized block, first fit can use an earlier
        // hole, or split the reserve block while leaving enough of it free.
        let reserve_room = self.largest - STOCK_MIN_LARGEST;
        let earlier_room = reserve_room.max(self.largest_before_stock);
        let first_fit = budget.min(earlier_room.saturating_sub(overhead));
        if budget < FRAMEBUFFER_BYTES || first_fit > FRAMEBUFFER_BYTES {
            return first_fit;
        }

        // The exact framebuffer size uses the last fitting block instead.
        let last_fit = reserve_room.max(self.largest_after_stock).saturating_sub(overhead);
        if last_fit >= FRAMEBUFFER_BYTES {
            FRAMEBUFFER_BYTES
        } else {
            first_fit.min(FRAMEBUFFER_BYTES - 1)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot(blocks: &[u32]) -> HeapSnapshot {
        let mut heap = HeapSnapshot::new(blocks.iter().sum());
        for &size in blocks {
            heap.record_block(size);
        }
        heap
    }

    #[test]
    fn a_single_large_hole_respects_the_total_free_floor() {
        let extra = SLACK + ALIGN;
        let heap = snapshot(&[STOCK_MIN_FREE + 32 * 1024 + extra]);
        assert_eq!(heap.grantable(u32::MAX, ALIGN, 0), 32 * 1024);
    }

    #[test]
    fn fragmentation_limits_the_offer_without_reserving_the_largest_hole_twice() {
        // Free holes of 1152, 512 and 128 KiB. Only the first can hold the
        // stock's large allocation. The other holes still count toward free.
        let heap = snapshot(&[1152 * 1024, 512 * 1024, 128 * 1024]);
        assert_eq!(heap.grantable(u32::MAX, ALIGN, 0), 512 * 1024 - SLACK - ALIGN);
    }

    #[test]
    fn fragmentation_can_leave_an_earlier_hole_available_for_the_arena() {
        let (small, reserve) = (600 * 1024, 660 * 1024);
        let heap = snapshot(&[small, reserve]);
        assert_eq!(
            heap.grantable(u32::MAX, ALIGN, 0),
            (600 + 660 - 1024) * 1024 - SLACK - ALIGN
        );
        assert_eq!(heap.grantable(128 * 1024, ALIGN, 0), 128 * 1024);

        let reversed = snapshot(&[reserve, small]);
        assert_eq!(
            reversed.grantable(128 * 1024, ALIGN, 0),
            20 * 1024 - SLACK - ALIGN
        );
    }

    #[test]
    fn exact_framebuffer_size_uses_the_later_hole() {
        let early = snapshot(&[600 * 1024, 660 * 1024, 256 * 1024]);
        assert_eq!(early.grantable(FRAMEBUFFER_BYTES, ALIGN, 0), FRAMEBUFFER_BYTES - 1);
        assert_eq!(early.grantable(FRAMEBUFFER_BYTES + 1, ALIGN, 0), FRAMEBUFFER_BYTES + 1);

        let late = snapshot(&[256 * 1024, 660 * 1024, 600 * 1024]);
        assert_eq!(late.grantable(FRAMEBUFFER_BYTES, ALIGN, 0), FRAMEBUFFER_BYTES);
    }

    #[test]
    fn headroom_comes_out_of_the_total_free_room_only() {
        let extra = SLACK + ALIGN;
        let heap = snapshot(&[STOCK_MIN_FREE + 64 * 1024 + extra]);
        assert_eq!(heap.grantable(u32::MAX, ALIGN, SERVICE_HEADROOM), 64 * 1024 - SERVICE_HEADROOM);
        assert_eq!(heap.grantable(u32::MAX, ALIGN, 128 * 1024), 0);
    }

    #[test]
    fn total_free_alone_cannot_cover_the_reserve() {
        let heap = snapshot(&[512 * 1024, 512 * 1024, 384 * 1024]);
        assert!(!heap.keeps_stock_reserve());
        assert_eq!(heap.grantable(u32::MAX, ALIGN, 0), 0);
    }

    #[test]
    fn with_two_large_holes_the_total_free_floor_can_be_the_limit() {
        let extra = SLACK + ALIGN;
        let heap = snapshot(&[STOCK_MIN_LARGEST; 2]);
        assert_eq!(heap.grantable(u32::MAX, ALIGN, 0), heap.free - STOCK_MIN_FREE - extra);
        let heap = snapshot(&[STOCK_MIN_LARGEST, STOCK_MIN_LARGEST - 1]);
        assert_eq!(heap.grantable(u32::MAX, ALIGN, 0), 0);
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
