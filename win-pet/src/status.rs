//! Optional Zhongshu status feed. A fresh native snapshot remains the baseline.
use super::detector::{Activity, AiSnapshot, Detector, SessionWatch};
use serde_json::Value;
use std::{
    env, fs,
    io::Read,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{Arc, Mutex},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

const KEYS: [&str; 5] = ["claude", "agy", "gpt", "dsh", "wb"];

fn today() -> String {
    let mut t = unsafe { std::mem::zeroed() };
    unsafe { super::GetLocalTime(&mut t) };
    format!("{:04}-{:02}-{:02}", t.w_year, t.w_month, t.w_day)
}

#[derive(Default)]
struct Feed {
    latest: u64,
    doc: Option<Value>,
}
impl Feed {
    fn accept(&mut self, bytes: &[u8], now: u64) {
        let Ok(v) = serde_json::from_slice::<Value>(bytes) else {
            self.doc = None;
            return;
        };
        let at = v["observed_at"].as_u64().unwrap_or(0);
        if v["version"].as_u64() != Some(1) || !v["agents"].is_array() || at == 0 || at > now {
            self.doc = None;
            return;
        }
        if at >= self.latest {
            self.latest = at;
            self.doc = Some(v);
        }
    }
    fn merge(&self, mut snap: AiSnapshot, now: u64, date: &str) -> AiSnapshot {
        let Some(doc) = &self.doc else { return snap };
        if self.latest > now {
            return snap;
        }
        let mut priority = 0;
        for agent in doc["agents"].as_array().unwrap() {
            let Some(i) = KEYS
                .iter()
                .position(|k| Some(*k) == agent["agent"].as_str())
            else {
                continue;
            };
            let a = &agent["activity"];
            let at = a["observed_at"].as_u64().unwrap_or(0);
            let end = a["expires_at"].as_u64().unwrap_or(0);
            if at > 0 && at <= self.latest && now < end && end - at <= 600 {
                match a["state"].as_str() {
                    Some("working") => {
                        snap.status[i] = Activity::Recent;
                        snap.working[i] = true;
                        if at >= priority {
                            snap.latest = i;
                            priority = at;
                        }
                    }
                    Some("waiting") => snap.status[i] = Activity::Waiting,
                    Some("recent") if snap.status[i] == Activity::Idle => {
                        snap.status[i] = Activity::Recent
                    }
                    Some("error") => snap.status[i] = Activity::Error,
                    Some("idle")
                        if i == 2
                            && a["source"] == "codex_rollout"
                            && snap.activity_at[i] <= at + 1 =>
                    {
                        snap.status[i] = Activity::Idle
                    }
                    _ => {}
                }
            }
            let u = &agent["usage_today"];
            let Some(observed) = u["observed_at"].as_u64() else {
                continue;
            };
            if observed == 0
                || observed > self.latest
                || u["date"] != date
                || !matches!(
                    u["coverage"].as_str(),
                    Some("partial" | "complete" | "full")
                )
                || !matches!(u["source"].as_str(), Some("cc_switch" | "codex_rollout"))
                || u["last_event_at"].as_u64().is_some_and(|t| t > now)
            {
                continue;
            }
            let (Some(n), Some(input), Some(output), Some(total)) = (
                u["requests"].as_i64(),
                u["input_total"].as_i64(),
                u["output"].as_i64(),
                u["total"].as_i64(),
            ) else {
                continue;
            };
            if n < 0 || input < 0 || output < 0 || input.checked_add(output) != Some(total) {
                continue;
            }
            let st = &mut snap.stats[i];
            st.requests = n;
            st.input = input;
            st.output = output;
            st.valid = true;
            st.direct = u["source"] == "codex_rollout";
        }
        snap
    }
}

pub(crate) fn zhongshu_script(name: &str) -> Option<PathBuf> {
    let skills = PathBuf::from(env::var_os("USERPROFILE")?).join(".codex/skills");
    ["zhongshu", "harness-manager"]
        .into_iter()
        .map(|dir| skills.join(dir).join("scripts").join(name))
        .find(|p| p.is_file())
}

fn launch() -> Option<(Child, PathBuf)> {
    let local = PathBuf::from(env::var_os("LOCALAPPDATA")?).join("CodexHarness");
    let py = local.join("runtime/Scripts/python.exe");
    let script = zhongshu_script("ais_status.py")?;
    if !py.is_file() {
        return None;
    }
    let child = Command::new(py)
        .creation_flags(0x08000000)
        .args(["-E", "-s", "-B"])
        .arg(script)
        .args(["--watch", "--parent-pid"])
        .arg(std::process::id().to_string())
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .ok()?;
    Some((child, local.join("signals")))
}

pub fn run(mut detector: Detector, channel: Arc<Mutex<AiSnapshot>>) {
    let mut native = detector.poll();
    let mut last = Instant::now();
    let mut child = None;
    let mut watch = None;
    let mut feed = Feed::default();
    let mut retry = Instant::now();
    loop {
        if child.is_none() && Instant::now() >= retry {
            child = launch();
            retry = Instant::now() + Duration::from_secs(60);
        }
        if child
            .as_mut()
            .is_some_and(|(c, _)| !matches!(c.try_wait(), Ok(None)))
        {
            child = None;
            watch = None;
            feed = Feed::default();
            retry = Instant::now() + Duration::from_secs(60);
        }
        if last.elapsed() >= Duration::from_secs(2) {
            native = detector.poll();
            last = Instant::now();
        }
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        if let Some((_, dir)) = &child {
            if watch.is_none() {
                watch = SessionWatch::signals(dir);
            }
            // Open only for the duration of the read. Also re-read on timeout
            // to cover resume and lost replacement events.
            let mut data = Vec::new();
            if fs::File::open(dir.join("ais_status.json"))
                .and_then(|f| f.take(65537).read_to_end(&mut data))
                .is_ok()
                && data.len() <= 65536
            {
                feed.accept(&data, now);
            } else {
                feed.doc = None;
            }
        }
        if let Ok(mut g) = channel.lock() {
            *g = feed.merge(native, now, &today())
        }
        let timeout = Duration::from_secs(2)
            .saturating_sub(last.elapsed())
            .max(Duration::from_millis(10));
        if let Some(w) = &watch {
            if w.wait(timeout.as_millis() as u32).is_none() {
                watch = None;
            }
        } else {
            std::thread::sleep(if child.is_some() {
                timeout.min(Duration::from_millis(500))
            } else {
                timeout
            });
        }
    }
}

#[test]
fn merge_is_per_agent_and_never_adds_totals() {
    let mut feed = Feed::default();
    let mut native = AiSnapshot::default();
    native.stats[2].input = 500;
    native.status[1] = Activity::Recent;
    let mut doc = serde_json::json!({"version":1,"observed_at":100,"agents":[{"agent":"gpt","activity":{"state":"working","observed_at":99,"expires_at":399},"usage_today":{"date":"2026-12-31","source":"codex_rollout","observed_at":100,"requests":2,"coverage":"partial","input_total":13,"output":3,"total":16}},{"agent":"agy","activity":{"state":"unknown"}}]});
    feed.accept(&serde_json::to_vec(&doc).unwrap(), 100);
    let merged = feed.merge(native, 100, "2026-12-31");
    assert!(merged.working[2] && merged.stats[2].direct);
    assert_eq!(merged.status[1], Activity::Recent);
    assert_eq!(merged.stats[2].input, 13);
    assert_eq!(feed.merge(native, 401, "2027-01-01").stats[2].input, 500);
    assert_eq!(
        feed.merge(native, 399, "2026-12-31").status[2],
        Activity::Idle
    );
    doc["agents"][0]["activity"]["state"] = "waiting".into();
    doc["observed_at"] = 99.into();
    feed.accept(&serde_json::to_vec(&doc).unwrap(), 100);
    assert!(feed.merge(native, 100, "2026-12-31").working[2]);
    doc["observed_at"] = 100.into();
    feed.accept(&serde_json::to_vec(&doc).unwrap(), 100);
    assert_eq!(
        feed.merge(native, 100, "2026-12-31").status[2],
        Activity::Waiting
    );
    feed.accept(b"{", 100);
    assert_eq!(feed.merge(native, 100, "2026-12-31").stats[2].input, 500);
}
