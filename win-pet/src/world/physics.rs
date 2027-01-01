// SPDX-License-Identifier: GPL-3.0-only
// Based on Obsidian Prism, Copyright (C) 2026 RMvdesi. See NOTICE and THIRD_PARTY_NOTICES.md.
// Modified by AIs on 2026-12-26: Rust/Win32 adaptation and additional mascot support.
//! Ground contact, throws, stacks, landing responses and per-frame integration.
use super::{Clip, SeqStep, World};

impl World {
    pub fn has_rider(&self, id: usize) -> bool {
        self.mascots.iter().any(|m| m.stacked_on == Some(id))
    }

    pub fn tower_members(&self, any_id: usize) -> Vec<usize> {
        let root = self.tower_root(any_id);
        let mut chain = vec![root];
        let mut cur = root;
        for _ in 0..8 {
            if let Some(r) = self.mascots.iter().find(|m| m.stacked_on == Some(cur)) {
                chain.push(r.id);
                cur = r.id;
            } else {
                break;
            }
        }
        chain
    }

    pub fn stack_top(&self, any_id: usize) -> usize {
        let chain = self.tower_members(any_id);
        *chain.last().unwrap_or(&any_id)
    }

    pub fn tower_root(&self, any_id: usize) -> usize {
        let mut root = any_id;
        for _ in 0..self.mascots.len() {
            let Some(parent) = self.mascots[root].stacked_on else {
                break;
            };
            root = parent;
        }
        root
    }

    fn mount_step_px(&self, holder_id: usize) -> f32 {
        self.mascots[holder_id].species.mount_step_logical() * self.scale()
    }

    fn rise(&self, rider: usize, holder: usize) -> f32 {
        self.mascots[rider]
            .rise
            .map_or_else(|| self.mount_step_px(holder), |h| h as f32)
    }

    pub fn foot_y_of(&self, id: usize) -> f32 {
        let mut cur = id;
        let mut acc = 0.0f32;
        for _ in 0..8 {
            if let Some(base) = self.mascots[cur].stacked_on {
                acc -= self.rise(cur, base);
                cur = base;
            } else {
                return self.mascots[cur].y + acc;
            }
        }
        self.mascots[cur].y + acc
    }

    pub(super) fn sync_stack(&mut self) {
        let n = self.mascots.len();
        for root_id in 0..n {
            if self.mascots[root_id].stacked_on.is_some() || !self.has_rider(root_id) {
                continue;
            }
            let chain = self.tower_members(root_id);
            if chain.len() < 2 {
                continue;
            }
            let root_cx = self.mascots[root_id].cx;
            let mut y_cur = self.mascots[root_id].y;
            for w in chain.windows(2) {
                let prev = w[0];
                let rider = w[1];
                if self.mascots[rider].dragging {
                    break;
                }
                y_cur -= self.rise(rider, prev);
                self.mascots[rider].cx = root_cx;
                self.mascots[rider].y = y_cur;
            }
        }
    }

