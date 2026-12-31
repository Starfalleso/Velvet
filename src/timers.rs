//! Lightweight countdown & Pomodoro timers with natural duration parsing.

use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct ActiveTimer {
    pub id: u64,
    pub label: String,
    pub total: Duration,
    pub remaining: Duration,
    pub started_at: Instant,
    pub paused: bool,
}

impl ActiveTimer {
    pub fn current_remaining(&self) -> Duration {
        if self.paused {
            self.remaining
        } else {
            self.remaining.saturating_sub(self.started_at.elapsed())
        }
    }

    pub fn progress(&self) -> f32 {
        let total_s = self.total.as_secs_f32().max(0.001);
        let rem_s = self.current_remaining().as_secs_f32();
        (1.0 - rem_s / total_s).clamp(0.0, 1.0)
    }

    pub fn is_finished(&self) -> bool {
        !self.paused && self.current_remaining().is_zero()
    }

    pub fn format_remaining(&self) -> String {
        let secs = self.current_remaining().as_secs();
        let h = secs / 3600;
        let m = (secs % 3600) / 60;
        let s = secs % 60;
        if h > 0 {
            format!("{h}:{m:02}:{s:02}")
        } else {
            format!("{m:02}:{s:02}")
        }
    }
}

#[derive(Default)]
pub struct TimerStore {
    next_id: u64,
    pub timers: Vec<ActiveTimer>,
}

impl TimerStore {
    pub fn start(&mut self, duration: Duration, label: String) -> u64 {
        self.next_id += 1;
        let id = self.next_id;
        self.timers.push(ActiveTimer {
            id,
            label,
            total: duration,
            remaining: duration,
            started_at: Instant::now(),
            paused: false,
        });
        id
    }

    pub fn toggle_pause(&mut self, id: u64) {
        if let Some(t) = self.timers.iter_mut().find(|t| t.id == id) {
            if t.paused {
                t.paused = false;
                t.started_at = Instant::now();
            } else {
                t.remaining = t.remaining.saturating_sub(t.started_at.elapsed());
                t.paused = true;
            }
        }
    }

    pub fn cancel(&mut self, id: u64) {
        self.timers.retain(|t| t.id != id);
    }

    /// Removes and returns labels of any timers that just finished.
    pub fn drain_finished(&mut self) -> Vec<String> {
        let mut done = Vec::new();
        self.timers.retain(|t| {
            if t.is_finished() {
                done.push(t.label.clone());
                false
            } else {
                true
            }
        });
        done
    }
}

/// Parses strings like `"15m"`, `"1h 30m tea"`, `"90s"`, `"25m pomodoro"`, `"5"` (minutes).
pub fn parse_timer_spec(input: &str) -> Option<(Duration, String)> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut total_secs: u64 = 0;
    let mut label_parts = Vec::new();
    let mut parsing_dur = true;

    for token in trimmed.split_whitespace() {
        if parsing_dur {
            let lower = token.to_ascii_lowercase();
            if let Some(n) = lower.strip_suffix('h').and_then(|s| s.parse::<u64>().ok()) {
                total_secs += n * 3600;
                continue;
            }
            if let Some(n) = lower.strip_suffix('m').and_then(|s| s.parse::<u64>().ok()) {
                total_secs += n * 60;
                continue;
            }
            if let Some(n) = lower.strip_suffix('s').and_then(|s| s.parse::<u64>().ok()) {
                total_secs += n;
                continue;
            }
            if total_secs == 0 {
                if let Ok(mins) = lower.parse::<u64>() {
                    total_secs += mins * 60;
                    continue;
                }
            }
            parsing_dur = false;
        }
        label_parts.push(token);
    }

    if total_secs == 0 {
        return None;
    }

    let label = if label_parts.is_empty() {
        format_duration_label(total_secs)
    } else {
        label_parts.join(" ")
    };

    Some((Duration::from_secs(total_secs), label))
}

fn format_duration_label(secs: u64) -> String {
    if secs >= 3600 && secs % 3600 == 0 {
        format!("{}h timer", secs / 3600)
    } else if secs >= 60 && secs % 60 == 0 {
        format!("{}m timer", secs / 60)
    } else {
        format!("{secs}s timer")
    }
}
