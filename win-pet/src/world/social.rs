// SPDX-License-Identifier: GPL-3.0-only
//! Encounters only involve neighbours that are already within reach.
//! No pairing, greeting or relay assigns positions or steers an actor.
use super::{leisure, Clip, State, World};
use crate::detector::Activity;

impl World {
    pub(super) fn castable(&self, id: usize, manual: bool) -> bool {
        self.available(id)
            || manual
                && self.is_free_ground(id)
                && !self.has_rider(id)
                && self.mascots[id].seq.is_empty()
                && self.snapshot.status[self.mascots[id].species as usize] == Activity::Idle
                && matches!(self.state(id), State::Solo | State::Social)
    }

    fn neighbour(&self, a: usize, b: usize) -> bool {
        let (x, y) = (self.mascots[a].cx, self.mascots[b].cx);
        let gap = (x - y).abs() / self.px as f32;
        (15.5..=24.5).contains(&gap)
            && self.mascots.iter().all(|m| {
                m.id == a
                    || m.id == b
                    || m.dragging
                    || m.ballistic
                    || m.cx <= x.min(y)
                    || m.cx >= x.max(y)
            })
    }

    pub fn neighbouring_count(&self) -> usize {
        let mut ids: Vec<_> = (0..self.mascots.len())
            .filter(|&i| self.castable(i, true))
            .collect();
        ids.sort_by(|&a, &b| self.mascots[a].cx.total_cmp(&self.mascots[b].cx));
        ids.chunk_by(|&a, &b| self.neighbour(a, b))
            .map(|c| c.len())
            .max()
            .unwrap_or(0)
    }

    fn quiet_pair(&self, a: usize, b: usize) -> bool {
        self.neighbour(a, b) && self.mascots[a].routine.cooldown[b] <= self.now_ms
    }

    fn remember_meeting(&mut self, a: usize, b: usize) {
        let again = self.now_ms + self.rng.range(42000., 96000.) as f64;
        self.mascots[a].routine.cooldown[b] = again;
        self.mascots[b].routine.cooldown[a] = again;
    }

    pub(super) fn interrupt_social(&mut self, id: usize) {
        let m = &self.mascots[id];
        let group = m.routine.group;
        if group == 0 {
            return;
        }
        let Some(pose) = m.override_pose else { return };
        let mut rest: Vec<_> = self
            .mascots
            .iter()
            .filter(|m| m.id != id && m.override_pose == Some(pose) && m.routine.group == group)
            .map(|m| m.id)
            .collect();
        self.mascots[id].routine.reset_links();
        self.mascots[id].override_pose = None;
        self.mascots[id].clip_param = None;
        if pose == "relay" && rest.len() >= 2 {
            rest.sort_by_key(|&i| self.mascots[i].clip_param.unwrap_or(0));
            for (rank, &i) in rest.iter().enumerate() {
                self.mascots[i].routine.group = group & !(1 << id);
                self.mascots[i].clip_param = Some((rest.len() * 10 + rank) as i32);
            }
        } else {
            for i in rest {
                let m = &mut self.mascots[i];
                m.routine.reset_links();
                m.override_pose = None;
                m.clip_param = None;
                m.sym = None;
            }
        }
    }

    pub fn request_pair(&mut self, kind: usize) {
        self.defer_theater();
        if kind == 2 {
            self.sleep_group(1, true);
            return;
        }
        let kind = if kind == 3 { 2 } else { kind };
        let mut pairs = Vec::new();
        for a in 0..self.mascots.len() {
            for b in a + 1..self.mascots.len() {
                if self.castable(a, true) && self.castable(b, true) && self.neighbour(a, b) {
                    pairs.push((a, b));
                }
            }
        }
        if !pairs.is_empty() {
            let (a, b) = pairs[self.rng.next_u64() as usize % pairs.len()];
            self.start_pair(a, b, kind);
        }
    }

    pub(super) fn try_pair(&mut self, id: usize, kind: usize) -> bool {
        let friend = (0..self.mascots.len())
            .filter(|&j| self.available(j) && self.quiet_pair(id, j))
            .min_by(|&a, &b| {
                (self.mascots[a].cx - self.mascots[id].cx)
                    .abs()
                    .total_cmp(&(self.mascots[b].cx - self.mascots[id].cx).abs())
            });
        let Some(j) = friend else { return false };
        self.start_pair(id, j, kind);
        true
    }

    fn start_pair(&mut self, a: usize, b: usize, kind: usize) {
        let gap = (self.mascots[a].cx - self.mascots[b].cx).abs() / self.px as f32;
        let (pose, duration, param) = match kind {
            0 => (
                "talk",
                5200. * (2 + self.rng.next_u64() % 3) as f64,
                (self.rng.next_u64() % 12) as i32,
            ),
            1 => (
                "play",
                1600. * (6 + self.rng.next_u64() % 6) as f64,
                (gap * 100.).round() as i32,
            ),
            _ => ("highfive", 2700., (gap * 100.).round() as i32),
        };
        self.interrupt_social(a);
        self.interrupt_social(b);
        self.remember_meeting(a, b);
        for (id, other) in [(a, b), (b, a)] {
            let left = self.mascots[other].cx < self.mascots[id].cx;
            self.start_clip(id, Clip::new(pose, duration).facing_left(left));
            let m = &mut self.mascots[id];
            m.routine.group = (1 << a) | (1 << b);
            m.routine.friend = Some(other);
            m.clip_param = Some(param);
        }
    }