    fn enforce_ground_separation(&mut self, locked_id: Option<usize>) {
        let s = self.scale();
        let hw = 22.0 * s;
        let min_gap = 6.0 * s;
        let (lo, hi) = self.bounds_cx();
        let mut list: Vec<(usize, f32, bool)> = self
            .mascots
            .iter()
            .filter(|m| {
                m.stacked_on.is_none()
                    && !m.dragging
                    && !m.ballistic
                    && m.return_target_cx.is_none()
                    && m.nap.is_none()
                    && m.override_pose != Some("walk")
                    && m.y >= -3.0 * s
            })
            .map(|m| {
                (
                    m.id,
                    m.cx,
                    locked_id == Some(m.id)
                        || self.snapshot.status[m.species as usize]
                            == crate::detector::Activity::Recent,
                )
            })
            .collect();
        if list.len() < 2 {
            return;
        }
        list.sort_by(|a, b| {
            a.1.partial_cmp(&b.1)
                .unwrap_or(std::cmp::Ordering::Equal)
                .then(a.0.cmp(&b.0))
        });
        let req = hw * 2.0 + min_gap;
        let edge = self.roam_edge();
        for _ in 0..6 {
            let mut moved = false;
            for i in 0..list.len() - 1 {
                let dist = list[i + 1].1 - list[i].1;
                if dist >= req - 0.1 {
                    continue;
                }
                let ov = req - dist;
                moved = true;
                match (list[i].2, list[i + 1].2) {
                    (true, true) => {}
                    (true, false) => list[i + 1].1 = (list[i + 1].1 + ov).min(hi),
                    (false, true) => list[i].1 = (list[i].1 - ov).max(lo),
                    (false, false) => {
                        let lr = (list[i].1 - lo).max(0.0);
                        let rr = (hi - list[i + 1].1).max(0.0);
                        let wr = if lr + rr > 1.0 { rr / (lr + rr) } else { 0.5 };
                        list[i].1 = (list[i].1 - ov * (1.0 - wr)).max(lo);
                        list[i + 1].1 = (list[i + 1].1 + ov * wr).min(hi);
                    }
                }
            }
            if !moved {
                break;
            }
        }
        for (id, cx, locked) in list {
            if !locked {
                self.mascots[id].cx = cx.max(edge.min(self.mascots[id].cx));
            }
        }
        self.sync_stack();
    }

