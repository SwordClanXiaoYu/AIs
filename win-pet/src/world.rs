// SPDX-License-Identifier: GPL-3.0-only
// Based on Obsidian Prism, Copyright (C) 2026 RMvdesi. See NOTICE and THIRD_PARTY_NOTICES.md.
// Modified by AIs on 2026-12-26: Rust/Win32 adaptation and additional mascot support.
//! Full dual-mascot-rig.js animation state machine, 60Hz ballistic physics,
//! integer squash/stretch sequences, encounters, stacking (no clipping),
//! camp handoff, daily/egg/duet theater, and 3-min smart auto-return.

use crate::detector::AiSnapshot;
use crate::rig::{
    build_clip_layers, eval_actor_hab_light, render_habitat_buffer, render_mascot_buffer,
    resolve_habitat_mode_for_time, ClipOpts, HabLight, RenderOpts, Species, CANVAS_GRID_H,
    CANVAS_GRID_W, HAB_GRID_H, HAB_GRID_W, OY_GRID,
};
use std::time::{SystemTime, UNIX_EPOCH};

const TICK_MS: f32 = 100.0; // exact original dual-mascot-rig.js TICK
const DOZE_AFTER_TICKS: u64 = 450; // 45s day idle -> doze
const DOZE_AFTER_NIGHT_TICKS: u64 = 300; // 30s night idle -> doze
const RETURN_IDLE_TICKS: u64 = 1800; // 3 minutes idle away from right edge -> stroll home

const BLINK_SINGLE: [&str; 3] = ["half", "closed", "half"];
const BLINK_DOUBLE: [&str; 5] = ["half", "closed", "half", "closed", "half"];

const EGGS: [&str; 4] = ["onFire", "cheerSticks", "rickroll", "siren"];
const DAILY_BASE: [&str; 4] = ["letter", "plant", "butterfly", "walk"];
const DAILY_CLAWD: [&str; 10] = [
    "polish",
    "eat",
    "stretch",
    "spinHop",
    "wave",
    "yawn",
    "letter",
    "plant",
    "butterfly",
    "walk",
];
const DAILY_CAT: [&str; 9] = [
    "groom",
    "eatFish",
    "chaseDot",
    "catStretch",
    "yawnStretch",
    "letter",
    "plant",
    "butterfly",
    "walk",
];
const DAILY_DRAGON: [&str; 11] = [
    "dragonFlame",
    "polish",
    "eat",
    "stretch",
    "spinHop",
    "wave",
    "yawn",
    "letter",
    "plant",
    "butterfly",
    "walk",
];
const DAILY_WHALE: [&str; 9] = [
    "whaleSpout",
    "eatFish",
    "spinHop",
    "wave",
    "yawn",
    "letter",
    "plant",
    "butterfly",
    "walk",
];

#[derive(Clone, Copy)]
struct SeqStep {
    pose: &'static str,
    ticks: u64,
    sq_w: i32,
    sq_h: i32,
    lift: i32,
}

#[derive(Clone, Copy)]
struct LeapState {
    cx0: f32,
    cx1: f32,
    peak: f32,
    start_tick: u64,
    ticks: u64,
    land_onto: Option<usize>,
}

/// Minimal deterministic-free PRNG (xorshift64*) — zero external crates.
struct Rng(u64);
impl Rng {
    fn new() -> Self {
        let seed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self(seed | 1)
    }
    fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as f32) / ((1u32 << 24) as f32)
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.f32()
    }
    fn ticks_in(&mut self, min_ms: f32, max_ms: f32) -> u64 {
        (self.range(min_ms, max_ms) / TICK_MS).round().max(1.0) as u64
    }
}

fn current_hour_and_day() -> (u32, u64) {
    // Windows local hour approximation via offset isn't trivial without GetLocalTime;
    // main.rs passes actual local hour when constructing/updating World.
    let secs = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    (((secs / 3600) % 24) as u32, secs / 86400)
}

#[derive(Clone)]
pub struct Mascot {
    pub id: usize,
    pub species: Species,
    pub cx: f32, // logical screen X of mascot center (0..work_w)
    pub y: f32,  // logical offset upward from taskbar top (<= 0)
    pub vx: f32,
    pub vy: f32,
    pub rot: f32,
    pub bal_rot: f32,
    pub prev_cx: f32,

    pub dragging: bool,
    pub ballistic: bool,
    pub gravity_settle: bool,
    pub settle_target: Option<usize>,
    pub bounces: u8,
    pub throws: u8,
    pub last_throw_ms: f64,
    pub poke_count: u8,
    pub last_poke_ms: f64,
    pub awake_until_ms: f64,
    pub woke_on_down: bool,

    pub stacked_on: Option<usize>,
    pub perch_until_ms: f64,
    leap: Option<LeapState>,

    pub mirror: bool,
    pub dir_left: bool,
    pub patrol_dir: f32,
    pub pass_boost_until_ms: f64,

    pub override_pose: Option<&'static str>,
    pub override_until_ms: f64,
    pub override_rot: f32,
    pub clip_start_tick: u64,
    pub clip_param: Option<i32>,
    pub sym: Option<&'static str>,
    pub sym_until_ms: f64,

    seq: Vec<SeqStep>,
    pub seq_start_tick: u64,

    // Idle micro-behaviors
    pub phase_off: u64,
    pub blink_tick: i64,
    pub blink_double: bool,
    pub next_blink_tick: u64,
    pub breath_tick: i64,
    pub next_breath_tick: u64,
    pub twitch_tick: i64,
    pub twitch_len: u64,
    pub twitch_side: char,
    pub next_twitch_tick: u64,
    pub snap_tick: i64,
    pub snap_side: char,
    pub next_snap_tick: u64,
    pub glance_dir: i32,
    pub glance_until_ms: f64,
    pub glance_second: bool,
    pub next_glance_ms: f64,

    // Smart 3-min return state
    pub return_target_cx: Option<f32>,
    pub away_idle_ticks: u64,

    // Rendering / dirty tracking
    pub dirty_bitmap: bool,
    pub last_render_sig: String,
    pub buf: Vec<u32>,
    pub tmp: Vec<u32>,
    pub last_win_x: i32,
    pub last_win_y: i32,
}

impl Mascot {
    fn new(
        id: usize,
        species: Species,
        cx: f32,
        px: i32,
        phase_ticks: u64,
        phase_off: u64,
        rng: &mut Rng,
    ) -> Self {
        let bw = (CANVAS_GRID_W * px) as usize;
        let bh = (CANVAS_GRID_H * px) as usize;
        Self {
            id,
            species,
            cx,
            y: 0.0,
            vx: 0.0,
            vy: 0.0,
            rot: 0.0,
            bal_rot: 0.0,
            prev_cx: cx,
            dragging: false,
            ballistic: false,
            gravity_settle: false,
            settle_target: None,
            bounces: 0,
            throws: 0,
            last_throw_ms: -99_999.0,
            poke_count: 0,
            last_poke_ms: -99_999.0,
            awake_until_ms: 0.0,
            woke_on_down: false,
            stacked_on: None,
            perch_until_ms: 0.0,
            leap: None,
            mirror: false,
            dir_left: false,
            patrol_dir: if id % 2 == 0 { 1.0 } else { -1.0 },
            pass_boost_until_ms: 0.0,
            override_pose: None,
            override_until_ms: 0.0,
            override_rot: 0.0,
            clip_start_tick: 0,
            clip_param: None,
            sym: None,
            sym_until_ms: 0.0,
            seq: Vec::new(),
            seq_start_tick: 0,
            phase_off,
            blink_tick: -99,
            blink_double: false,
            next_blink_tick: phase_ticks + rng.ticks_in(2400.0, 6000.0),
            breath_tick: -99,
            next_breath_tick: phase_ticks + rng.ticks_in(2800.0, 4200.0),
            twitch_tick: -99,
            twitch_len: 1,
            twitch_side: 'R',
            next_twitch_tick: phase_ticks + rng.ticks_in(6000.0, 10000.0),
            snap_tick: -99,
            snap_side: 'R',
            next_snap_tick: phase_ticks + rng.ticks_in(8000.0, 12000.0),
            glance_dir: 0,
            glance_until_ms: 0.0,
            glance_second: false,
            next_glance_ms: (phase_ticks as f64) * 100.0 + rng.range(3000.0, 7000.0) as f64,
            return_target_cx: None,
            away_idle_ticks: 0,
            dirty_bitmap: true,
            last_render_sig: String::new(),
            buf: vec![0u32; bw * bh],
            tmp: vec![0u32; bw * bh],
            last_win_x: i32::MIN,
            last_win_y: i32::MIN,
        }
    }
}