    pub fn relay(&mut self, count: usize, manual: bool) -> bool {
        let mut ids: Vec<_> = (0..self.mascots.len())
            .filter(|&i| self.castable(i, manual))
            .collect();
        if ids.len() < count || !(3..=4).contains(&count) {
            return false;
        }
        ids.sort_by(|&a, &b| self.mascots[a].cx.total_cmp(&self.mascots[b].cx));
        let groups: Vec<_> = ids
            .windows(count)
            .filter(|slice| {
                slice.windows(2).all(|pair| {
                    if manual {
                        self.neighbour(pair[0], pair[1])
                    } else {
                        self.quiet_pair(pair[0], pair[1])
                    }
                })
            })
            .collect();
        if groups.is_empty() {
            return false;
        }
        let members = groups[self.rng.next_u64() as usize % groups.len()];
        let group = members.iter().fold(0u8, |mask, &i| mask | (1 << i));
        for &id in members {
            self.interrupt_social(id);
        }
        for p in members.windows(2) {
            self.remember_meeting(p[0], p[1]);
        }
        for (rank, &id) in members.iter().enumerate() {
            self.start_clip(id, Clip::new("relay", (count * 4 * 6) as f64 * 100.));
            self.mascots[id].routine.group = group;
            self.mascots[id].clip_param = Some((count * 10 + rank) as i32);
        }
        true
    }

    // Watching somebody read is one-sided. The reader never stops, resets
    // their page, or gets dragged along if the spectator is picked up.
    fn peek(&mut self, id: usize, reader: usize) {
        let left = self.mascots[reader].cx < self.mascots[id].cx;
        let span = self.rng.range(9500., 26500.) as f64;
        self.start_clip(id, Clip::new("peek", span).facing_left(left));
        self.mascots[id].routine.friend = Some(reader);
        self.remember_meeting(id, reader);
    }
    pub(super) fn check_listener(&mut self, id: usize) {
        let m = &self.mascots[id];
        let Some(j) = m.routine.friend else { return };
        let friend = self.mascots[j].override_pose;
        let ok = match m.override_pose {
            Some("peek") => matches!(friend, Some("book" | "paper")),
            Some("taste") => friend.is_some_and(|p| leisure::FOOD.contains(&p)),
            Some("play" | "talk" | "highfive") => {
                if !self.neighbour(id, j) {
                    self.interrupt_social(id);
                }
                return;
            }
            _ => return,
        };
        if !ok || !self.neighbour(id, j) {
            let m = &mut self.mascots[id];
            m.override_pose = None;
            m.clip_param = None;
            m.routine.reset_links();
            m.routine.next_choice = self.now_ms + 2500.;
        }
    }

    pub(super) fn share_with_neighbour(&mut self, id: usize, food: &str) -> bool {
        let Some(index) = leisure::FOOD.iter().position(|&p| p == food) else {
            return false;
        };
        let Some(friend) =
            (0..self.mascots.len()).find(|&j| self.available(j) && self.neighbour(id, j))
        else {
            return false;
        };
        let left = self.mascots[id].cx < self.mascots[friend].cx;
        self.start_clip(friend, Clip::new("taste", 3200.).facing_left(left));
        self.mascots[friend].routine.friend = Some(id);
        self.mascots[friend].clip_param = Some(index as i32);
        self.mascots[id].routine.friend = Some(friend);
        self.mascots[id].dir_left = !left;
        self.remember_meeting(id, friend);
        true
    }

