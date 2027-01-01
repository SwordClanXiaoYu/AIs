// SPDX-License-Identifier: GPL-3.0-only
//! A visitor owns its arc and departure. Hand-built stacks never get a timer.
use super::{Clip, World};
use crate::detector::Activity;

#[derive(Clone, Copy, Debug)]
pub(super) enum Visit {
    Jump {
        from: (f32, f32),
        home: f32,
        target: Option<usize>,
        start: f64,
        tossed: bool,
    },
    Perched {
        host: usize,
        home: f32,
        until: f64,
        refuse: bool,
    },
}

impl World {
    pub(super) fn try_visit(&mut self, id: usize) -> bool {
        let home = self.mascots[id].cx;
        let edge = self.roam_edge();
        if !self.available(id) || home < edge {
            return false;
        }
        let Some(h) = (0..self.mascots.len())
            .filter(|&h| self.available(h) && self.mascots[h].cx >= edge && self.quiet_pair(id, h))
            .min_by_key(|&h| (self.mascots[h].cx - home).abs() as i32)
        else {
            return false;
        };
        let left = self.mascots[h].cx < home;
        self.remember_meeting(id, h);
        self.start_clip(h, Clip::new("idle", 800.).facing_left(!left));
        self.start_clip(id, Clip::new("squash", 175.).facing_left(left));
        let m = &mut self.mascots[id];
        m.ballistic = true;
        m.visit = Some(Visit::Jump {
            from: (home, 0.),
            home,
            target: Some(h),
            start: self.now_ms + 175.,
            tossed: false,
        });
        true
    }

    fn working(&self, id: usize) -> bool {
        self.snapshot.status[self.mascots[id].species as usize] != Activity::Idle
    }

    fn hop_off(&mut self, id: usize, home: f32, tossed: bool) {
        let y = self.foot_y_of(id);
        let home = self.stop_near(id, home);
        let m = &mut self.mascots[id];
        m.stacked_on = None;
        m.y = y;
        m.rise = None;
        m.ballistic = true;
        m.visit = Some(Visit::Jump {
            from: (m.cx, y),
            home,
            target: None,
            start: self.now_ms,
            tossed,
        });
    }

    pub(super) fn visit_tilt(&self, id: usize) -> f32 {
        for m in &self.mascots {
            if let Some(Visit::Perched {
                host,
                until,
                refuse: true,
                ..
            }) = m.visit
            {
                let remaining = (until - self.now_ms) as f32;
                if (id == host || id == m.id)
                    && (0. ..660.).contains(&remaining)
                    && !self.has_rider(m.id)
                {
                    let wave = (remaining * std::f32::consts::TAU / 220.).sin();
                    return wave * if id == host { 10. } else { -14. };
                }
            }
        }
        0.
    }