pub struct World {
    pub work_left: i32,
    pub work_top: i32,
    pub work_w: i32,
    pub work_h: i32,
    pub px: i32,
    pub local_hour: u32,
    pub day_idx: u64,
    pub hab_seed: u64,
    pub hab_mode: &'static str,
    pub hab_buf: Vec<u32>,
    pub hab_dirty: bool,
    pub breath_t: f32,

    pub mascots: Vec<Mascot>,
    pub tick: u64,
    pub now_ms: f64,
    pub active_camp: &'static str,
    pub streaming: bool,
    pub snapshot: AiSnapshot,
    pub jobs: [Option<(u8, std::time::Instant)>; 5],
    pub has_error: bool,

    pub dozing: bool,
    pub last_activity_ms: f64,
    pub duet_until_ms: f64,
    pub theater_next_ms: f64,
    pub theater_cursor: usize,
    pub pair_cd_ms: std::collections::HashMap<String, f64>,
    pub chroma_cat: bool,
    pub chroma_phase: f32,
    rng: Rng,
}

impl World {
    pub fn new(
        work_left: i32,
        work_top: i32,
        work_w: i32,
        work_h: i32,
        px: i32,
        local_hour: u32,
    ) -> Self {
        let mut rng = Rng::new();
        let (_, day_idx) = current_hour_and_day();
        let hab_seed = rng.next_u64() % 60;
        let hab_mode = resolve_habitat_mode_for_time(local_hour, day_idx, hab_seed, false);

        // Species order matches dual-mascot-rig.js: k(cat) -> c(clawd) -> d(dragon) -> w(whale)
        let defs = [
            (Species::Cat, 14u64, 4u64),
            (Species::Clawd, 0, 0),
            (Species::Dragon, 23, 7),
            (Species::Whale, 31, 10),
            (Species::Buddy, 37, 12),
            (Species::Fish, 42, 15),
        ];

        let scale = px as f32 / 3.0;
        let right_anchor = work_w as f32 - 86.0 * scale;
        let spacing = 60.0 * scale;
        let mut mascots = Vec::with_capacity(defs.len());
        for (i, &(sp, pt, po)) in defs.iter().enumerate() {
            let cx = (right_anchor - (defs.len() - 1 - i) as f32 * spacing).max(40.0 * scale);
            mascots.push(Mascot::new(i, sp, cx, px, pt, po, &mut rng));
        }

        let hab_bw = (HAB_GRID_W * px) as usize;
        let hab_bh = (HAB_GRID_H * px) as usize;
        Self {
            work_left,
            work_top,
            work_w,
            work_h,
            px,
            local_hour,
            day_idx,
            hab_seed,
            hab_mode,
            hab_buf: vec![0u32; hab_bw * hab_bh],
            hab_dirty: true,
            breath_t: 0.0,
            mascots,
            tick: 0,
            now_ms: 0.0,
            active_camp: "gemini",
            streaming: false,
            snapshot: AiSnapshot::default(),
            jobs: [None; 5],
            has_error: false,
            dozing: false,
            last_activity_ms: 0.0,
            duet_until_ms: 0.0,
            theater_next_ms: 3800.0,
            theater_cursor: 0,
            pair_cd_ms: std::collections::HashMap::new(),
            chroma_cat: false,
            chroma_phase: 0.0,
            rng,
        }
    }

    #[inline]
    pub fn scale(&self) -> f32 {
        self.px as f32 / 3.0
    }

    #[inline]
    pub fn canvas_w_px(&self) -> i32 {
        CANVAS_GRID_W * self.px
    }

    #[inline]
    pub fn canvas_h_px(&self) -> i32 {
        CANVAS_GRID_H * self.px
    }

    #[inline]
    pub fn hab_w_px(&self) -> i32 {
        HAB_GRID_W * self.px
    }

    #[inline]
    pub fn hab_h_px(&self) -> i32 {
        HAB_GRID_H * self.px
    }

    #[inline]
    pub fn hab_win_pos(&self) -> (i32, i32) {
        let s = self.scale();
        let right_margin = (28.0 * s).round() as i32;
        let x = self.work_left + self.work_w - right_margin - self.hab_w_px();
        let y = self.work_top + self.work_h - self.hab_h_px();
        (x, y)
    }

    #[inline]
    pub fn mascot_win_pos(&self, id: usize, elapsed_ms: f32) -> (i32, i32) {
        let m = &self.mascots[id];
        // Interpolate only short ground steps between 100 ms animation ticks.
        // Physics, dragging and stacked actors need their live coordinates.
        let cx = if m.override_pose == Some("walk")
            && !m.dragging
            && !m.ballistic
            && m.leap.is_none()
            && m.stacked_on.is_none()
            && !self.has_rider(id)
            && (m.cx - m.prev_cx).abs() <= 4.5 * self.scale()
        {
            m.prev_cx + (m.cx - m.prev_cx) * (elapsed_ms / 100.0).clamp(0.0, 1.0)
        } else {
            m.cx
        };
        let cx_scr = self.work_left + cx.round() as i32;
        let foot_scr = self.work_top + self.work_h + m.y.round() as i32;
        let wx = cx_scr - ((8 + 9) * self.px); // center aligns with OX_GRID+8
        let wy = foot_scr - ((OY_GRID + 10) * self.px);
        (wx, wy)
    }

    fn bounds_cx(&self) -> (f32, f32) {
        let s = self.scale();
        let pad = 32.0 * s;
        (pad, (self.work_w as f32 - pad).max(pad + 80.0))
    }

    fn clamp_cx(&self, cx: f32) -> f32 {
        let (lo, hi) = self.bounds_cx();
        cx.clamp(lo, hi)
    }

    pub fn home_cx_for(&self, id: usize) -> f32 {
        let s = self.scale();
        let right_anchor = self.work_w as f32 - 86.0 * s;
        let spacing = 60.0 * s;
        let lead_id = self
            .mascots
            .iter()
            .position(|m| m.species.camp() == self.active_camp)
            .unwrap_or(0);
        if id == lead_id {
            return self.clamp_cx(right_anchor);
        }
        let mut slot = 1usize;
        for m in &self.mascots {
            if m.id == lead_id {
                continue;
            }
            if m.id == id {
                return self.clamp_cx(right_anchor - slot as f32 * spacing);
            }
            slot += 1;
        }
        self.clamp_cx(right_anchor)
    }

    pub fn has_rider(&self, id: usize) -> bool {
        self.mascots.iter().any(|m| m.stacked_on == Some(id))
    }

    pub fn tower_members(&self, any_id: usize) -> Vec<usize> {
        let mut root = any_id;
        let mut guard = 0;
        while let Some(p) = self.mascots[root].stacked_on {
            root = p;
            guard += 1;
            if guard > 8 {
                break;
            }
        }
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
        let chain = self.tower_members(any_id);
        *chain.first().unwrap_or(&any_id)
    }

    fn mount_step_px(&self, holder_id: usize) -> f32 {
        self.mascots[holder_id].species.mount_step_logical() * self.scale()
    }

    pub fn foot_y_of(&self, id: usize) -> f32 {
        let mut cur = id;
        let mut acc = 0.0f32;
        for _ in 0..8 {
            if let Some(base) = self.mascots[cur].stacked_on {
                acc -= self.mount_step_px(base);
                cur = base;
            } else {
                return self.mascots[cur].y + acc;
            }
        }
        self.mascots[cur].y + acc
    }

