// SPDX-License-Identifier: GPL-3.0-only
//! Physical contact comes from the painted body, before tools or food are drawn.
//! A sparse set of vertical probes is enough for these integer pixel sprites.
use super::World;

const WIDTH: usize = 16;
#[derive(Clone, Copy)]
pub(super) struct Profile {
    head: [i16; WIDTH],
    foot: [i16; WIDTH],
}

impl Profile {
    pub(super) fn measure(buf: &[u32], px: i32, sprout: bool) -> Self {
        let mut shape = Self {
            head: [i16::MAX; WIDTH],
            foot: [0; WIDTH],
        };
        let p = px as usize;
        let n = 34 * p;
        for column in 0..WIDTH {
            let x = (9 + column) * p + p / 2;
            // Start at the feet. A detached heart or a star is never a support.
            let mut air = 0;
            for y in (15 * p..33 * p).rev() {
                if buf[y * n + x] >> 24 > 128 {
                    if shape.foot[column] == 0 {
                        shape.foot[column] = (y + 1) as i16;
                    }
                    shape.head[column] = y as i16;
                    air = 0;
                } else if shape.foot[column] > 0 {
                    air += 1;
                    if air > p * if sprout { 3 } else { 1 } {
                        break;
                    }
                }
            }
        }
        shape
    }

    fn contains(&self, x: i32, y: i32, px: i32) -> bool {
        let col = (x / px - 9) as usize;
        col < WIDTH && (self.head[col] as i32..self.foot[col] as i32).contains(&y)
    }

    /// Place at least two grid columns in contact. An isolated ear tip or
    /// a single stray pixel must not hold up an entire pile.
    pub(super) fn support(self, upper: Self, dx: i32, px: i32) -> Option<i32> {
        let shift = (dx as f32 / px as f32).round() as i32;
        let (mut first, mut second) = (0, 0);
        for (x, &head) in self.head.iter().enumerate() {
            let Some(&foot) = upper.foot.get((x as i32 - shift) as usize) else {
                continue;
            };
            let d = foot as i32 - head as i32;
            if d >= first {
                second = first;
                first = d;
            } else if d > second {
                second = d;
            }
        }
        (first > 0).then_some(if second > 0 { second } else { first })
    }
}
impl World {
    /// A mitt, flying star or tool drawn over the next pet is not its owner’s body.
    pub(crate) fn body_at(&self, id: usize, x: i32, y: i32) -> bool {
        self.mascots[id]
            .contact
            .is_none_or(|c| c.contains(x, y, self.px))
    }

    pub(super) fn align_towers(&mut self) {
        let mut moved = false;
        for id in 0..self.mascots.len() {
            let Some(base) = self.mascots[id].stacked_on else {
                self.mascots[id].rise = None;
                continue;
            };
            let Some((lower, upper)) = self.mascots[base].contact.zip(self.mascots[id].contact)
            else {
                continue;
            };
            let rise = lower.support(upper, 0, self.px);
            if self.mascots[id].rise != rise {
                self.mascots[id].rise = rise;
                moved = true;
            }
        }
        if moved {
            self.sync_stack();
        }
    }
}
