// SPDX-License-Identifier: GPL-3.0-only
//! Independent idle clocks. Only one lively encounter gets the stage at a time.
//! Reading, noticing a neighbour and sleeping never lock everyone else out.
use super::{leisure, Clip, Rng, Species, State, World};

const EGGS: [&str; 4] = ["onFire", "cheerSticks", "rickroll", "siren"];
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

#[derive(Clone)]
pub(super) struct Routine {
    pub next_choice: f64,
    pub notice_at: f64,
    pub last_idle: Option<&'static str>,
    pub group: u8,
    pub friend: Option<usize>,
    pub cooldown: [f64; 6],
}

impl Routine {
    pub(super) fn new(rng: &mut Rng) -> Self {
        Self {
            next_choice: rng.range(3600., 22000.) as f64,
            notice_at: rng.range(2000., 8000.) as f64,
            last_idle: None,
            group: 0,
            friend: None,
            cooldown: [0.; 6],
        }
    }
    pub(super) fn reset_links(&mut self) {
        self.friend = None;
        self.group = 0;
    }
}

impl World {
    pub fn idle_caption(&self, id: usize) -> &'static str {
        let m = &self.mascots[id];
        if self.sleeping(id) {
            return if self.patting(id) {
                "睡得正香，轻轻摸"
            } else {
                "打盹中"
            };
        }
        if m.dragging || m.ballistic {
            return "飞起来了";
        }
        match m.override_pose {
            Some("peek") => "蹭同伴的书看",
            Some("highfive") => "和邻居击掌",
            Some("talk") => "说悄悄话",
            Some("walk") => "散步中",
            Some("play") => "打球中",
            Some("relay") => "接力跳",
            Some("hand") => "享受摸摸",
            Some("book") => "正在看书",
            Some("paper") => "正在读报",
            Some("game") => "游戏时间",
            Some("water") => "喝口水",
            Some("roll") => "打个滚",
            Some("taste") => "分到一口零食",
            Some(p) if leisure::FOOD.contains(&p) => "吃东西中",
            Some("hammer" | "dizzy" | "temper" | "pancake") => "被气球锤敲了一下",
            _ => "休息中",
        }
    }

    pub(super) fn duration(&mut self, clip: &str) -> f64 {
        match clip {
            "walk" => self.rng.range(8000., 16000.) as f64,
            "book" => self.rng.range(90000., 210000.) as f64,
            "paper" => self.rng.range(55000., 125000.) as f64,
            "game" => self.rng.range(24000., 54000.) as f64,
            "water" => self.rng.range(5100., 9100.) as f64,
            "roll" => 1600. * (3 + self.rng.next_u64() % 3) as f64,
            "wave" => 1500.,
            "yawn" => 1300.,
            "yawnStretch" => 2200.,
            "dragonFlame" | "whaleSpout" => 2400.,
            _ => self.rng.range(4800., 9200.) as f64,
        }
    }

    pub fn leisure_show(&mut self) {
        self.defer_theater();
        for id in 0..self.mascots.len() {
            if self.castable(id, true) {
                let pose = leisure::SOLO[(id + self.theater_cursor) % leisure::SOLO.len()];
                let span = self.duration(pose);
                self.start_clip(id, Clip::new(pose, span));
            }
        }
        self.theater_cursor += 1;
    }

    fn quiet_or_free(&self, id: usize) -> bool {
        matches!(self.state(id), State::Idle | State::Task | State::Rest)
            || matches!(
                self.mascots[id].override_pose,
                Some("book" | "paper" | "peek")
            )
    }

    pub(super) fn think(&mut self) {
        if self.maybe_nap() {
            return;
        }
        if self.now_ms < self.theater_next_ms || self.moving_to_bed() {
            return;
        }
        // A greeting may begin mid-stroll. A quiet reader stays on the same page.
        for id in 0..self.mascots.len() {
            if self.notice_neighbour(id) {
                self.theater_next_ms = self.now_ms + 2200.;
                return;
            }
        }
        if !(0..self.mascots.len()).all(|i| self.quiet_or_free(i)) {
            return;
        }
        let ready = (0..self.mascots.len())
            .filter(|&i| self.available(i) && self.mascots[i].routine.next_choice <= self.now_ms)
            .min_by(|&a, &b| {
                self.mascots[a]
                    .routine
                    .next_choice
                    .total_cmp(&self.mascots[b].routine.next_choice)
            });
        if let Some(id) = ready {
            self.choose_activity(id);
            self.theater_next_ms = self.now_ms + self.rng.range(3600., 7500.) as f64;
        }
    }

    fn choose_activity(&mut self, target: usize) {
        let choice = self.rng.f32();
        if (0.16..0.23).contains(&choice) {
            let count = 3 + self.rng.next_u64() as usize % 2;
            if self.relay(count, false) {
                return;
            }
        }
        let kind = self.rng.next_u64() as usize % 3;
        if choice < 0.32 && self.try_pair(target, kind) {
            return;
        }
        if self.rng.f32() < 0.045 {
            let egg = EGGS[(self.rng.next_u64() as usize) % EGGS.len()];
            self.start_clip(target, Clip::new(egg, 3800.0));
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
        let mut clip = if choice < 0.56 {
            "walk"
        } else if choice < 0.81 {
            leisure::SOLO[self.rng.next_u64() as usize % 5]
        } else {
            pool[(self.rng.next_u64() as usize) % pool.len()]
        };
        if self.mascots[target].routine.last_idle == Some(clip) {
            let offset = self.rng.next_u64() as usize % 5;
            clip = (0..5)
                .map(|i| leisure::SOLO[(offset + i) % 5])
                .find(|&p| Some(p) != self.mascots[target].routine.last_idle)
                .unwrap();
        }
        self.mascots[target].routine.last_idle = Some(clip);
        // Pinned bottom mascots never start walking!
        if clip == "walk" && (self.has_rider(target) || self.mascots[target].stacked_on.is_some()) {
            clip = "wave";
        }

        let dur = self.duration(clip);
        let dir = if self.rng.f32() < 0.5 { -1. } else { 1. };
        self.start_clip(target, Clip::new(clip, dur).patrol(dir));
        if clip == "walk" {
            self.mascots[target].routine.notice_at = self.now_ms + 750.;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn readers_get_quiet_minutes_while_others_play() {
        let mut w = World::new(0, 0, 1920, 1080, 3, 12);
        w.rng.0 = 63172;
        for _ in 0..64 {
            assert!((90000.0..=210000.).contains(&w.duration("book")));
            assert!((55000.0..=125000.).contains(&w.duration("paper")));
        }
        w.start_clip(0, Clip::new("book", 115000.));
        let mut independent = false;
        for _ in 0..900 {
            for _ in 0..5 {
                w.step_physics_60hz(20.)
            }
            w.step_anim_tick();
            for id in 0..6 {
                let _ = w.resolve_pose(id);
            }
            assert_eq!(w.mascots[0].override_pose, Some("book"));
            independent |= w.mascots[1..].iter().any(|m| m.override_pose.is_some());
        }
        assert!(independent);
    }
}