    fn sync_stack(&mut self) {
        let n = self.mascots.len();
        for root_id in 0..n {
            if self.mascots[root_id].stacked_on.is_some() {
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
                y_cur -= self.mount_step_px(prev);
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
                    && m.leap.is_none()
                    && m.y >= -3.0 * s
            })
            .map(|m| (m.id, m.cx, locked_id == Some(m.id)))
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
                self.mascots[id].cx = cx;
            }
        }
        self.sync_stack();
    }

    fn can_pair(&mut self, key: &str, cd_ms: f64) -> bool {
        let now = self.now_ms;
        if let Some(&until) = self.pair_cd_ms.get(key) {
            if now < until {
                return false;
            }
        }
        self.pair_cd_ms.insert(key.to_string(), now + cd_ms);
        true
    }

    fn play_seq(&mut self, id: usize, steps: Vec<SeqStep>) {
        let m = &mut self.mascots[id];
        m.seq = steps;
        m.seq_start_tick = self.tick + 1;
    }

    fn landing_steps(flat_ticks: u64) -> Vec<SeqStep> {
        vec![
            SeqStep {
                pose: "flat",
                ticks: flat_ticks,
                sq_w: 2,
                sq_h: 0,
                lift: 0,
            },
            SeqStep {
                pose: "idle",
                ticks: 1,
                sq_w: -2,
                sq_h: 1,
                lift: 0,
            },
            SeqStep {
                pose: "idle",
                ticks: 1,
                sq_w: 2,
                sq_h: -1,
                lift: 0,
            },
        ]
    }

    fn hop_steps(air_pose: &'static str) -> Vec<SeqStep> {
        vec![
            SeqStep {
                pose: "squash",
                ticks: 1,
                sq_w: 2,
                sq_h: -1,
                lift: 0,
            },
            SeqStep {
                pose: air_pose,
                ticks: 1,
                sq_w: -1,
                sq_h: 1,
                lift: -2,
            },
            SeqStep {
                pose: air_pose,
                ticks: 1,
                sq_w: 0,
                sq_h: 0,
                lift: -4,
            },
            SeqStep {
                pose: air_pose,
                ticks: 1,
                sq_w: 0,
                sq_h: 0,
                lift: -4,
            },
            SeqStep {
                pose: air_pose,
                ticks: 1,
                sq_w: 0,
                sq_h: 0,
                lift: -2,
            },
            SeqStep {
                pose: "idle",
                ticks: 1,
                sq_w: 2,
                sq_h: -1,
                lift: 0,
            },
        ]
    }

    fn start_clip(
        &mut self,
        id: usize,
        pose: &'static str,
        dur_ms: f64,
        sym: Option<&'static str>,
        dir_left: Option<bool>,
        mirror: bool,
        rot: f32,
        patrol_dir: Option<f32>,
    ) {
        let now = self.now_ms;
        let m = &mut self.mascots[id];
        m.override_pose = Some(pose);
        m.override_until_ms = now + dur_ms;
        m.override_rot = rot;
        m.mirror = mirror;
        if let Some(dl) = dir_left {
            m.dir_left = dl;
        }
        m.clip_start_tick = self.tick;
        m.clip_param = None;
        if let Some(s) = sym {
            m.sym = Some(s);
            m.sym_until_ms = now + dur_ms;
        }
        if let Some(pd) = patrol_dir {
            m.patrol_dir = pd;
            m.dir_left = pd < 0.0;
        }
    }

    fn rst_ent(&mut self, id: usize, keep_pose: bool, keep_seq: bool) {
        let m = &mut self.mascots[id];
        m.ballistic = false;
        m.gravity_settle = false;
        m.settle_target = None;
        m.leap = None;
        m.vx = 0.0;
        m.vy = 0.0;
        m.rot = 0.0;
        m.bounces = 0;
        if !keep_pose {
            m.override_pose = None;
            m.override_until_ms = 0.0;
        }
        m.override_rot = 0.0;
        m.bal_rot = 0.0;
        m.mirror = false;
        m.clip_param = None;
        if !keep_seq {
            m.seq.clear();
        }
    }

    fn is_free_ground(&self, id: usize) -> bool {
        let m = &self.mascots[id];
        !m.dragging && !m.ballistic && m.stacked_on.is_none() && m.leap.is_none() && m.y >= -0.5
    }

    fn stage_busy(&self) -> bool {
        self.streaming
            || self.has_error
            || self
                .mascots
                .iter()
                .any(|m| m.dragging || m.stacked_on.is_some())
    }

    fn is_late_night(&self) -> bool {
        self.local_hour >= 23 || self.local_hour < 5
    }

    pub fn mark_activity(&mut self) {
        self.last_activity_ms = self.now_ms;
        if self.dozing {
            self.wake_up();
        }
    }

    fn wake_up(&mut self) {
        if !self.dozing {
            return;
        }
        self.dozing = false;
        self.last_activity_ms = self.now_ms;
        for id in 0..self.mascots.len() {
            let pose = if self.mascots[id].species == Species::Whale {
                "whaleSpout"
            } else {
                "stretch"
            };
            let dur = if self.mascots[id].species == Species::Whale {
                1200.0
            } else {
                1100.0
            };
            self.start_clip(id, pose, dur, None, None, false, 0.0, None);
        }
    }

    fn start_doze(&mut self) {
        if self.dozing {
            return;
        }
        self.dozing = true;
        let pre = if self.is_late_night() {
            "nightSip"
        } else {
            "yawn"
        };
        let dur = if self.is_late_night() { 1800.0 } else { 1200.0 };
        for id in 0..self.mascots.len() {
            self.mascots[id].awake_until_ms = 0.0;
            if !self.mascots[id].dragging {
                self.start_clip(id, pre, dur, None, None, false, 0.0, None);
            }
        }
    }

    pub fn select(&mut self, mask: u8) {
        self.mascots.retain(|m| mask & (1 << m.species as u8) != 0);
        for (id, m) in self.mascots.iter_mut().enumerate() {
            m.id = id;
        }
        for id in 0..self.mascots.len() {
            let x = self.home_cx_for(id);
            self.mascots[id].cx = x;
            self.mascots[id].prev_cx = x;
        }
    }
    pub fn showcase(&mut self) {
        self.mark_activity();
        for id in 0..self.mascots.len() {
            if !self.is_free_ground(id) || self.has_rider(id) {
                continue;
            }
            let pose = match self.mascots[id].species {
                Species::Clawd => "nightSip",
                Species::Cat => "chaseDot",
                Species::Dragon => "dragonFlame",
                Species::Whale => "whaleSpout",
                Species::Buddy => "plant",
                Species::Fish => "drift",
            };
            self.start_clip(id, pose, 3400., None, None, false, 0., None);
        }
    }
    pub fn dispatch(&mut self, idx: usize, event: u8) {
        if idx >= 5 || !(1..=3).contains(&event) {
            return;
        }
        self.jobs[idx] = Some((event, std::time::Instant::now()));
        let Some(id) = self.mascots.iter().position(|m| m.species as usize == idx) else {
            return;
        };
        if !self.is_free_ground(id) {
            return;
        }
        self.mark_activity();
        let (pose, sym) = match event {
            1 => ("letter", "spark"),
            2 => ("happy", "heart"),
            _ => ("worry", "sweat"),
        };
        self.start_clip(id, pose, 2200., Some(sym), None, false, 0., None);
        if event == 2 && !self.has_rider(id) {
            self.play_seq(id, Self::hop_steps("happy"));
        }
        if event == 1 {
            if let Some(f) = self.mascots.iter().position(|m| m.species == Species::Fish) {
                if self.is_free_ground(f) {
                    self.start_clip(f, "wave", 1450., Some("note"), None, false, -8., None);
                }
            }
        }
    }
    pub fn apply_ai_snapshot(&mut self, snap: &AiSnapshot) {
        use crate::detector::Activity::*;
        self.streaming = false;
        self.has_error = false;
        for id in 0..self.mascots.len() {
            let sp = self.mascots[id].species;
            let idx = sp as usize;
            let mut status = snap.status[idx];
            if idx < 5 {
                if let Some((event, at)) = self.jobs[idx] {
                    if at.elapsed().as_secs() >= if event == 1 { 270 } else { 8 } {
                        self.jobs[idx] = None;
                    } else {
                        status = match event {
                            1 => Recent,
                            2 => Idle,
                            _ => Error,
                        };
                    }
                }
            }
            if idx == snap.latest && status != Idle {
                self.active_camp = sp.camp();
            }
            self.streaming |= status == Recent;
            self.has_error |= status == Error;
            if self.snapshot.status[idx] != status
                && (idx == 5 || self.jobs[idx].is_none())
                && self.is_free_ground(id)
            {
                match status {
                    Recent => {
                        self.start_clip(id, "happy", 650.0, Some("spark"), None, false, 0.0, None);
                        if !self.has_rider(id) {
                            self.play_seq(id, Self::hop_steps("happy"));
                        }
                    }
                    Error => {
                        self.start_clip(id, "worry", 900.0, Some("sweat"), None, false, 0.0, None)
                    }
                    Idle => {
                        self.start_clip(id, "idle", 700.0, Some("note"), None, false, 0.0, None)
                    }
                }
            }
        }
        self.snapshot = *snap;
        for (i, job) in self.jobs.iter().enumerate() {
            if let Some((event, _)) = job {
                self.snapshot.status[i] = match event {
                    1 => Recent,
                    2 => Idle,
                    _ => Error,
                };
            }
        }
        if self.streaming || self.has_error {
            self.mark_activity();
        }
    }

    pub fn update_local_hour(&mut self, hour: u32) {
        self.local_hour = hour;
        let (_, day) = current_hour_and_day();
        self.day_idx = day;
        let next = resolve_habitat_mode_for_time(hour, day, self.hab_seed, false);
        if next != self.hab_mode {
            self.hab_mode = next;
            self.hab_dirty = true;
        }
    }

    /// **60 Hz physics loop**: silky smooth falling, bouncing, velocity throwing, gravity settle, and lantern breath!
    pub fn step_physics_60hz(&mut self, dt_ms: f32) {
        let dt = dt_ms.clamp(4.0, 40.0);
        // Scale by actual elapsed time even above 120 Hz.
        let k = dt / 16.6667;
        self.now_ms += dt as f64;
        self.breath_t += dt * 0.0013;

        // Smooth lantern breath update (~8Hz keeps DWM traffic minimal and glow smooth)
        if ((self.now_ms / 120.0) as u64) != (((self.now_ms - dt as f64) / 120.0) as u64) {
            if matches!(
                self.hab_mode,
                "lamp" | "lantern" | "candle" | "campfire" | "crystal" | "starjar"
            ) {
                self.hab_dirty = true;
            }
        }

        let s = self.scale();
        let (lo, hi) = self.bounds_cx();
        let max_lift = (self.work_h as f32 - 48.0 * s).max(180.0 * s);
        let n = self.mascots.len();

        let mut landed_any = false;
        for i in 0..n {
            if !self.mascots[i].ballistic || self.mascots[i].dragging {
                continue;
            }

            if self.mascots[i].gravity_settle {
                let target_id = self.mascots[i].settle_target;
                let mut valid_holder = None;
                if let Some(tid) = target_id {
                    if !self.mascots[tid].dragging && !self.tower_members(tid).contains(&i) {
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
                        self.mascots[i].stacked_on = Some(h);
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
                vx = -0.45 * vx;
            } else if cx > hi {
                cx = hi;
                vx = -0.45 * vx;
            }
            if y < -max_lift {
                y = -max_lift;
                vy = -0.45 * vy;
            }
            self.mascots[i].cx = cx;
            self.mascots[i].y = y;
            self.mascots[i].vx = vx;
            self.mascots[i].vy = vy;

            // Mid-air snap onto tower when descending gently
            if vy >= 0.0 && self.try_snap_onto_tower(i) {
                landed_any = true;
                continue;
            }

            // Mid-air bump with another grounded mascot
            for j in 0..n {
                if j == i {
                    continue;
                }
                let ok = !self.mascots[j].dragging
                    && self.mascots[j].stacked_on.is_none()
                    && self.mascots[i].stacked_on.is_none()
                    && (self.mascots[i].cx - self.mascots[j].cx).abs() < 42.0 * s
                    && (self.mascots[i].y - self.mascots[j].y).abs() < 22.0 * s
                    && ((self.mascots[i].cx < self.mascots[j].cx && vx > 0.35 * s)
                        || (self.mascots[i].cx >= self.mascots[j].cx && vx < -0.35 * s));
                if ok && self.can_pair("ballistic", 650.0) {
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
                        "wow",
                        800.0,
                        Some("bang"),
                        Some(sign < 0.0),
                        false,
                        0.0,
                        None,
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
                    self.rst_ent(i, true, false);
                    let steps = Self::landing_steps(if impact > 1.2 * s || bounces > 0 {
                        2
                    } else {
                        1
                    });
                    self.play_seq(i, steps);
                    if throws >= 3 {
                        self.mascots[i].throws = 0;
                        self.start_clip(i, "angry", 1600.0, Some("vein"), None, false, 0.0, None);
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
        }
    }

    fn try_snap_onto_tower(&mut self, mover: usize) -> bool {
        if self.mascots[mover].dragging {
            return false;
        }
        let s = self.scale();
        let mover_chain = self.tower_members(mover);
        let mover_cx = self.mascots[mover].cx;
        let mover_y = self.mascots[mover].y;
        for cand in 0..self.mascots.len() {
            let root = self.tower_root(cand);
            if mover_chain.contains(&root) {
                continue;
            }
            if self.mascots[root].dragging
                || self.mascots[root].ballistic
                || self.mascots[root].y < -4.0 * s
            {
                continue;
            }
            let top = self.stack_top(root);
            if self.mascots[top].dragging || self.mascots[top].ballistic {
                continue;
            }
            let perch_y = self.foot_y_of(top) - self.mount_step_px(top);
            if (mover_cx - self.mascots[top].cx).abs() <= 28.0 * s
                && mover_y >= perch_y - 24.0 * s
                && mover_y <= perch_y + 20.0 * s
            {
                self.rst_ent(mover, false, false);
                self.mascots[mover].stacked_on = Some(top);
                self.mascots[mover].y = 0.0;
                self.mascots[mover].perch_until_ms = 0.0;
                self.start_clip(mover, "happy", 950.0, Some("heart"), None, false, 0.0, None);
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
                self.sync_stack();
                return true;
            }
        }
        false
    }

    fn launch_ballistic(&mut self, id: usize, vx: f32, vy: f32) {
        let s = self.scale();
        if vx.hypot(vy) > 2.2 * s {
            self.dismount_riders_side_hop(id);
        }
        self.rst_ent(id, true, true);
        let m = &mut self.mascots[id];
        m.ballistic = true;
        m.gravity_settle = false;
        m.vx = vx.clamp(-18.0 * s, 18.0 * s);
        m.vy = vy.clamp(-18.0 * s, 18.0 * s);
        m.override_pose = Some("dangle");
        m.override_until_ms = self.now_ms + 3000.0;
    }

    pub fn detach_with_gravity_settle(&mut self, pulled: usize) {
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
            self.mascots[r].perch_until_ms = 0.0;
            self.rst_ent(r, false, false);
            self.mascots[r].cx = rcx;
            self.mascots[r].y = fy;
            self.mascots[r].ballistic = true;
            self.mascots[r].gravity_settle = true;
            self.mascots[r].settle_target = lower_holder;
            self.mascots[r].vy = 0.65 * self.scale();
        }
        self.mascots[pulled].stacked_on = None;
        self.mascots[pulled].perch_until_ms = 0.0;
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
            self.mascots[rid].perch_until_ms = 0.0;
            self.rst_ent(rid, false, false);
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

    /// **10 Hz animation tick** (exact original `TICK = 100ms`): micro-behaviors, encounters, theater, 3-min return!
    pub fn step_anim_tick(&mut self) {
        self.tick = self.tick.wrapping_add(1);
        let now = self.now_ms;
        let s = self.scale();

        // Update stack balance tilt
        for i in 0..self.mascots.len() {
            let base = self.mascots[i].stacked_on;
            let target = match base {
                Some(b) => (-(self.mascots[b].cx - self.mascots[b].prev_cx) * 4.0).clamp(-8.0, 8.0),
                None => 0.0,
            };
            let br = self.mascots[i].bal_rot;
            self.mascots[i].bal_rot = if target.abs() >= br.abs() {
                target
            } else {
                br * 0.55 + target * 0.45
            };
            if self.mascots[i].bal_rot.abs() < 0.4 {
                self.mascots[i].bal_rot = 0.0;
            }
        }
        for m in &mut self.mascots {
            m.prev_cx = m.cx;
        }

        if self.chroma_cat && !self.dozing && self.tick % 3 == 0 {
            self.chroma_phase = (self.chroma_phase + 1.0 / 12.0).rem_euclid(1.0);
        }

        // Doze check
        let doze_ms = if self.is_late_night() {
            DOZE_AFTER_NIGHT_TICKS as f64 * 100.0
        } else {
            DOZE_AFTER_TICKS as f64 * 100.0
        };
        if self.stage_busy() {
            self.last_activity_ms = now;
            if self.dozing {
                self.wake_up();
            }
        } else if !self.dozing && now - self.last_activity_ms > doze_ms {
            self.start_doze();
        }

        // Per-actor tick updates: walk, smart 3-min return, auto-perch dismount, leapfrog
        let n = self.mascots.len();
        let mut moved_any = false;
        let (lo, hi) = self.bounds_cx();

        for i in 0..n {
            // Expire clip overrides
            if self.mascots[i].override_pose.is_some() && now >= self.mascots[i].override_until_ms {
                self.mascots[i].override_pose = None;
                self.mascots[i].override_rot = 0.0;
                self.mascots[i].mirror = false;
                self.mascots[i].clip_param = None;
            }
            if self.mascots[i].sym.is_some() && now >= self.mascots[i].sym_until_ms {
                self.mascots[i].sym = None;
            }

            // Auto-perch dismount after ~7.6s
            if self.mascots[i].stacked_on.is_some()
                && self.mascots[i].perch_until_ms > 0.0
                && now >= self.mascots[i].perch_until_ms
                && !self.mascots[i].dragging
            {
                let fy = self.foot_y_of(i);
                let dir = if self.mascots[i].species == Species::Cat {
                    1.0
                } else {
                    -1.0
                };
                self.mascots[i].perch_until_ms = 0.0;
                self.mascots[i].stacked_on = None;
                self.rst_ent(i, false, false);
                self.mascots[i].y = fy;
                self.mascots[i].ballistic = true;
                self.mascots[i].vx = dir * 2.8 * s;
                self.mascots[i].vy = -3.6 * s;
                continue;
            }

            // Parabolic leapfrog / autoPerch
            if let Some(lp) = self.mascots[i].leap {
                if !self.mascots[i].dragging {
                    let k =
                        ((self.tick - lp.start_tick + 1) as f32 / lp.ticks.max(1) as f32).min(1.0);
                    self.mascots[i].cx = (lp.cx0 + (lp.cx1 - lp.cx0) * k).clamp(lo, hi);
                    self.mascots[i].y = -(lp.peak * (std::f32::consts::PI * k).sin()).round();
                    if k >= 1.0 {
                        self.mascots[i].leap = None;
                        self.mascots[i].y = 0.0;
                        if let Some(holder) = lp.land_onto {
                            if !self.mascots[holder].dragging
                                && self.tower_members(holder).len() < n
                            {
                                self.mascots[i].stacked_on = Some(holder);
                                self.mascots[i].perch_until_ms = now + 7600.0;
                                self.mascots[i].sym = Some("heart");
                                self.mascots[i].sym_until_ms = now + 1000.0;
                                self.play_seq(
                                    i,
                                    vec![SeqStep {
                                        pose: "happy",
                                        ticks: 1,
                                        sq_w: 2,
                                        sq_h: -1,
                                        lift: 0,
                                    }],
                                );
                            } else {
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
                            }
                        } else {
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
                        }
                        moved_any = true;
                    }
                    continue;
                }
            }

            // Smart 3-minute idle return + top-down unstack rule
            let has_rider = self.has_rider(i);
            let is_free = self.is_free_ground(i);
            if !self.dozing && is_free {
                let home = self.home_cx_for(i);
                let dx = home - self.mascots[i].cx;
                let has_non_walk_clip = matches!(self.mascots[i].override_pose, Some(p) if p != "walk" && now < self.mascots[i].override_until_ms);

                if has_rider {
                    // Bottom mascot stays rock-steady! If returning, top rider hops off rightward first.
                    if self.mascots[i].return_target_cx.is_some() {
                        let top = self.stack_top(i);
                        if top != i && !self.mascots[top].dragging && !self.mascots[top].ballistic {
                            let fy = self.foot_y_of(top);
                            self.mascots[top].stacked_on = None;
                            self.mascots[top].perch_until_ms = 0.0;
                            self.mascots[top].return_target_cx = None;
                            self.rst_ent(top, false, false);
                            self.mascots[top].y = fy;
                            self.mascots[top].ballistic = true;
                            self.mascots[top].vx = 3.2 * s;
                            self.mascots[top].vy = -3.8 * s;
                        }
                    }
                    self.mascots[i].away_idle_ticks = 0;
                } else if let Some(target) = self.mascots[i].return_target_cx {
                    if !has_non_walk_clip {
                        let rem = target - self.mascots[i].cx;
                        if rem.abs() <= 3.0 * s {
                            self.mascots[i].cx = target;
                            self.mascots[i].return_target_cx = None;
                            self.mascots[i].away_idle_ticks = 0;
                            if self.mascots[i].override_pose == Some("walk") {
                                self.mascots[i].override_pose = None;
                                self.mascots[i].override_until_ms = 0.0;
                            }
                            self.mascots[i].dir_left = false;
                        } else {
                            let dir = if rem > 0.0 { 1.0 } else { -1.0 };
                            let speed = (if rem.abs() > 480.0 * s {
                                4.4
                            } else if rem.abs() > 200.0 * s {
                                3.0
                            } else {
                                2.0
                            }) * s;
                            self.mascots[i].cx =
                                (self.mascots[i].cx + dir * speed.min(rem.abs())).clamp(lo, hi);
                            self.mascots[i].patrol_dir = dir;
                            self.mascots[i].dir_left = dir < 0.0;
                            self.mascots[i].override_pose = Some("walk");
                            self.mascots[i].override_until_ms = now + 450.0;
                            moved_any = true;
                        }
                    }
                } else if !self.streaming
                    && !has_non_walk_clip
                    && dx.abs() > 56.0 * s
                    && self.mascots[i].override_pose != Some("walk")
                {
                    self.mascots[i].away_idle_ticks += 1;
                    if self.mascots[i].away_idle_ticks >= RETURN_IDLE_TICKS {
                        self.mascots[i].return_target_cx = Some(home);
                        self.mascots[i].away_idle_ticks = 0;
                    }
                } else if dx.abs() <= 56.0 * s {
                    self.mascots[i].away_idle_ticks = 0;
                }
            }

            // Patrol step during ambient Walk clip (never move while pinned under a rider!)
            if self.mascots[i].override_pose == Some("walk")
                && now < self.mascots[i].override_until_ms
                && self.mascots[i].return_target_cx.is_none()
                && !has_rider
                && is_free
            {
                let boost = if now < self.mascots[i].pass_boost_until_ms {
                    1.55
                } else {
                    1.0
                };
                let step = 1.4 * s * boost;
                let dir = self.mascots[i].patrol_dir;
                self.mascots[i].cx = (self.mascots[i].cx + dir * step).clamp(lo, hi);
                self.mascots[i].dir_left = dir < 0.0;
                if self.mascots[i].cx <= lo + 2.0 * s || self.mascots[i].cx >= hi - 2.0 * s {
                    self.mascots[i].patrol_dir *= -1.0;
                }
                moved_any = true;
            }
        }

        // Pair encounters (bump / leapfrog / autoPerch / greetTurn)
        if !self.dozing && now >= self.duet_until_ms {
            self.check_pair_encounters();
        }

        // Ambient mini-theater (daily pool + eggs + duets)
        if !self.dozing && !self.stage_busy() && now >= self.theater_next_ms {
            self.run_next_theater();
            self.theater_next_ms = now + self.rng.range(4600.0, 7200.0) as f64;
        }

        self.sync_stack();
        if moved_any {
            self.enforce_ground_separation(None);
        }
    }

    fn check_pair_encounters(&mut self) {
        let s = self.scale();
        let now = self.now_ms;
        let contact = 46.0 * s;
        let n = self.mascots.len();
        for i in 0..n {
            if !self.is_free_ground(i) || self.has_rider(i) {
                continue;
            }
            let w_a = self.mascots[i].override_pose == Some("walk")
                && now < self.mascots[i].override_until_ms;
            for j in (i + 1)..n {
                if !self.is_free_ground(j) {
                    continue;
                }
                let w_b = self.mascots[j].override_pose == Some("walk")
                    && now < self.mascots[j].override_until_ms;
                if !w_a && !w_b {
                    continue;
                }
                let dx = self.mascots[j].cx - self.mascots[i].cx;
                if dx.abs() >= contact {
                    continue;
                }
                let sign = if dx >= 0.0 { 1.0 } else { -1.0 };
                let d_a = self.mascots[i].patrol_dir;
                let d_b = self.mascots[j].patrol_dir;

                // Head-on bump
                if w_a && w_b && d_a * sign > 0.0 && d_b * sign < 0.0 && !self.has_rider(j) {
                    let key = format!("bump:{i}:{j}");
                    if self.can_pair(&key, 1200.0) {
                        self.mascots[i].cx = self.clamp_cx(self.mascots[i].cx - sign * 5.0 * s);
                        self.mascots[j].cx = self.clamp_cx(self.mascots[j].cx + sign * 5.0 * s);
                        self.mascots[i].sym = Some("bang");
                        self.mascots[j].sym = Some("spark");
                        self.mascots[i].sym_until_ms = now + 850.0;
                        self.mascots[j].sym_until_ms = now + 850.0;
                        self.mascots[i].patrol_dir = -sign;
                        self.mascots[j].patrol_dir = sign;
                        self.play_seq(
                            i,
                            vec![
                                SeqStep {
                                    pose: "squash",
                                    ticks: 1,
                                    sq_w: 2,
                                    sq_h: -1,
                                    lift: 0,
                                },
                                SeqStep {
                                    pose: "wow",
                                    ticks: 2,
                                    sq_w: -1,
                                    sq_h: 1,
                                    lift: -2,
                                },
                                SeqStep {
                                    pose: "idle",
                                    ticks: 1,
                                    sq_w: 1,
                                    sq_h: -1,
                                    lift: 0,
                                },
                            ],
                        );
                        self.play_seq(
                            j,
                            vec![
                                SeqStep {
                                    pose: "squash",
                                    ticks: 1,
                                    sq_w: 2,
                                    sq_h: -1,
                                    lift: 0,
                                },
                                SeqStep {
                                    pose: "tilt",
                                    ticks: 2,
                                    sq_w: -1,
                                    sq_h: 1,
                                    lift: -2,
                                },
                                SeqStep {
                                    pose: "idle",
                                    ticks: 1,
                                    sq_w: 1,
                                    sq_h: -1,
                                    lift: 0,
                                },
                            ],
                        );
                        return;
                    }
                }

                // Pass-by obstacle encounter (leapfrog / autoPerch / greetTurn)
                let mover_opt = if w_a && !w_b && d_a * sign > 0.0 {
                    Some((i, j, d_a))
                } else if w_b && !w_a && d_b * sign < 0.0 {
                    Some((j, i, d_b))
                } else {
                    None
                };
                if let Some((mover, obs, dir)) = mover_opt {
                    let key = format!("pass:{mover}:{obs}");
                    if self.can_pair(&key, 1500.0) {
                        self.trigger_obstacle(mover, obs, dir);
                        return;
                    }
                }
            }
        }
    }

    fn trigger_obstacle(&mut self, mover: usize, obs: usize, dir: f32) {
        let s = self.scale();
        let (lo, hi) = self.bounds_cx();
        let obs_root = self.tower_root(obs);
        let obs_len = self.tower_members(obs_root).len();
        let land_cx = self.mascots[obs_root].cx + dir * 56.0 * s;
        let can_leap = land_cx >= lo + 2.0 * s && land_cx <= hi - 2.0 * s;
        let can_perch = self.tower_members(mover).len() == 1 && obs_len < self.mascots.len();
        let roll = self.rng.f32();
        let action = if can_leap && can_perch {
            if roll < 0.42 {
                "leapfrog"
            } else if roll < 0.74 {
                "autoPerch"
            } else {
                "greetTurn"
            }
        } else if can_leap {
            if roll < 0.58 {
                "leapfrog"
            } else {
                "greetTurn"
            }
        } else if can_perch {
            if roll < 0.52 {
                "autoPerch"
            } else {
                "greetTurn"
            }
        } else {
            "greetTurn"
        };

        match action {
            "leapfrog" => {
                let peak = (26.0 + (obs_len as f32 - 1.0).max(0.0) * 14.0).min(62.0) * s;
                self.rst_ent(mover, true, true);
                self.mascots[mover].leap = Some(LeapState {
                    cx0: self.mascots[mover].cx,
                    cx1: land_cx,
                    peak,
                    start_tick: self.tick,
                    ticks: 6,
                    land_onto: None,
                });
                self.mascots[mover].sym = Some("spark");
                self.mascots[mover].sym_until_ms = self.now_ms + 750.0;
            }
            "autoPerch" => {
                let top = self.stack_top(obs_root);
                let peak = ((self.foot_y_of(top) - self.mount_step_px(top)).abs() + 10.0 * s)
                    .max(26.0 * s);
                self.rst_ent(mover, true, true);
                self.mascots[mover].leap = Some(LeapState {
                    cx0: self.mascots[mover].cx,
                    cx1: self.mascots[top].cx,
                    peak,
                    start_tick: self.tick,
                    ticks: 5,
                    land_onto: Some(top),
                });
            }
            _ => {
                let pose = if self.mascots[mover].species == Species::Clawd {
                    "wave"
                } else {
                    "tilt"
                };
                self.start_clip(
                    mover,
                    pose,
                    560.0,
                    Some("note"),
                    Some(dir < 0.0),
                    false,
                    if pose == "tilt" { -8.0 } else { 0.0 },
                    Some(-dir),
                );
            }
        }
    }

    fn run_next_theater(&mut self) {
        let now = self.now_ms;
        let all_idle = self
            .mascots
            .iter()
            .all(|m| m.override_pose.is_none() || now >= m.override_until_ms);
        if all_idle && self.rng.f32() < 0.30 {
            self.duet_until_ms = now + 2400.0;
            for i in 0..self.mascots.len() {
                match self.mascots[i].species {
                    Species::Dragon => self.start_clip(
                        i,
                        "dragonFlame",
                        2200.0,
                        Some("spark"),
                        None,
                        false,
                        0.0,
                        None,
                    ),
                    Species::Whale => self.start_clip(
                        i,
                        "whaleSpout",
                        2200.0,
                        Some("heart"),
                        None,
                        false,
                        0.0,
                        None,
                    ),
                    Species::Cat => {
                        self.start_clip(i, "chatGreet", 2400.0, Some("note"), None, true, 0.0, None)
                    }
                    Species::Clawd | Species::Buddy | Species::Fish => self.start_clip(
                        i,
                        "chatGreet",
                        2400.0,
                        Some("heart"),
                        None,
                        false,
                        0.0,
                        None,
                    ),
                }
            }
            return;
        }
        if self.mascots.is_empty() {
            return;
        }
        let target = self.theater_cursor % self.mascots.len();
        self.theater_cursor += 1;
        if self.mascots[target].override_pose.is_some()
            && now < self.mascots[target].override_until_ms
        {
            return;
        }
        if self.rng.f32() < 0.06 {
            let egg = EGGS[(self.rng.next_u64() as usize) % EGGS.len()];
            self.start_clip(target, egg, 3800.0, None, None, false, 0.0, None);
            return;
        }
        let pool: &[&'static str] = match self.mascots[target].species {
            Species::Clawd => &DAILY_CLAWD,
            Species::Buddy => &["plant", "plant", "letter", "walk", "wave"],
            Species::Fish => &["drift", "drift", "butterfly", "walk", "wave"],
            Species::Cat => &DAILY_CAT,
            Species::Dragon => &DAILY_DRAGON,
            Species::Whale => &DAILY_WHALE,
        };
        let mut clip = pool[(self.rng.next_u64() as usize) % pool.len()];
        // Pinned bottom mascots never start walking!
        if clip == "walk" && (self.has_rider(target) || self.mascots[target].stacked_on.is_some()) {
            clip = "wave";
        }
        let dur = match clip {
            "wave" => 1500.0,
            "yawn" => 1300.0,
            "yawnStretch" => 2200.0,
            "dragonFlame" | "whaleSpout" => 2400.0,
            _ => 3400.0,
        };
        let dir = if self.rng.f32() < 0.5 { -1.0 } else { 1.0 };
        self.start_clip(target, clip, dur, None, None, false, 0., Some(dir));
        let _ = DAILY_BASE;
    }

    pub fn trigger_poke(&mut self, id: usize) {
        let now = self.now_ms;
        let woke = self.mascots[id].woke_on_down || self.dozing;
        self.mascots[id].woke_on_down = false;
        if woke {
            self.mascots[id].awake_until_ms = now + 20_000.0;
        }
        self.mark_activity();
        if woke {
            self.mascots[id].poke_count = 0;
            self.mascots[id].last_poke_ms = now;
            self.start_clip(id, "sulk", 1100.0, Some("vein"), None, true, 0.0, None);
            return;
        }
        if now - self.mascots[id].last_poke_ms > 4500.0 {
            self.mascots[id].poke_count = 0;
        }
        self.mascots[id].poke_count += 1;
        self.mascots[id].last_poke_ms = now;
        let in_tower = self.tower_members(id).len() >= 2;
        let count = self.mascots[id].poke_count;
        match count {
            1 => {
                let sp = self.mascots[id].species;
                let r = self.rng.f32();
                let pose = if sp == Species::Cat && r < 0.45 {
                    "groom"
                } else if sp == Species::Dragon && r < 0.55 {
                    "dragonFlame"
                } else if sp == Species::Whale && r < 0.55 {
                    "whaleSpout"
                } else {
                    "happy"
                };
                let dur = if pose == "dragonFlame" || pose == "whaleSpout" {
                    1400.0
                } else {
                    750.0
                };
                self.start_clip(id, pose, dur, Some("spark"), None, false, 0.0, None);
                if !in_tower {
                    self.launch_ballistic(id, 0.0, -4.4 * self.scale());
                }
            }
            2 => {
                self.rst_ent(id, true, true);
                self.start_clip(id, "jiggle", 950.0, Some("note"), None, false, 0.0, None);
            }
            3 => {
                self.rst_ent(id, true, true);
                self.start_clip(id, "tilt", 1100.0, Some("q"), None, false, -9.0, None);
            }
            4 => {
                self.start_clip(id, "wow", 950.0, Some("bang"), None, false, 0.0, None);
                if !in_tower {
                    self.launch_ballistic(id, 0.0, -3.2 * self.scale());
                }
            }
            _ => {
                self.mascots[id].poke_count = 0;
                self.start_clip(id, "sulk", 3200.0, Some("vein"), None, true, 0.0, None);
            }
        }
    }

    pub fn feed_actor(&mut self, id: usize, coffee: bool) {
        self.mark_activity();
        self.mascots[id].poke_count = 0;
        let pose = if coffee { "feedCoffee" } else { "feedDonut" };
        self.start_clip(id, pose, 2200.0, Some("heart"), None, false, 0.0, None);
    }

    pub fn finish_drag(&mut self, id: usize, release_vx: f32, release_vy: f32) {
        let s = self.scale();
        self.mascots[id].dragging = false;
        self.mascots[id].away_idle_ticks = 0;
        self.mascots[id].return_target_cx = None;
        self.mascots[id].woke_on_down = false;
        self.mark_activity();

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

    fn resolve_pose(&mut self, id: usize) -> (&'static str, i32, i32, i32) {
        let now = self.now_ms;
        let m = &mut self.mascots[id];
        if m.dragging {
            return ("dangle", 0, 0, 0);
        }
        if !m.seq.is_empty() {
            let mut k = self.tick.saturating_sub(m.seq_start_tick);
            for st in &m.seq {
                if k < st.ticks {
                    return (st.pose, st.sq_w, st.sq_h, st.lift);
                }
                k -= st.ticks;
            }
            m.seq.clear();
        }
        if m.leap.is_some() {
            return ("spinHop", 0, 0, 0);
        }
        if let Some(op) = m.override_pose {
            if now < m.override_until_ms {
                return (op, 0, 0, 0);
            }
        }
        let activity = self.snapshot.status[m.species as usize];
        let is_worker = activity == crate::detector::Activity::Recent;
        let awake = now < m.awake_until_ms;
        if activity == crate::detector::Activity::Error {
            return ("angry", 0, 0, 0);
        }
        if self.streaming && m.species != Species::Fish {
            if is_worker {
                return ("write", 0, 0, 0);
            }
            if awake {
                return ("idle", 0, 0, 0);
            }
            return if matches!(m.species, Species::Cat | Species::Whale) {
                ("loaf", 0, 0, 0)
            } else {
                ("sleep", 0, 0, 0)
            };
        }
        if self.dozing {
            return ("sleep", 0, 0, 0);
        }
        if !is_worker
            && !awake
            && matches!(m.species, Species::Cat | Species::Whale)
            && ((now as u64 / 9000) % 2 == 1)
        {
            return ("loaf", 0, 0, 0);
        }
        ("idle", 0, 0, 0)
    }

    /// Re-rasterize only mascots whose pose/frame/light/rotation actually changed (0 CPU when idle!).
    pub fn update_render_buffers(&mut self) {
        let now = self.now_ms;
        let tick = self.tick;
        let bw = self.canvas_w_px();
        let bh = self.canvas_h_px();
        let px = self.px;
        let stage_w = self.work_w as f32;
        let hab_mode = self.hab_mode;
        let late_night = self.is_late_night();

        if self.hab_dirty {
            let hab_w = self.hab_w_px();
            let hab_h = self.hab_h_px();
            render_habitat_buffer(&mut self.hab_buf, hab_w, hab_h, px, hab_mode, self.breath_t);
            self.hab_dirty = false;
        }

        for id in 0..self.mascots.len() {
            let (pose, sq_w, mut sq_h, lift) = self.resolve_pose(id);
            let has_rider = self.has_rider(id);
            let effective_pose = if has_rider && pose == "idle" {
                "squash"
            } else {
                pose
            };
            if has_rider && pose != "idle" && sq_h == 0 {
                sq_h = -1;
            }

            let is_stacked = self.mascots[id].stacked_on.is_some();
            let fy = self.foot_y_of(id);
            let m = &mut self.mascots[id];
            if is_stacked && pose == "idle" && m.bal_rot.abs() > 1.5 {
                // exact balance pose when tower sways
            }

            // Idle micro-behaviors
            if tick >= m.next_blink_tick {
                m.blink_tick = tick as i64;
                m.blink_double = self.rng.f32() < 0.15;
                m.next_blink_tick =
                    tick + self.rng.ticks_in(2400.0, 6000.0) + if m.blink_double { 5 } else { 3 };
            }
            let bk = tick as i64 - m.blink_tick;
            let blink_stage = if m.blink_double {
                if bk >= 0 && (bk as usize) < BLINK_DOUBLE.len() {
                    Some(BLINK_DOUBLE[bk as usize])
                } else {
                    None
                }
            } else if bk >= 0 && (bk as usize) < BLINK_SINGLE.len() {
                Some(BLINK_SINGLE[bk as usize])
            } else {
                None
            };

            let idle_now = pose == "idle" && m.seq.is_empty() && !m.dragging;
            let mut breath = false;
            let mut ear_twitch = None;
            let mut claw_snap = None;
            let mut glance = 0;

            if idle_now {
                if tick >= m.next_breath_tick {
                    m.breath_tick = tick as i64;
                    m.next_breath_tick = tick + self.rng.ticks_in(2800.0, 4200.0);
                }
                let brk = tick as i64 - m.breath_tick;
                breath = (0..2).contains(&brk);

                if matches!(m.species, Species::Cat | Species::Dragon | Species::Whale) {
                    if tick >= m.next_twitch_tick {
                        m.twitch_tick = tick as i64;
                        m.twitch_len = if self.rng.f32() < 0.5 { 1 } else { 2 };
                        m.twitch_side = if self.rng.f32() < 0.5 { 'L' } else { 'R' };
                        m.next_twitch_tick = tick + self.rng.ticks_in(6000.0, 10000.0);
                    }
                    let tk = tick as i64 - m.twitch_tick;
                    if tk >= 0 && (tk as u64) < m.twitch_len {
                        ear_twitch = Some(m.twitch_side);
                    }
                }
                if matches!(m.species, Species::Clawd | Species::Dragon | Species::Whale) {
                    if tick >= m.next_snap_tick {
                        m.snap_tick = tick as i64;
                        m.snap_side = if self.rng.f32() < 0.5 { 'L' } else { 'R' };
                        m.next_snap_tick = tick + self.rng.ticks_in(8000.0, 12000.0);
                    }
                    let sk = tick as i64 - m.snap_tick;
                    if (0..4).contains(&sk) && sk % 2 == 0 {
                        claw_snap = Some(m.snap_side);
                    }
                }
                if m.glance_dir == 0 && now >= m.next_glance_ms {
                    m.glance_dir = if self.rng.f32() < 0.5 { -1 } else { 1 };
                    m.glance_until_ms = now + self.rng.range(600.0, 1800.0) as f64;
                    m.glance_second = self.rng.f32() < 0.3;
                }
                if m.glance_dir != 0 && now >= m.glance_until_ms {
                    if m.glance_second {
                        m.glance_dir = -m.glance_dir;
                        m.glance_until_ms = now + self.rng.range(500.0, 1400.0) as f64;
                        m.glance_second = false;
                    } else {
                        m.glance_dir = 0;
                        m.next_glance_ms = now + self.rng.range(4000.0, 9000.0) as f64;
                    }
                }
                glance = m.glance_dir;
            } else {
                m.glance_dir = 0;
            }

            let sym: Option<&str> = if m.sym.is_some() && now < m.sym_until_ms {
                m.sym
            } else if self.dozing && pose == "sleep" {
                if late_night {
                    Some(if ((tick + m.phase_off) % 12) < 6 {
                        "sleepBubble0"
                    } else {
                        "sleepBubble1"
                    })
                } else {
                    match (tick + m.phase_off * 2) % 18 {
                        0..=3 => Some("dozeZ0"),
                        4..=7 => Some("dozeZ1"),
                        8..=11 => Some("dozeZ2"),
                        _ => None,
                    }
                }
            } else if matches!(pose, "sleep" | "loaf") {
                Some(if tick % 8 < 4 { "z1" } else { "z2" })
            } else if pose == "angry" {
                Some("vein")
            } else {
                None
            };

            let local_tick = if pose == "write" {
                if self.snapshot.intense[m.species as usize] {
                    tick
                } else {
                    tick / 2
                }
            } else {
                tick
            };
            let clip_tick = tick.saturating_sub(m.clip_start_tick) as i64;
            let sulk_jit = if effective_pose == "sulk" && tick % 4 >= 2 {
                -1
            } else {
                0
            };
            let ty_grid = sulk_jit + lift;
            let no_shadow = m.dragging || m.y < -2.0 || m.stacked_on.is_some();
            let rot_deg = if m.stacked_on.is_some() && m.bal_rot != 0.0 && !m.dragging {
                m.bal_rot
            } else if now < m.override_until_ms && m.override_rot != 0.0 {
                m.override_rot
            } else {
                m.rot
            };
            let rot_q = rot_deg.round();

            let hl = if m.dragging || m.ballistic {
                HabLight::NONE
            } else {
                eval_actor_hab_light(hab_mode, m.cx, fy, stage_w, px)
            };

            let is_chroma = self.chroma_cat && m.species == Species::Cat;
            let cp_bucket = if is_chroma {
                (self.chroma_phase * 12.0).round() as i32
            } else {
                0
            };
            let esp = if is_chroma {
                ((tick / 2) % 10) as i32
            } else {
                -1
            };

            let sig = format!(
                "{effective_pose}|{}|{clip_tick}|{:?}|{:?}|{breath}|{:?}|{:?}|{glance}|{sq_w}|{sq_h}|{ty_grid}|{rot_q}|{no_shadow}|{}|{}|{}|{}|{cp_bucket}|{esp}",
                if matches!(effective_pose, "idle" | "sleep" | "loaf") {
                    match effective_pose {
                        "idle" => (local_tick / 3) & 1,
                        "loaf" => (local_tick / 4) & 1,
                        _ => 0,
                    }
                } else {
                    local_tick
                },
                sym,
                blink_stage,
                ear_twitch,
                claw_snap,
                m.mirror,
                m.dir_left,
                hl.lv,
                hl.dir,
            );

            if !m.dirty_bitmap && sig == m.last_render_sig {
                continue;
            }
            m.last_render_sig = sig;

            let layers = build_clip_layers(
                m.species,
                effective_pose,
                local_tick,
                ClipOpts {
                    clip_tick,
                    sym,
                    blink_stage,
                    breath,
                    ear_twitch,
                    claw_snap,
                    clip_param: m.clip_param,
                    reduced: false,
                    eye_scan: glance,
                    no_shadow,
                    dir_left: m.dir_left,
                },
            );

            render_mascot_buffer(
                &mut m.buf,
                &mut m.tmp,
                bw,
                bh,
                px,
                m.species,
                &layers,
                &RenderOpts {
                    mirror: m.mirror,
                    ty_grid,
                    sq_w,
                    sq_h,
                    rot_deg: rot_q,
                    chroma: is_chroma,
                    chroma_phase: self.chroma_phase,
                    ear_spark_phase: esp,
                    hab_light: hl,
                    clip_feet_below: false,
                },
            );
            m.dirty_bitmap = true;
        }
    }
}

#[cfg(test)]
mod state_tests {
    use super::*;
    #[test]
    fn independent_activity() {
        use crate::detector::Activity::*;
        let mut w = World::new(0, 0, 1920, 1080, 3, 12);
        let mut snap = AiSnapshot::default();
        snap.status = [Idle, Error, Recent, Idle, Recent, Idle];
        for _ in 0..12 {
            w.apply_ai_snapshot(&snap);
            for _ in 0..5 {
                w.step_physics_60hz(20.);
            }
            w.step_anim_tick();
        }
        for id in 0..6 {
            let sp = w.mascots[id].species;
            let pose = w.resolve_pose(id).0;
            match sp {
                Species::Dragon | Species::Buddy => assert_eq!(pose, "write"),
                Species::Cat => assert_eq!(pose, "angry"),
                _ => assert_ne!(pose, "write"),
            }
        }
    }
}

#[test]
fn show_all() {
    let mut w = World::new(0, 0, 1920, 1080, 3, 12);
    w.showcase();
    for _ in 0..34 {
        w.step_anim_tick();
        w.update_render_buffers();
        for m in &w.mascots {
            assert!(m.buf.iter().any(|p| *p != 0));
        }
    }
}