    /// Advance short physical steps independently of the sprite clock.
    pub fn step_physics_60hz(&mut self, dt_ms: f32) {
        let dt = dt_ms.clamp(4.0, 40.0);
        // Scale by actual elapsed time even above 120 Hz.
        let k = dt / 16.6667;
        self.now_ms += dt as f64;
        for m in &mut self.mascots {
            if m.pat.is_some_and(|p| p.done(self.now_ms)) {
                m.pat = None;
                if m.override_pose == Some("hand") {
                    m.override_pose = None;
                }
            }
        }
        self.move_sleepers();
        self.move_visits();
        self.breath_t += dt * 0.0013;

        // Smooth lantern breath update (~8Hz keeps DWM traffic minimal and glow smooth)
        if ((self.now_ms / 120.0) as u64) != (((self.now_ms - dt as f64) / 120.0) as u64)
            && matches!(
                self.hab_mode,
                "lamp" | "lantern" | "candle" | "campfire" | "crystal" | "starjar"
            )
        {
            self.hab_dirty = true;
        }

        let s = self.scale();
        let (lo, hi) = self.bounds_cx();
        let max_lift = (self.work_h as f32 - 48.0 * s).max(180.0 * s);
        let n = self.mascots.len();

        let mut landed_any = false;
        for i in 0..n {
            if !self.mascots[i].ballistic
                || self.mascots[i].dragging
                || self.mascots[i].visit.is_some()
            {
                continue;
            }

            if self.mascots[i].gravity_settle {
                let target_id = self.mascots[i].settle_target;
                let mut valid_holder = None;
                if let Some(tid) = target_id {
                    if !self.mascots[tid].dragging
                        && !self.mascots[self.tower_root(tid)].ballistic
                        && self.mascots[tid].nap.is_none()
                        && !self.has_rider(tid)
                        && !self.tower_members(tid).contains(&i)
                    {
                        valid_holder = Some(tid);
                    }
                }
                let goal_y = match valid_holder {
                    Some(h) => self.foot_y_of(h) - self.mount_step_px(h),
                    None => 0.0,
                };
                if let Some(h) = valid_holder {
                    let hcx = self.mascots[h].cx;
                    let cur = self.mascots[i].cx;
                    self.mascots[i].cx = cur + (hcx - cur) * (0.35 * k).min(1.0);
                }
                let vy = (self.mascots[i].vy + 0.54 * s * k).min(14.0 * s);
                self.mascots[i].vy = vy;
                self.mascots[i].y += vy * k;
                if self.mascots[i].y >= goal_y {
                    self.mascots[i].ballistic = false;
                    self.mascots[i].gravity_settle = false;
                    self.mascots[i].settle_target = None;
                    self.mascots[i].vx = 0.0;
                    self.mascots[i].vy = 0.0;
                    self.mascots[i].rot = 0.0;
                    if let Some(h) = valid_holder {
                        self.attach(i, h);
                        self.play_seq(
                            i,
                            vec![SeqStep {
                                pose: "idle",
                                ticks: 1,
                                sq_w: 2,
                                sq_h: -1,
                                lift: 0,
                            }],
                        );
                    } else {
                        self.mascots[i].y = 0.0;
                        self.mascots[i].stacked_on = None;
                        self.play_seq(i, Self::landing_steps(1));
                    }
                    landed_any = true;
                }
                continue;
            }

            // Free ballistic throw / hop
            let mut vx = self.mascots[i].vx;
            let mut vy = self.mascots[i].vy;
            vy += 0.44 * s * k;
            let drag = 0.988_f32.powf(k);
            vx *= drag;
            vy *= drag;
            let mut cx = self.mascots[i].cx + vx * k;
            let mut y = self.mascots[i].y + vy * k;
            if cx < lo {
                cx = lo;
                vx *= -0.45;
            } else if cx > hi {
                cx = hi;
                vx *= -0.45;
            }
            if y < -max_lift {
                y = -max_lift;
                vy *= -0.45;
            }
            self.mascots[i].cx = cx;
            self.mascots[i].y = y;
            self.mascots[i].vx = vx;
            self.mascots[i].vy = vy;

            // Mid-air snap onto tower when descending gently
            if vy >= 0.0 && vx.abs() < 4.5 * s && self.try_snap_onto_tower(i) {
                continue;
            }

            // Mid-air bump with another grounded mascot
            for j in 0..n {
                if j == i {
                    continue;
                }
                let ok = !self.mascots[j].dragging
                    && self.mascots[j].stacked_on.is_none()
                    && (self.mascots[j].nap.is_none() || vx.abs() > 3.8 * s)
                    && self.mascots[i].stacked_on.is_none()
                    && (self.mascots[i].cx - self.mascots[j].cx).abs() < 42.0 * s
                    && (self.mascots[i].y - self.mascots[j].y).abs() < 22.0 * s
                    && ((self.mascots[i].cx < self.mascots[j].cx && vx > 0.35 * s)
                        || (self.mascots[i].cx >= self.mascots[j].cx && vx < -0.35 * s));
                if ok && self.now_ms >= self.next_bump_ms {
                    self.next_bump_ms = self.now_ms + 650.;
                    let sign = if self.mascots[i].cx < self.mascots[j].cx {
                        -1.0
                    } else {
                        1.0
                    };
                    let in_vx = vx;
                    self.mascots[i].cx = self.clamp_cx(self.mascots[j].cx + sign * 42.0 * s);
                    self.mascots[i].vx = (-in_vx * 0.46).clamp(-7.2 * s, 7.2 * s);
                    self.mascots[i].sym = Some("sweat");
                    self.mascots[i].sym_until_ms = self.now_ms + 750.0;
                    self.start_clip(
                        j,
                        Clip::new("wow", 800.0)
                            .symbol("bang")
                            .facing_left(sign < 0.0),
                    );
                    self.launch_ballistic(j, (in_vx * 0.62).clamp(-7.2 * s, 7.2 * s), -2.7 * s);
                    break;
                }
            }

            if self.mascots[i].y >= 0.0 {
                self.mascots[i].y = 0.0;
                if vy.abs() > 2.4 * s && self.mascots[i].bounces < 2 {
                    self.mascots[i].vy = -vy * 0.36;
                    self.mascots[i].vx *= 0.82;
                    self.mascots[i].bounces += 1;
                    self.play_seq(
                        i,
                        vec![SeqStep {
                            pose: "flat",
                            ticks: 1,
                            sq_w: 2,
                            sq_h: 0,
                            lift: 0,
                        }],
                    );
                } else {
                    let impact = vy.abs();
                    let bounces = self.mascots[i].bounces;
                    let throws = self.mascots[i].throws;
                    self.reset_motion(i, true, false);
                    let steps = Self::landing_steps(if impact > 1.2 * s || bounces > 0 {
                        2
                    } else {
                        1
                    });
                    self.play_seq(i, steps);
                    if throws >= 3 {
                        self.mascots[i].throws = 0;
                        self.start_clip(i, Clip::new("angry", 1600.0).symbol("vein"));
                    }
                    landed_any = true;
                }
            } else {
                self.mascots[i].rot = (-vx / s * 0.65).clamp(-14.0, 14.0);
            }
        }

        self.sync_stack();
        if landed_any {
            self.enforce_ground_separation(None);
            // A gentle landing next to a bed may not transfer momentum to the sleeper.
            // If a landing overlaps the bed, only the newcomer needs to find room.
            for i in 0..n {
                if self.mascots[i].nap.is_none()
                    && self.is_free_ground(i)
                    && !self.has_rider(i)
                    && self.mascots.iter().any(|o| {
                        self.sleeping(o.id)
                            && o.y.abs() < 4. * s
                            && (o.cx - self.mascots[i].cx).abs() < 44. * s
                    })
                {
                    self.find_stop(i);
                }
            }
        }
    }