    pub(super) fn notice_neighbour(&mut self, id: usize) -> bool {
        let m = &self.mascots[id];
        let walking = m.override_pose == Some("walk")
            && m.return_target_cx.is_none()
            && m.seq.is_empty()
            && self.snapshot.status[m.species as usize] == Activity::Idle
            && self.is_free_ground(id)
            && !self.has_rider(id);
        if (!self.available(id) && !walking) || m.routine.notice_at > self.now_ms {
            return false;
        }
        let next = if walking {
            self.rng.range(390., 820.)
        } else {
            self.rng.range(6500., 15400.)
        };
        self.mascots[id].routine.notice_at = self.now_ms + next as f64;
        if walking && self.join_in_passing(id) {
            return true;
        }
        let near = (0..self.mascots.len()).filter(|&j| self.quiet_pair(id, j));
        let friend = near.clone().find(|&j| {
            self.available(j)
                && (self.mascots[j].cx - self.mascots[id].cx) * self.mascots[id].patrol_dir > 0.
        });
        let dozing = near.clone().find(|&j| self.sleeping(j));
        if let Some(reader) = near
            .into_iter()
            .find(|&j| matches!(self.mascots[j].override_pose, Some("book" | "paper")))
        {
            if self.rng.f32() < if walking { 0.5 } else { 0.22 } {
                self.peek(id, reader);
                return true;
            }
        }
        if let Some(sleeper) = dozing {
            let m = &self.mascots[id];
            if !walking
                && m.awake_until_ms <= self.now_ms
                && m.sleep_due <= self.now_ms + 65000.
                && self.rng.f32() < 0.28
            {
                let left = self.mascots[sleeper].cx < m.cx;
                self.remember_meeting(id, sleeper);
                self.start_clip(id, Clip::new("yawn", 1900.).facing_left(left));
                self.mascots[id].sleep_due = self.now_ms + self.rng.range(4200., 14500.) as f64;
                return true;
            }
        }
        if walking {
            if let Some(friend) = friend {
                if self.rng.f32() < 0.34 {
                    self.start_pair(id, friend, 2);
                    return true;
                }
            }
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn world() -> World {
        let mut w = World::new(0, 0, 1920, 1080, 4, 12);
        w.rng.0 = 72129;
        w.theater_next_ms = 1e7;
        w
    }

    #[test]
    fn no_matches_across_the_desktop_or_through_a_third_actor() {
        let mut w = world();
        for m in &mut w.mascots {
            m.cx = 150. + m.id as f32 * 280.;
        }
        for kind in [0, 1, 2, 3] {
            w.request_pair(kind);
        }
        assert!(!w.relay(3, true));
        assert!(w
            .mascots
            .iter()
            .all(|m| m.override_pose.is_none() && m.nap.is_none()));
        w.mascots[1].cx = 230.;
        w.mascots[2].cx = 185.;
        assert!(!w.neighbour(0, 1));
        w.mascots[2].cx = 520.;
        assert!(w.neighbour(0, 1));
    }
    #[test]
    fn two_encounters_on_the_same_tick_are_independent() {
        let mut w = world();
        w.start_pair(0, 1, 0);
        w.start_pair(4, 5, 0);
        w.detach_with_gravity_settle(0);
        assert!(w.mascots[1].override_pose.is_none());
        for id in [4, 5] {
            assert_eq!(w.mascots[id].override_pose, Some("talk"));
        }
        let mut w = world();
        w.select(15);
        assert!(w.relay(4, true));
        w.detach_with_gravity_settle(1);
        let mut ranks = w
            .mascots
            .iter()
            .filter(|m| m.override_pose == Some("relay"))
            .map(|m| m.clip_param.unwrap())
            .collect::<Vec<_>>();
        ranks.sort();
        assert_eq!(ranks, [30, 31, 32]);
        w.detach_with_gravity_settle(2);
        assert_eq!(
            w.mascots
                .iter()
                .filter(|m| m.override_pose == Some("relay"))
                .count(),
            2
        );
    }

    #[test]
    fn games_adapt_to_the_gap_not_vice_versa() {
        for distance in [16., 19.25, 21., 24.5] {
            for kind in 0..=2 {
                let mut w = world();
                w.select(3);
                w.mascots[0].cx = 700.;
                w.mascots[1].cx = 700. + 4. * distance;
                let before = [w.mascot_win_pos(0, 0.), w.mascot_win_pos(1, 0.)];
                w.start_pair(0, 1, kind);
                for _ in 0..24 {
                    for _ in 0..5 {
                        w.step_physics_60hz(20.);
                    }
                    w.step_anim_tick();
                    w.update_render_buffers();
                    for (id, &pos) in before.iter().enumerate() {
                        assert_eq!(w.mascot_win_pos(id, 45.), pos);
                    }
                }
                assert!(!w.quiet_pair(0, 1));
            }
        }
    }

    #[test]
    fn observer_leaves_the_reader_alone_and_never_interrupts_a_task() {
        let mut w = world();
        w.select(3);
        w.start_clip(0, Clip::new("book", 165000.));
        let deadline = w.mascots[0].override_until_ms;
        w.peek(1, 0);
        w.use_tool(1, "hand");
        assert_eq!(w.mascots[0].override_pose, Some("book"));
        assert_eq!(w.mascots[0].override_until_ms, deadline);
        w.peek(1, 0);
        w.dispatch(w.mascots[0].species as usize, 1);
        w.step_anim_tick();
        assert_eq!(w.mascots[0].override_pose, Some("letter"));
        assert!(w.mascots[1].override_pose.is_none());
        assert!(!w.share_with_neighbour(1, "apple"));
    }

    #[test]
    fn shared_snack_can_be_interrupted_without_resetting_the_giver() {
        for food in leisure::FOOD {
            let mut w = world();
            w.select(3);
            w.start_clip(0, Clip::new(food, 3200.));
            assert!(w.share_with_neighbour(0, food));
            assert_eq!(w.mascots[1].override_pose, Some("taste"));
            for _ in 0..15 {
                for _ in 0..5 {
                    w.step_physics_60hz(20.)
                }
                w.step_anim_tick();
                w.update_render_buffers();
            }
            w.detach_with_gravity_settle(1);
            assert_eq!(w.mascots[0].override_pose, Some(food));
            assert_eq!(w.mascots[0].override_until_ms, 3200.);
            assert!(w.mascots[1].override_pose.is_none());
        }
    }
}