    pub(super) fn move_visits(&mut self) {
        for id in 0..self.mascots.len() {
            let Some(visit) = self.mascots[id].visit else {
                continue;
            };
            let now = self.now_ms;
            match visit {
                Visit::Jump {
                    from,
                    home,
                    target,
                    start,
                    tossed,
                } => {
                    let px = self.px as f32;
                    let (x, y) = if let Some(h) = target {
                        let host = &self.mascots[h];
                        if !self.is_free_ground(h)
                            || self.has_rider(h)
                            || host.nap.is_some()
                            || host.pat.is_some()
                            || !matches!(host.override_pose, None | Some("idle"))
                            || self.working(h)
                            || self.working(id)
                            || (host.cx - home).abs() > 25. * px
                        {
                            self.hop_off(id, home, false);
                            continue;
                        }
                        (host.cx, -host.species.mount_step_logical() * self.scale())
                    } else {
                        (home, 0.)
                    };
                    let t = ((now - start) / 540.).clamp(0., 1.) as f32;
                    let arch = 4. * t * (1. - t);
                    let height = if target.is_some() {
                        12.
                    } else if tossed {
                        9.
                    } else {
                        5.
                    };
                    let m = &mut self.mascots[id];
                    m.cx = from.0 + (x - from.0) * t * t * (3. - 2. * t);
                    m.y = from.1 + (y - from.1) * t - arch * height * px;
                    m.rot = (x - from.0).signum() * arch * if tossed { 36. } else { 10. };
                    if t < 1. {
                        continue;
                    }
                    m.rot = 0.;
                    m.ballistic = false;
                    m.visit = None;
                    m.prev_cx = m.cx;
                    if let Some(host) = target {
                        self.attach(id, host);
                        let refuse = self.rng.f32() < 0.33;
                        let stay = if refuse {
                            self.rng.range(1650., 3200.)
                        } else {
                            self.rng.range(5500., 12500.)
                        };
                        self.mascots[id].visit = Some(Visit::Perched {
                            host,
                            home,
                            until: now + stay as f64,
                            refuse,
                        });
                        self.start_clip(id, Clip::new("happy", 950.).symbol("heart"));
                    } else {
                        self.find_stop(id);
                        if !self.working(id)
                            && self.mascots[id].pat.is_none()
                            && self.mascots[id].override_pose.is_none()
                        {
                            self.start_clip(id, Clip::new("squash", 190.));
                        }
                    }
                }
                Visit::Perched {
                    host,
                    home,
                    until,
                    refuse,
                } => {
                    if self.mascots[id].stacked_on != Some(host)
                        || self.has_rider(id)
                        || self.mascots[host].dragging
                    {
                        self.mascots[id].visit = None;
                        continue;
                    }
                    if [id, host].iter().any(|&i| {
                        let m = &self.mascots[i];
                        m.pat.is_some()
                            || !m.seq.is_empty()
                            || !matches!(m.override_pose, None | Some("idle" | "happy" | "angry"))
                    }) {
                        self.mascots[id].visit = Some(Visit::Perched {
                            host,
                            home,
                            until: now + 1600.,
                            refuse: false,
                        });
                        continue;
                    }
                    if self.working(host) || self.working(id) {
                        self.hop_off(id, home, false);
                    } else if now >= until {
                        self.hop_off(id, home, refuse);
                    } else if refuse
                        && until - now <= 660.
                        && self.mascots[host].override_pose != Some("angry")
                    {
                        self.start_clip(host, Clip::new("angry", until - now));
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn pair() -> World {
        let mut w = World::new(0, 0, 960, 540, 4, 12);
        w.select(20);
        w.theater_next_ms = 1e8;
        w.rng.0 = 72129;
        w
    }
    fn advance(w: &mut World, n: usize) {
        for _ in 0..n {
            for _ in 0..5 {
                w.step_physics_60hz(20.);
            }
            w.step_anim_tick();
            w.update_render_buffers();
        }
    }
    #[test]
    fn visitor_can_leave_or_be_shaken_off() {
        for refuse in [false, true] {
            let mut w = pair();
            let home = w.mascots[0].cx;
            assert!(w.try_visit(0));
            advance(&mut w, 4);
            assert!(w.mascots[0].y < -30.);
            advance(&mut w, 8);
            assert_eq!(w.mascots[0].stacked_on, Some(1));
            w.mascots[0].visit = Some(Visit::Perched {
                host: 1,
                home,
                until: w.now_ms + 1300.,
                refuse,
            });
            advance(&mut w, 8);
            assert_eq!(w.visit_tilt(1).abs() > 1., refuse);
            advance(&mut w, 12);
            assert!(w.mascots[0].visit.is_none());
            assert_eq!(w.mascots[0].cx, home);
            assert_eq!(w.mascots[0].y, 0.);
            assert!(!w.mascots[0].ballistic);
        }
    }
    #[test]
    fn withdrawn_host_and_hand_built_towers() {
        let mut w = pair();
        assert!(w.try_visit(0));
        advance(&mut w, 4);
        w.mascots[1].dragging = true;
        advance(&mut w, 8);
        assert!(w.mascots[0].visit.is_none());
        assert!(w.mascots[0].stacked_on.is_none());
        w.mascots[1].dragging = false;
        w.attach(0, 1);
        advance(&mut w, 140);
        assert_eq!(w.mascots[0].stacked_on, Some(1));
    }
}