    /// A stack has one support at each level. Stop an interpolated walk at
    /// contact but remember its destination. Carrying never launches a rider.
    pub(super) fn attach(&mut self, rider: usize, holder: usize) {
        let root = self.tower_root(holder);
        let x = self.displayed_cx(root);
        let base = &mut self.mascots[root];
        if base.override_pose == Some("walk") {
            base.override_pose = None;
            base.override_until_ms = 0.;
            base.override_rot = 0.;
            base.clip_param = None;
            base.mirror = false;
            base.sym = None;
            base.routine.reset_links();
        }
        base.cx = x;
        base.prev_cx = x;
        base.away_idle_ticks = 0;
        let m = &mut self.mascots[rider];
        m.stacked_on = Some(holder);
        m.rise = None;
        m.visit = None;
        m.return_target_cx = None;
        m.prev_cx = x;
        m.cx = x;
        m.bal_rot = 0.;
        self.sync_stack();
    }

    fn try_snap_onto_tower(&mut self, mover: usize) -> bool {
        if self.mascots[mover].dragging || self.mascots[mover].stacked_on.is_some() {
            return false;
        }
        let s = self.scale();
        let mut nearest = None;
        let mut best = f32::INFINITY;
        for (root, m) in self.mascots.iter().enumerate() {
            if root == mover
                || m.stacked_on.is_some()
                || m.nap.is_some()
                || m.dragging
                || m.ballistic
                || m.y < -4.0 * s
            {
                continue;
            }
            let top = self.stack_top(root);
            if self.mascots[top].dragging || self.mascots[top].ballistic {
                continue;
            }
            let x = (self.mascots[mover].cx - self.displayed_cx(root)).abs();
            let y = self.mascots[mover].y - (self.foot_y_of(top) - self.mount_step_px(top));
            if x <= 28. * s && (-24. * s..=20. * s).contains(&y) {
                let distance = x * x + y * y;
                if distance < best {
                    best = distance;
                    nearest = Some(top);
                }
            }
        }
        let Some(top) = nearest else { return false };
        self.reset_motion(mover, false, false);
        self.attach(mover, top);
        self.start_clip(mover, Clip::new("happy", 950.).symbol("heart"));
        self.play_seq(
            mover,
            vec![SeqStep {
                pose: "happy",
                ticks: 1,
                sq_w: 2,
                sq_h: -1,
                lift: 0,
            }],
        );
        true
    }

