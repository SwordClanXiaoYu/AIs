// SPDX-License-Identifier: GPL-3.0-only
//! Walkers may cross in the back lane. Only destinations occupy floor space.
use super::World;
use crate::detector::Activity;

// Logical sprite cells. At normal density leave a small gap for ears and tails.
pub(super) const MIN_SPACE: f32 = 18.;
const DESK_SPACE: f32 = 20.;

impl World {
    fn reserved_x(&self, id: usize) -> Option<f32> {
        let m = &self.mascots[id];
        if m.dragging || m.ballistic || m.stacked_on.is_some() {
            return None;
        }
        if let Some(n) = m.nap {
            return n.floor_reservation();
        }
        if self.has_rider(id) {
            return Some(m.cx);
        }
        m.return_target_cx
            .or_else(|| (m.override_pose != Some("walk")).then_some(m.cx))
    }

    pub(super) fn clear_to_stop(&self, id: usize) -> bool {
        self.space_at(id, self.mascots[id].cx)
    }

    pub(super) fn space_at(&self, id: usize, x: f32) -> bool {
        (0..self.mascots.len()).all(|j| {
            j == id
                || self
                    .reserved_x(j)
                    .is_none_or(|other| (other - x).abs() >= MIN_SPACE * self.px as f32 - 0.1)
        })
    }

    // The closest valid point is the requested position or the edge of an
    // occupied interval. Six pets at most, so no allocation or grid search.
    pub(super) fn stop_near(&self, id: usize, desired: f32) -> f32 {
        let lo = self.roam_edge();
        let hi = self.roam_right();
        let x = desired.clamp(lo, hi);
        let mut occupied = [0.; 6];
        let mut count = 0;
        for j in 0..self.mascots.len() {
            if j != id {
                if let Some(at) = self.reserved_x(j) {
                    occupied[count] = at;
                    count += 1;
                }
            }
        }
        let points = &occupied[..count];
        let px = self.px as f32;
        // Leave space for the final walker even if the first stops mid-lane.
        let step = ((hi - lo) / self.mascots.len() as f32).clamp(MIN_SPACE * px, DESK_SPACE * px);
        for gap in [step, MIN_SPACE * px, 16. * px] {
            let free = |at: f32| points.iter().all(|p| (at - p).abs() >= gap - 0.1);
            if free(x) {
                return x;
            }
            if let Some(target) = points
                .iter()
                .flat_map(|p| [p - gap, p + gap])
                .filter(|&at| at >= lo && at <= hi && free(at))
                .min_by(|a, b| (a - x).abs().total_cmp(&(b - x).abs()))
            {
                return target;
            }
        }
        // A very narrow work area may have no full-width slot. Choose the
        // widest remaining opening without displacing its occupants.
        occupied[..count].sort_by(f32::total_cmp);
        let points = &occupied[..count];
        let clearance = |at: f32| {
            points
                .iter()
                .map(|p| (p - at).abs())
                .fold(f32::INFINITY, f32::min)
        };
        [x, lo, hi]
            .into_iter()
            .chain(
                points
                    .windows(2)
                    .map(|p| ((p[0] + p[1]) * 0.5).clamp(lo, hi)),
            )
            .max_by(|a, b| {
                clearance(*a)
                    .total_cmp(&clearance(*b))
                    .then_with(|| (b - x).abs().total_cmp(&(a - x).abs()))
            })
            .unwrap_or(x)
    }

    pub(super) fn free_desk(&self, id: usize) -> f32 {
        let home = self.home_cx_for(id);
        if self.snapshot.status[self.mascots[id].species as usize] == Activity::Recent {
            self.stop_near(id, home)
        } else {
            home
        }
    }

    pub(super) fn find_stop(&mut self, id: usize) {
        if self.has_rider(id)
            || !self.is_free_ground(id)
            || self.mascots[id].nap.is_some()
            || self.clear_to_stop(id)
        {
            return;
        }
        let x = self.mascots[id].cx;
        let target = self.stop_near(id, x);
        if (target - x).abs() > 0.5 {
            self.mascots[id].return_target_cx = Some(target);
        }
    }

