// SPDX-License-Identifier: GPL-3.0-only
//! Each nap belongs to one actor. Other sleepers are spatial neighbours,
//! never a list of actors sharing a wake-up event.
use super::{State, World};
use crate::detector::Activity;
use std::f32::consts::PI;

// Distances are in mascot grid cells, independent of Windows DPI.
const ROW: f32 = 6.5;
const GAP: f32 = 14.;
const LEAN: f32 = 14.;
const MAX_ROW: u8 = 2;
#[derive(Clone, Copy, Debug, PartialEq)]
struct Bed {
    x: f32,
    row: u8,
}
impl Bed {
    fn floor(x: f32) -> Self {
        Self { x, row: 0 }
    }
    fn height(self, px: f32) -> f32 {
        self.row as f32 * ROW * px
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Motion {
    Approach, // Walk to the spot and hop up if needed.
    Settle,   // Already asleep. Slide down without opening the eyes.
    Leave,
}
#[derive(Clone, Copy, Debug)]
pub(super) struct Nap {
    bed: Bed,
    from_x: f32,
    from_y: f32,
    start: f64,
    travel: f64,
    motion: Motion,
    wake: f64,
    phase: f32,
    dream: dream::Dream,
    cuddle: bool,
}
impl Nap {
    pub(super) fn floor_reservation(self) -> Option<f32> {
        (self.bed.row == 0).then_some(self.bed.x)
    }

    fn progress(self, now: f64) -> f32 {
        ((now - self.start) / self.travel).clamp(0., 1.) as f32
    }
    fn reserved(self) -> bool {
        self.motion != Motion::Leave
    }
    pub(super) fn resting(self, now: f64) -> bool {
        self.motion == Motion::Settle
            || self.motion == Motion::Approach && now >= self.start + self.travel
    }
    fn settled(self, now: f64) -> bool {
        self.reserved() && now >= self.start + self.travel
    }
    pub(super) fn depth(self, now: f64) -> i32 {
        if self.resting(now) {
            2 - self.bed.row as i32
        } else {
            -1
        }
    }
    pub(super) fn pose(self, now: f64) -> (&'static str, i32, i32, i32) {
        let t = self.progress(now);
        if self.resting(now) {
            // The atlas already tucks the paws and closes the eyes.
            return ("sleep", 0, 0, 0);
        }
        if self.motion == Motion::Leave {
            return (if t < 0.22 { "stretch" } else { "walk" }, 0, 0, 0);
        }
        if now < self.start || t < 0.18 {
            return ("idle", 0, 0, 0);
        }
        if self.bed.row > 0 && (0.5..0.9).contains(&t) {
            return ("happy", 0, 0, 0);
        }
        if t > 0.78 || (self.bed.x - self.from_x).abs() < 1. {
            ("yawn", 0, 0, 0)
        } else {
            ("walk", 0, 0, 0)
        }
    }
    fn position(self, now: f64, px: f32) -> (f32, f32) {
        let t = self.progress(now);
        let walk = match self.motion {
            Motion::Approach => ((t - 0.18) / 0.68).clamp(0., 1.),
            // Slide clear of a neighbour while still above it. Arrive over
            // the open bed just before the first soft contact at t=0.70.
            Motion::Settle => (t / 0.66).min(1.),
            Motion::Leave => t,
        };
        let u = walk * walk * (3. - 2. * walk);
        let y = -self.bed.height(px);
        let x = self.from_x + (self.bed.x - self.from_x) * u;
        let dy = match self.motion {
            Motion::Approach => {
                let f = ((t - 0.45) / 0.55).clamp(0., 1.);
                let bounce = (f * PI).sin() * 3. * px;
                self.from_y * (1. - u) + y * f - if self.bed.row > 0 { bounce } else { 0. }
            }
            Motion::Settle => {
                // A short gravity-led slide, a soft contact, then a small rebound.
                let f = (t / 0.7).min(1.);
                let rebound = if t > 0.7 {
                    ((t - 0.7) * PI / 0.3).sin() * 0.6 * px
                } else {
                    0.
                };
                self.from_y + (y - self.from_y) * f * f - rebound
            }
            Motion::Leave => {
                if t >= 0.63 {
                    return (x, 0.);
                }
                let f = t / 0.63;
                self.from_y * (1. - f * f) - self.from_y.abs().min(2. * px) * (PI * f).sin()
            }
        };
        let breath = if self.resting(now) && !self.cuddle {
            let wave = ((now % 60000.) as f32 * PI / 1500. + self.phase).sin();
            ((wave + 1.) * 0.32 * px).round()
        } else {
            0.
        };
        (x, dy - breath)
    }
}

mod dream;
#[cfg(test)]
mod planner;
#[derive(Clone, Copy, PartialEq)]
enum Visit {
    Passing,
    GentleDrop,
    #[cfg(test)]
    Invited,
}

impl World {
    pub fn sleeping(&self, id: usize) -> bool {
        self.mascots[id].nap.is_some_and(|n| n.resting(self.now_ms))
    }
    pub fn all_sleeping(&self) -> bool {
        !self.mascots.is_empty()
            && self.mascots.iter().all(|m| {
                m.nap.is_some_and(|n| n.settled(self.now_ms))
                    && m.pat.is_none()
                    && m.override_pose.is_none()
                    && !m.dragging
            })
    }
    pub fn moving_to_bed(&self) -> bool {
        self.mascots
            .iter()
            .any(|m| m.nap.is_some_and(|n| !n.settled(self.now_ms)))
    }
    pub(super) fn rest_symbol(&self, id: usize) -> Option<&'static str> {
        let n = self.mascots[id].nap?;
        if let Some(symbol) = n.dream.symbol(self.now_ms) {
            return (!self.sleeper_above(id)).then_some(symbol);
        }
        if !n.resting(self.now_ms) {
            return (n.motion == Motion::Approach
                && n.cuddle
                && self.now_ms >= n.start
                && n.progress(self.now_ms) < 0.22)
                .then_some("heart");
        }
        // Only the highest visible sleeper in a local cluster blows a bubble.
        if self.mascots.iter().any(|m| {
            m.id != id
                && m.nap.is_some_and(|o| {
                    o.resting(self.now_ms)
                        && (o.bed.x - n.bed.x).abs() < self.px as f32 * 18.
                        && (o.bed.row > n.bed.row || o.bed.row == n.bed.row && m.id < id)
                })
        }) {
            return None;
        }
        let tick = (self.now_ms as u64 / 300 + self.mascots[id].phase_off) % 12;
        if self.is_late_night() {
            Some(if tick < 6 {
                "sleepBubble0"
            } else {
                "sleepBubble1"
            })
        } else {
            match tick {
                0..=2 => Some("dozeZ0"),
                3..=5 => Some("dozeZ1"),
                6..=8 => Some("dozeZ2"),
                _ => None,
            }
        }
    }
    pub(super) fn postpone_sleep(&mut self, id: usize) {
        let wait = if self.is_late_night() {
            self.rng.range(75000., 190000.)
        } else {
            self.rng.range(135000., 330000.)
        };
        self.mascots[id].sleep_due = self.now_ms + wait as f64;
    }

    fn bed(&self, id: usize) -> Option<Bed> {
        self.mascots[id].nap.filter(|n| n.reserved()).map(|n| n.bed)
    }

    fn clear_for(&self, id: usize, b: Bed, avoid_awake: bool) -> bool {
        let px = self.px as f32;
        let min_x = self.roam_edge();
        let max_x = self.roam_right();
        b.x >= min_x - 0.01
            && b.x <= max_x + 0.01
            && self.mascots.iter().all(|m| {
                if m.id == id {
                    return true;
                }
                if let Some(other) = self.bed(m.id) {
                    return b.row != other.row || (other.x - b.x).abs() >= px * (GAP - 0.05);
                }
                if !avoid_awake || b.row != 0 || m.dragging || m.ballistic {
                    return true;
                }
                let x = m
                    .nap
                    .map_or(m.return_target_cx.unwrap_or(m.cx), |n| n.bed.x);
                (x - b.x).abs() >= px * super::spacing::MIN_SPACE - 0.1
            })
    }
    // A walker can be passing through a friend or just outside the roam
    // boundary when it gets sleepy. Try the closest free spot on either side.
    fn floor_spot(&self, id: usize, x: f32, avoid_awake: bool) -> Option<Bed> {
        let lo = self.roam_edge();
        let hi = self.roam_right();
        let preferred = Bed::floor(x.clamp(lo, hi));
        if self.clear_for(id, preferred, avoid_awake) {
            return Some(preferred);
        }
        self.mascots
            .iter()
            .filter(|m| m.id != id)
            .flat_map(|m| {
                let bed = self.bed(m.id);
                let pos = m
                    .nap
                    .map_or(m.return_target_cx.unwrap_or(m.cx), |n| n.bed.x);
                let gap = if bed.is_some() {
                    GAP
                } else {
                    super::spacing::MIN_SPACE
                } * self.px as f32;
                [Bed::floor(pos - gap), Bed::floor(pos + gap)]
            })
            .filter(|&b| self.clear_for(id, b, avoid_awake))
            .min_by(|a, b| (a.x - x).abs().total_cmp(&(b.x - x).abs()))
    }

    // An upper sleeper either lies directly on a broad back, or bridges two.
    fn supported(&self, b: Bed) -> bool {
        if b.row == 0 {
            return true;
        }
        let (mut left, mut right) = (false, false);
        for m in &self.mascots {
            let Some(o) = self.bed(m.id) else { continue };
            if o.row + 1 != b.row {
                continue;
            }
            let d = (o.x - b.x) / self.px as f32;
            if d.abs() <= 2.5 {
                return true;
            }
            if d.abs() <= 8.2 {
                if d < 0. {
                    left = true
                } else {
                    right = true
                }
            }
        }
        left && right
    }

    /// Re-evaluate only unsupported beds, bottom to top. A moved sleeper keeps
    /// their original wake deadline, breathing phase and closed-eye sprite.
    fn settle_after_removal(&mut self) {
        let px = self.px as f32;
        for row in 1..=MAX_ROW {
            for id in 0..self.mascots.len() {
                let Some(old) = self.bed(id) else { continue };
                if old.row != row || self.supported(old) {
                    continue;
                }
                let mut best = None;
                let mut score = f32::INFINITY;
                for r in 0..=row {
                    for step in 0..=16 {
                        for sign in [-1., 1.] {
                            let b = Bed {
                                x: old.x + sign * step as f32 * GAP * 0.5 * px,
                                row: r,
                            };
                            let cost = step as f32
                                + if r == row {
                                    2.25
                                } else {
                                    (row - r - 1) as f32 * 0.65
                                };
                            if cost < score && self.supported(b) && self.clear_for(id, b, false) {
                                best = Some(b);
                                score = cost;
                            }
                        }
                    }
                }
                let b = best
                    .or_else(|| self.floor_spot(id, old.x, false))
                    .unwrap_or(Bed::floor(old.x));
                let m = &mut self.mascots[id];
                let n = m.nap.as_mut().unwrap();
                let resting = n.resting(self.now_ms);
                n.bed = b;
                n.from_x = m.cx;
                n.from_y = m.y;
                n.start = n.start.max(self.now_ms);
                if resting {
                    n.motion = Motion::Settle;
                    n.travel = 380. + 80. * (row - b.row) as f64;
                } else {
                    n.travel = ((m.cx - b.x).abs() as f64 / px as f64 * 28.).clamp(550., 4800.);
                }
            }
        }
    }
    /// Dragging takes the pet at its current position. No return path is played.
    pub(super) fn pluck(&mut self, id: usize) {
        if self.mascots[id].nap.take().is_some_and(Nap::reserved) {
            self.settle_after_removal();
        }
        self.postpone_sleep(id);
    }
    pub(super) fn wake_one(&mut self, id: usize) {
        self.leave_at(id, self.now_ms);
    }
    fn leave_at(&mut self, id: usize, at: f64) {
        let Some(n) = self.mascots[id].nap.filter(|n| n.reserved()) else {
            return;
        };
        // Stretch in place, then step down into the nearest opening. A nap
        // never issues an automatic march back to the old desk.
        let x = self.mascots[id].cx;
        let exit = self.floor_spot(id, x, true).unwrap_or(Bed::floor(x));
        let travel = (780. + (exit.x - x).abs() / self.px as f32 * 66.).min(3600.) as f64;
        let m = &mut self.mascots[id];
        m.nap = Some(Nap {
            motion: Motion::Leave,
            bed: exit,
            from_x: m.cx,
            from_y: m.y,
            start: at,
            travel,
            ..n
        });
        self.settle_after_removal();
    }
    pub(super) fn move_sleepers(&mut self) {
        self.update_dreams();
        let now = self.now_ms;
        let px = self.px as f32;
        for id in 0..self.mascots.len() {
            let Some(n) = self.mascots[id].nap else {
                continue;
            };
            if n.reserved() && self.mascots[id].pat.is_some() && n.wake < now + 1200. {
                self.mascots[id].nap.as_mut().unwrap().wake = now + 1200.;
            } else if n.wake <= now && n.reserved() {
                self.leave_at(id, n.wake.max(now - 4000.));
            }
            let m = &mut self.mascots[id];
            let n = m.nap.unwrap();
            let (x, y) = n.position(now, px);
            m.cx = x;
            m.y = y;
            if n.motion == Motion::Leave && now >= n.start + n.travel {
                m.nap = None;
                m.prev_cx = m.cx;
                m.dir_left = false;
                m.y = 0.;
                m.away_idle_ticks = 0;
                self.postpone_sleep(id);
                self.theater_next_ms = self.theater_next_ms.max(now + 2000.);
                if self.snapshot.status[self.mascots[id].species as usize] != Activity::Recent {
                    self.find_stop(id);
                }
            } else if !n.resting(now) {
                m.dir_left = n.bed.x < n.from_x;
            }
        }
    }
    pub(super) fn chest_lift(&self, id: usize) -> i32 {
        let Some(n) = self.mascots[id]
            .nap
            .filter(|n| n.cuddle && n.settled(self.now_ms))
        else {
            return 0;
        };
        let wave = ((self.now_ms % 60000.) as f32 * PI / 1500. + n.phase).sin();
        ((1. + wave) * 0.22 * self.px as f32).round() as i32
    }

    // Only apply pressure after contact. Keep the bed and support graph fixed.
    pub(super) fn cuddle(&self, id: usize) -> (i32, i32) {
        let now = self.now_ms;
        let Some(me) = self.mascots[id].nap.filter(|n| n.settled(now)) else {
            return (0, 0);
        };
        let mut dir = 0.;
        let mut sides = 0;
        let mut contact = me.start + me.travel;
        for m in &self.mascots {
            let Some(n) = m.nap.filter(|n| n.settled(now)) else {
                continue;
            };
            let dx = (n.bed.x - me.bed.x) / self.px as f32;
            if m.id != id && n.bed.row == me.bed.row && dx.abs() <= LEAN + 1.5 {
                dir += dx.signum();
                sides += 1;
                contact = contact.max(n.start + n.travel);
            }
        }
        let loaded = self.sleeper_above(id);
        if sides == 0 && !loaded {
            return (0, 0);
        }
        // Tuck in over a slow exhale. Quantize once in screen pixels so the
        // sleeping sprite stays cached between small changes in posture.
        let age = (now - contact) as f32;
        let u = (age / 950.).min(1.);
        let ease = u * u * (3. - 2. * u);
        let breath = ((now % 60000.) as f32 * PI / 1500. + me.phase).sin();
        let px = self.px as f32;
        let tuck = if loaded || sides > 1 { 0.8 } else { 0.6 };
        let curl = (ease * px * (tuck - 0.14 * breath)).round() as i32;
        let lean = (dir * ease * px * 0.75).round() as i32;
        (curl, lean)
    }

    pub(super) fn sleeper_above(&self, id: usize) -> bool {
        let Some(bed) = self.bed(id) else {
            return false;
        };
        self.mascots.iter().any(|other| {
            other.nap.is_some_and(|n| {
                n.resting(self.now_ms)
                    && n.bed.row == bed.row + 1
                    && (n.bed.x - bed.x).abs() <= 8.2 * self.px as f32
            })
        })
    }

    /// Row spacing is a planning hint. Breathing, crouching and short
    /// silhouettes can leave daylight underneath an otherwise supported bed.
    /// Let the upper body nestle between both supports, keeping the sprout free.
    pub(super) fn align_sleepers(&mut self) {
        for row in 1..=MAX_ROW {
            for id in 0..self.mascots.len() {
                let m = &self.mascots[id];
                let Some(upper) = m.contact else { continue };
                if !m
                    .nap
                    .is_some_and(|n| n.bed.row == row && n.settled(self.now_ms))
                {
                    continue;
                }
                let floor = self
                    .mascots
                    .iter()
                    .filter_map(|base| {
                        let lower = base.contact?;
                        let bed = base.nap?;
                        if bed.bed.row + 1 != row
                            || !bed.settled(self.now_ms)
                            || (base.cx - m.cx).abs() > 8.2 * self.px as f32
                        {
                            return None;
                        }
                        let dx = m.cx.round() as i32 - base.cx.round() as i32;
                        let rise = lower.support(upper, dx, self.px)?;
                        Some(base.y.round() as i32 - rise)
                    })
                    .min();
                if let Some(y) = floor {
                    self.mascots[id].y = m.y.max(y as f32);
                }
            }
        }
    }

    fn start_nap(&mut self, id: usize, bed: Bed, delay: f64, cuddle: bool) {
        self.interrupt_social(id);
        let now = self.now_ms;
        let px = self.px as f32;
        let m = &mut self.mascots[id];
        let prior = m.nap;
        let resting = prior.is_some_and(|n| n.resting(now));
        let distance = (m.cx - bed.x).abs() / px;
        let duration = if resting {
            (450. + distance * 20.).min(1650.)
        } else {
            (1100. + distance * 73. + bed.row as f32 * 245.).min(8500.)
        } as f64;
        let start = now + delay;
        let span = if self.local_hour >= 23 || self.local_hour < 5 {
            self.rng.range(300000., 720000.)
        } else {
            self.rng.range(150000., 360000.)
        };
        let wake = prior
            .filter(|_| resting)
            .map_or(start + duration + span as f64, |n| n.wake);
        let phase = prior.map_or(self.rng.range(0., 2. * PI), |n| n.phase);

        m.routine.reset_links();
        m.override_pose = None;
        m.override_rot = 0.;
        m.mirror = false;
        m.pat = None;
        m.sym = None;
        m.return_target_cx = None;
        m.seq.clear();
        m.clip_param = None;
        m.awake_until_ms = 0.;
        m.nap = Some(Nap {
            motion: if resting {
                Motion::Settle
            } else {
                Motion::Approach
            },
            bed,
            from_x: m.cx,
            from_y: m.y,
            start,
            travel: duration,
            wake,
            phase,
            dream: dream::Dream::new(start + duration + self.rng.range(24000., 65000.) as f64),
            cuddle,
        });
    }

    fn ready_for_bed(&self, id: usize, manual: bool) -> bool {
        let m = &self.mascots[id];
        if self.snapshot.status[m.species as usize] != Activity::Idle
            || m.dragging
            || m.ballistic
            || m.stacked_on.is_some()
            || self.has_rider(id)
            || m.pat.is_some()
            || !m.seq.is_empty()
        {
            return false;
        }
        if manual {
            return !matches!(self.state(id), State::Swing | State::Reaction);
        }
        self.available(id) && m.awake_until_ms <= self.now_ms
    }

    /// Try a free spot by an already sleeping neighbour. Only this newcomer
    /// moves. Reserved positions include other pets still walking to bed.
    fn join_spot(&self, id: usize, visit: Visit) -> Option<(Bed, f32)> {
        let m = &self.mascots[id];
        let px = self.px as f32;
        let mut best = None;
        let mut cost = f32::INFINITY;
        for other in &self.mascots {
            if id == other.id {
                continue;
            }
            let Some(n) = other.nap.filter(|n| n.settled(self.now_ms)) else {
                continue;
            };
            let d = (n.bed.x - m.cx).abs() / px;
            let limit = match visit {
                Visit::Passing => 23.,
                Visit::GentleDrop => 24.,
                #[cfg(test)]
                Visit::Invited => 34.,
            };
            if d > limit {
                continue;
            }
            let drop = visit == Visit::GentleDrop;
            let candidates = [
                Bed::floor(n.bed.x - LEAN * px),
                Bed::floor(n.bed.x + LEAN * px),
                Bed {
                    row: n.bed.row + 1,
                    x: n.bed.x - GAP * 0.5 * px,
                },
                Bed {
                    row: n.bed.row + 1,
                    x: n.bed.x + GAP * 0.5 * px,
                },
                Bed {
                    row: n.bed.row + 1,
                    x: n.bed.x,
                },
            ];
            for b in candidates {
                if b.row > MAX_ROW || !self.clear_for(id, b, true) || !self.supported(b) {
                    continue;
                }
                let dx = (b.x - m.cx).abs() / px;
                let dy = (b.height(px) + m.y).abs() / px;
                if drop && (dx > 10.5 || dy > 9.) {
                    continue;
                }
                if visit == Visit::Passing && (dx > 7.5 || n.wake < self.now_ms + 16000.) {
                    continue;
                }
                #[cfg(test)]
                if visit == Visit::Invited && dx > 20. {
                    continue;
                }
                // Prefer the same floor to balancing on a single head.
                let extra = if drop {
                    dy
                } else if b.row == 0 {
                    0.
                } else if b.x == n.bed.x {
                    19.
                } else {
                    6.
                };
                let c = dx + extra + 0.1 * d;
                if c < cost {
                    best = Some(b);
                    cost = c;
                }
            }
        }
        best.map(|b| (b, cost))
    }
    pub(super) fn settle_drop(&mut self, id: usize) -> bool {
        if self.snapshot.status[self.mascots[id].species as usize] != Activity::Idle
            || self.has_rider(id)
            || self.mascots[id].stacked_on.is_some()
        {
            return false;
        }
        let Some((b, _)) = self.join_spot(id, Visit::GentleDrop) else {
            return false;
        };
        self.reset_motion(id, false, false);
        self.start_nap(id, b, 0., true);
        self.next_nap_check = self.now_ms + 4500.;
        true
    }

    // A wanderer can be won over by a nearby sleeper. Never send an actor
    // across the screen to satisfy a scheduled interaction.
    pub(super) fn join_in_passing(&mut self, id: usize) -> bool {
        let now = self.now_ms;
        let m = &self.mascots[id];
        if now < self.next_nap_check || m.awake_until_ms > now || m.sleep_due > now + 60000. {
            return false;
        }
        let Some((bed, _)) = self.join_spot(id, Visit::Passing) else {
            return false;
        };
        if self.rng.f32() > 0.44 {
            return false;
        }
        self.start_nap(id, bed, 0., true);
        self.next_nap_check = now + 9400.;
        true
    }

    /// Independent per-pet idle timers. A pending task never stops someone
    /// else sleeping, and finishing the first nap is not a group wake signal.
    pub(super) fn maybe_nap(&mut self) -> bool {
        let now = self.now_ms;
        if now < self.next_nap_check || self.moving_to_bed() {
            return false;
        }
        self.next_nap_check = now + 800.;
        let candidate = (0..self.mascots.len())
            .filter(|&id| self.mascots[id].sleep_due <= now && self.ready_for_bed(id, false))
            .min_by(|&a, &b| {
                self.mascots[a]
                    .sleep_due
                    .total_cmp(&self.mascots[b].sleep_due)
            });
        let Some(id) = candidate else { return false };
        let near = self.join_spot(id, Visit::Passing);
        let join = near.is_some() && self.rng.f32() < 0.83;
        let Some(bed) = near
            .filter(|_| join)
            .map(|(b, _)| b)
            .or_else(|| self.floor_spot(id, self.mascots[id].cx, true))
        else {
            self.mascots[id].sleep_due = now + 4500.;
            return false;
        };
        if (bed.x - self.mascots[id].cx).abs() > 7.5 * self.px as f32 {
            self.mascots[id].sleep_due = now + 12000.;
            return false;
        }
        self.start_nap(id, bed, 0., join);
        self.next_nap_check = now + self.rng.range(7200., 19500.) as f64;
        true
    }

    #[cfg(test)]
    fn joining_candidate(&self, manual: bool) -> Option<(usize, Bed)> {
        (0..self.mascots.len())
            .filter(|&id| self.mascots[id].nap.is_none() && self.ready_for_bed(id, manual))
            .filter_map(|id| {
                self.join_spot(id, Visit::Invited)
                    .map(|(bed, score)| (id, bed, score))
            })
            .min_by(|a, b| a.2.total_cmp(&b.2))
            .map(|(id, bed, _)| (id, bed))
    }

    #[cfg(test)]
    pub fn can_join_nap(&self) -> bool {
        !self.moving_to_bed() && self.joining_candidate(true).is_some()
    }
}

#[cfg(test)]
mod tests;