    pub(super) fn launch_ballistic(&mut self, id: usize, vx: f32, vy: f32) {
        let s = self.scale();
        if vx.hypot(vy) > 2.2 * s {
            self.dismount_riders_side_hop(id);
        }
        self.reset_motion(id, true, true);
        let m = &mut self.mascots[id];
        m.ballistic = true;
        m.gravity_settle = false;
        m.vx = vx.clamp(-18.0 * s, 18.0 * s);
        m.vy = vy.clamp(-18.0 * s, 18.0 * s);
        m.override_pose = Some("dangle");
        m.override_until_ms = self.now_ms + 3000.0;
    }

    pub fn detach_with_gravity_settle(&mut self, pulled: usize) {
        self.interrupt_social(pulled);
        self.pluck(pulled);
        self.mascots[pulled].pat = None;
        self.mascots[pulled].override_pose = None;
        self.mascots[pulled].sym = None;
        self.mascots[pulled].seq.clear();
        self.mascots[pulled].routine.reset_links();
        let lower_holder = self.mascots[pulled].stacked_on;
        let upper_rider = self
            .mascots
            .iter()
            .find(|m| m.stacked_on == Some(pulled))
            .map(|m| m.id);
        if let Some(r) = upper_rider {
            let fy = self.foot_y_of(r);
            let rcx = self.mascots[r].cx;
            self.mascots[r].stacked_on = None;
            self.mascots[r].visit = None;
            self.reset_motion(r, false, false);
            self.mascots[r].cx = rcx;
            self.mascots[r].y = fy;
            self.mascots[r].ballistic = true;
            self.mascots[r].gravity_settle = true;
            self.mascots[r].settle_target = lower_holder;
            self.mascots[r].vy = 0.65 * self.scale();
        }
        self.mascots[pulled].stacked_on = None;
        self.mascots[pulled].visit = None;
    }

    fn dismount_riders_side_hop(&mut self, base: usize) {
        let chain = self.tower_members(base);
        let Some(idx) = chain.iter().position(|&id| id == base) else {
            return;
        };
        if idx >= chain.len() - 1 {
            return;
        }
        let s = self.scale();
        let snaps: Vec<(usize, f32, f32)> = chain[idx + 1..]
            .iter()
            .map(|&id| (id, self.foot_y_of(id), self.mascots[id].cx))
            .collect();
        for (i, (rid, fy, rcx)) in snaps.into_iter().enumerate() {
            self.mascots[rid].stacked_on = None;
            self.mascots[rid].visit = None;
            self.reset_motion(rid, false, false);
            self.mascots[rid].cx = rcx;
            self.mascots[rid].y = fy;
            let dir = if i % 2 == 0 { -1.0 } else { 1.0 };
            self.mascots[rid].ballistic = true;
            self.mascots[rid].vx = dir * (2.8 + i as f32 * 0.6) * s;
            self.mascots[rid].vy = (-3.8 - i as f32 * 0.4) * s;
            self.mascots[rid].override_pose = Some("dangle");
            self.mascots[rid].override_until_ms = self.now_ms + 1500.0;
        }
    }

    pub fn finish_drag(&mut self, id: usize, release_vx: f32, release_vy: f32) {
        let s = self.scale();
        self.mascots[id].dragging = false;
        self.mascots[id].away_idle_ticks = 0;
        self.mascots[id].return_target_cx = None;
        self.mascots[id].woke_on_down = false;
        self.defer_theater();

        if release_vx.hypot(release_vy) < 2.3 * s && self.settle_drop(id) {
            return;
        }
        if release_vx.hypot(release_vy) < 4.5 * s && self.try_snap_onto_tower(id) {
            return;
        }
        if self.now_ms - self.mascots[id].last_throw_ms > 8000.0 {
            self.mascots[id].throws = 1;
        } else {
            self.mascots[id].throws += 1;
        }
        self.mascots[id].last_throw_ms = self.now_ms;
        self.launch_ballistic(id, release_vx * 0.85, release_vy * 0.85);
    }
}
