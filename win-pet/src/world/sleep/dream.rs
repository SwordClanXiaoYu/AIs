// SPDX-License-Identifier: GPL-3.0-only
//! A sleeping pet can shift its weight without vacating its bed or waking a neighbour.
use super::{World, PI};

const LENGTH: f64 = 4100.;
#[derive(Clone, Copy, Debug)]
pub(super) struct Dream {
    next: f64,
    turned: bool,
    active: Option<Turn>,
}
#[derive(Clone, Copy, Debug)]
struct Turn {
    at: f64,
    side: f32,
    friend: Option<usize>,
}
impl Dream {
    pub(super) fn new(next: f64) -> Self {
        Self {
            next,
            turned: false,
            active: None,
        }
    }
    pub(super) fn symbol(self, now: f64) -> Option<&'static str> {
        let turn = self.active?;
        (turn.friend.is_some() && (1850. ..2950.).contains(&(now - turn.at))).then_some("heart")
    }
}

impl World {
    fn pillow_neighbour(&self, id: usize, j: usize) -> bool {
        let (a, b) = (&self.mascots[id], &self.mascots[j]);
        let (Some(n), Some(o)) = (a.nap, b.nap) else {
            return false;
        };
        id != j
            && o.settled(self.now_ms)
            && n.bed.row == o.bed.row
            && (o.bed.x - n.bed.x).abs() <= 15.5 * self.px as f32
            && b.pat.is_none()
    }
    pub(super) fn update_dreams(&mut self) {
        let now = self.now_ms;
        for id in 0..self.mascots.len() {
            let Some(n) = self.mascots[id].nap else {
                continue;
            };
            let ready = n.settled(now) && self.mascots[id].pat.is_none();
            let mut d = n.dream;
            if let Some(turn) = d.active {
                let elapsed = now - turn.at;
                if !ready
                    || elapsed >= LENGTH
                    || turn.friend.is_some_and(|j| !self.pillow_neighbour(id, j))
                {
                    d.turned ^= elapsed >= 900.;
                    d.active = None;
                } else {
                    continue;
                }
            } else if ready && now >= d.next && n.wake - now > LENGTH {
                // Stagger nearby turns even when several beds were occupied at once.
                if self
                    .mascots
                    .iter()
                    .any(|m| m.nap.is_some_and(|other| other.dream.active.is_some()))
                {
                    d.next = now + self.rng.range(5000., 14000.) as f64;
                } else {
                    let prefer_left = self.rng.f32() < 0.5;
                    let friend = (0..self.mascots.len())
                        .filter(|&j| self.pillow_neighbour(id, j))
                        .min_by_key(|&j| (self.mascots[j].cx < self.mascots[id].cx) != prefer_left);
                    let left =
                        friend.map_or(prefer_left, |j| self.mascots[j].cx < self.mascots[id].cx);
                    d.active = Some(Turn {
                        at: now,
                        side: if left { -1. } else { 1. },
                        friend,
                    });
                    d.next = now + self.rng.range(48000., 113000.) as f64;
                }
            } else {
                continue;
            }
            self.mascots[id].nap.as_mut().unwrap().dream = d;
        }
    }
    pub(in crate::world) fn dream_pose(&self, id: usize) -> (i32, i32, bool, i32) {
        let Some(n) = self.mascots[id].nap else {
            return (0, 0, false, 0);
        };
        let d = n.dream;
        let Some(turn) = d.active else {
            return (0, 0, d.turned, 0);
        };
        let t = (self.now_ms - turn.at) as f32;
        let arch = (PI * (t / 1800.).clamp(0., 1.)).sin().powi(2);
        let snuggle = (PI * ((t - 1050.) / 3050.).clamp(0., 1.)).sin().powi(2);
        let pulse = (4. * PI * (t - 1050.) / 3050.).sin();
        let px = self.px as f32;
        let height = if self.sleeper_above(id) { 0.45 } else { 1.65 };
        let press = if turn.friend.is_some() { 1.25 } else { 0.45 };
        let lift = height * arch + snuggle * (0.25 + 0.22 * pulse);
        let shift = -1.65 * arch + snuggle * press * (1.25 + 0.4 * pulse);
        (
            (px * lift).round() as i32,
            (turn.side * px * shift).round() as i32,
            d.turned ^ (t >= 900.),
            (turn.side * (arch * 4. + snuggle * 1.25).round()) as i32,
        )
    }
}