    // An interrupted walk, tool reaction or a newly placed tower can leave
    // an idle pet inside another footprint. Only the free pet steps aside.
    pub(super) fn clear_idle_overlaps(&mut self) {
        for id in (0..self.mascots.len()).rev() {
            if !self.available(id) {
                continue;
            }
            let x = self.mascots[id].cx;
            if (0..self.mascots.len()).any(|j| {
                j != id
                    && (self.mascots[j].return_target_cx.is_none() || self.has_rider(j))
                    && self
                        .reserved_x(j)
                        .is_some_and(|at| (x - at).abs() < MIN_SPACE * self.px as f32 - 0.1)
            }) {
                self.find_stop(id);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::Clip;

    fn tick(w: &mut World, n: usize) {
        w.theater_next_ms = 1e8;
        for _ in 0..n {
            w.now_ms += 100.;
            w.step_anim_tick();
        }
    }

    #[test]
    fn six_walkers_stopping_together_reserve_separate_spots() {
        for px in [3, 4, 6, 8] {
            for roam in 0..=2 {
                let mut w = World::new(0, 0, 1920, 1080, px, 14);
                w.roam = roam;
                let x = w.home_cx_for(2);
                for i in 0..6 {
                    w.mascots[i].cx = x;
                    w.start_clip(i, Clip::new("walk", 50.));
                }
                tick(&mut w, 220);
                for m in &w.mascots {
                    assert!(w.clear_to_stop(m.id), "{px} {roam} {}", m.id);
                    assert!(m.return_target_cx.is_none());
                    assert!(m.cx >= w.roam_edge() - 0.1);
                    assert_eq!(w.depth(m.id), 0);
                }
            }
        }
    }

    #[test]
    fn arriving_worker_does_not_cover_a_reader_or_move_a_tower() {
        let mut w = World::new(0, 0, 1920, 1080, 4, 14);
        w.select(15);
        let desk = w.home_cx_for(0);
        let tower = w.home_cx_for(1);
        w.mascots[0].cx = 1100.;
        w.mascots[1].cx = desk;
        w.start_clip(1, Clip::new("book", 120000.));
        w.mascots[2].cx = tower;
        w.attach(3, 2);
        w.snapshot.status[w.mascots[0].species as usize] = Activity::Recent;
        tick(&mut w, 350);
        assert_eq!(w.mascots[1].cx, desk);
        assert_eq!(w.mascots[1].override_pose, Some("book"));
        assert_eq!(w.mascots[2].cx, tower);
        assert_eq!(w.mascots[3].stacked_on, Some(2));
        assert!(w.clear_to_stop(0));
        assert_eq!(w.resolve_pose(0).0, "write");
        assert!((w.mascots[0].cx - w.home_cx_for(2)).abs() < 1.);
    }

    #[test]
    fn late_arrival_redirects_only_the_walker() {
        let mut w = World::new(0, 0, 1920, 1080, 4, 14);
        w.select(3);
        w.mascots[0].cx = 600.;
        w.mascots[0].return_target_cx = Some(740.);
        tick(&mut w, 42);
        w.mascots[1].cx = 740.;
        tick(&mut w, 70);
        assert_eq!(w.mascots[1].cx, 740.);
        assert!(w.clear_to_stop(0));
        assert!(w.available(0));
    }

    #[test]
    fn interrupted_pass_recovers_without_a_walking_clip() {
        let mut w = World::new(0, 0, 1920, 1080, 4, 14);
        w.select(3);
        w.mascots[0].cx = 840.;
        w.mascots[1].cx = 840.;
        w.start_clip(1, Clip::new("paper", 120000.));
        tick(&mut w, 60);
        assert_eq!(w.mascots[1].cx, 840.);
        assert!(w.clear_to_stop(0));
    }

    #[test]
    fn multiple_workers_and_a_reader_keep_their_seats() {
        for px in [3, 4, 6, 8] {
            let mut w = World::new(0, 0, 1920, 1080, px, 14);
            w.roam = 2;
            let first = w.home_cx_for(1);
            w.mascots[5].cx = first;
            w.start_clip(5, Clip::new("book", 180000.));
            for i in 0..5 {
                w.mascots[i].cx = w.roam_edge() + i as f32 * px as f32;
                w.snapshot.status[w.mascots[i].species as usize] = Activity::Recent;
            }
            tick(&mut w, 480);
            let before: Vec<_> = w.mascots.iter().map(|m| m.cx).collect();
            assert_eq!(before[5], first);
            for i in 0..5 {
                assert_eq!(w.resolve_pose(i).0, "write", "px={px} {before:?}");
                assert!(w.clear_to_stop(i), "px={px} i={i} {before:?}");
            }
            tick(&mut w, 100);
            for m in &w.mascots {
                assert_eq!(m.cx, before[m.id]);
            }
        }
    }
    #[test]
    fn a_passing_walker_does_not_displace_the_resident() {
        let mut w = World::new(0, 0, 1920, 1080, 4, 14);
        w.select(3);
        w.mascots[1].cx = 800.;
        w.mascots[0].cx = 800.;
        w.start_clip(0, Clip::new("walk", 4000.).patrol(1.));
        tick(&mut w, 18);
        assert!(w.mascots[0].cx > 800.);
        assert_eq!(w.mascots[1].cx, 800.);
        assert!(w.mascots[1].return_target_cx.is_none());
    }
}
