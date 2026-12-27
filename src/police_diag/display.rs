//! Subtitle display state for recognised police clips. Pure and testable:
//! the worker translates the returned actions into overlay calls.
//!
//! Several police clips may overlap; each becomes its own line in a stack of at
//! most three. The stack is ordered newest-first, and a new clip pushes onto the
//! front while the oldest is retired past the cap.

use std::time::{Duration, Instant};

const MAX_LINES: usize = 3;
/// Small reading margin added after the clip duration (and kept after the last
/// packet of the clip's stream) so a line never vanishes mid-word.
const READING_MARGIN: Duration = Duration::from_millis(400);

/// What the worker must do to the overlay's police stack.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Action {
    None,
    /// Republish these `(speaker, text)` lines (newest first) to the overlay.
    Publish(Vec<(&'static str, String)>),
    /// Clear the overlay's police stack.
    Clear,
}

struct Line {
    speaker: &'static str,
    text: String,
    until: Instant,
    remaining: Duration,
    stream: Option<(usize, u32)>,
}

#[derive(Default)]
pub(super) struct PoliceDisplay {
    lines: Vec<Line>, // newest first
    hidden: bool,
    /// Hidden because a native subtitle (or the game's subtitles option)
    /// takes precedence: the overlay is clear but the clip deadlines keep
    /// running and arriving packets still keep their line alive.
    yielded: bool,
}

impl PoliceDisplay {
    /// A new clip boundary on `stream`. `text` is `None` when the clip has no
    /// text in the chosen language (or is ambiguous): nothing is added and the
    /// lines already showing expire on their own timers. `speaker` is the
    /// label for the clip's bank. `native` is the
    /// shared native-subtitle yield signal: while it is on the clip is tracked
    /// but not drawn, so it appears only if still playing when it clears.
    pub(super) fn clip(
        &mut self,
        stream: (usize, u32),
        speaker: &'static str,
        text: Option<&str>,
        dur_ms: u32,
        min_ms: u32,
        now: Instant,
        native: bool,
    ) -> Action {
        let Some(text) = text else {
            return Action::None;
        };
        let clip = Duration::from_millis(u64::from(dur_ms)) + READING_MARGIN;
        let minimum = Duration::from_millis(u64::from(min_ms));
        let until = now + clip.max(minimum);
        // Only the newest line of a stream stays tied to it; older lines keep
        // their own deadline.
        for line in &mut self.lines {
            if line.stream == Some(stream) {
                line.stream = None;
            }
        }
        self.lines.insert(
            0,
            Line {
                speaker,
                text: text.to_owned(),
                until,
                remaining: Duration::ZERO,
                stream: Some(stream),
            },
        );
        if self.lines.len() > MAX_LINES {
            self.lines.pop();
        }
        self.hidden = false;
        if native {
            let started = !self.yielded;
            self.yielded = true;
            return if started { Action::Clear } else { Action::None };
        }
        self.yielded = false;
        Action::Publish(self.texts())
    }

    /// Packets of the clip are still arriving on `stream`: keep its line up
    /// while they come, leaving only the short reading margin after the last.
    pub(super) fn touch(&mut self, stream: (usize, u32), now: Instant) {
        if self.hidden {
            return;
        }
        for line in &mut self.lines {
            if line.stream == Some(stream) && now < line.until {
                let keep = now + READING_MARGIN;
                if keep > line.until {
                    line.until = keep;
                }
            }
        }
    }

    /// The stream stalled or reset: stop extending its line, which then expires
    /// on its own deadline.
    pub(super) fn release(&mut self, stream: (usize, u32)) {
        for line in &mut self.lines {
            if line.stream == Some(stream) {
                line.stream = None;
            }
        }
    }

    /// Periodic housekeeping: hide when disabled, paused or yielding to a
    /// native subtitle; restore on resume only if the clip is still alive, and
    /// drop lines whose duration (or the reading minimum) has elapsed.
    pub(super) fn tick(
        &mut self,
        now: Instant,
        enabled: bool,
        paused: bool,
        native: bool,
    ) -> Action {
        if !enabled {
            self.hidden = false;
            self.yielded = false;
            if self.lines.is_empty() {
                return Action::None;
            }
            self.lines.clear();
            return Action::Clear;
        }
        if paused {
            if !self.hidden {
                // Freeze the remaining time once, on the pause transition.
                for line in &mut self.lines {
                    line.remaining = line.until.saturating_duration_since(now);
                }
                self.hidden = true;
                self.yielded = native;
                return Action::Clear;
            }
            self.yielded = native;
            return Action::None;
        }
        let resumed = self.hidden;
        if resumed {
            self.hidden = false;
            for line in &mut self.lines {
                line.until = now + line.remaining;
            }
        }
        let before = self.lines.len();
        self.lines.retain(|line| now < line.until);
        let changed = self.lines.len() != before;
        if native {
            let started = !self.yielded;
            self.yielded = true;
            // The overlay was already cleared on the yield edge (or by pause).
            return if started { Action::Clear } else { Action::None };
        }
        if self.yielded {
            self.yielded = false;
            // Only clips still playing (deadline or packets) come back.
            return if self.lines.is_empty() {
                Action::Clear
            } else {
                Action::Publish(self.texts())
            };
        }
        if resumed {
            return if self.lines.is_empty() {
                Action::Clear
            } else {
                Action::Publish(self.texts())
            };
        }
        if !changed {
            return Action::None;
        }
        if self.lines.is_empty() {
            Action::Clear
        } else {
            Action::Publish(self.texts())
        }
    }

    /// Whether any police line is currently meant to be on screen.
    #[cfg(test)]
    pub(super) fn showing(&self) -> bool {
        !self.lines.is_empty() && !self.hidden && !self.yielded
    }

    /// Whether any line is still being tracked (even if hidden for pause or a
    /// native subtitle), so the worker keeps a short poll interval.
    pub(super) fn tracking(&self) -> bool {
        !self.lines.is_empty() && !self.hidden
    }

    fn texts(&self) -> Vec<(&'static str, String)> {
        self.lines
            .iter()
            .map(|line| (line.speaker, line.text.clone()))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const C: &str = "CENTRALITA";
    const P: &str = "POLICÍA";

    fn c(text: &str) -> (&'static str, String) {
        (C, text.into())
    }

    fn p(text: &str) -> (&'static str, String) {
        (P, text.into())
    }

    const S: (usize, u32) = (1, 2);
    const S2: (usize, u32) = (1, 3);

    fn ms(n: u64) -> Instant {
        static BASE: std::sync::LazyLock<Instant> = std::sync::LazyLock::new(Instant::now);
        *BASE + Duration::from_millis(n)
    }

    #[test]
    fn shows_for_clip_duration_plus_margin_or_the_reading_minimum() {
        let mut d = PoliceDisplay::default();
        // Short clip: the 400 ms margin still stays below the 1.2 s minimum.
        assert_eq!(
            d.clip(S, C, Some("Atención."), 300, 1200, ms(0), false),
            Action::Publish(vec![c("Atención.")])
        );
        assert_eq!(d.tick(ms(1199), true, false, false), Action::None);
        assert_eq!(d.tick(ms(1200), true, false, false), Action::Clear);
        // Long clip: 5000 ms of clip + 400 ms of reading margin.
        assert_eq!(
            d.clip(S, C, Some("Larga."), 5000, 1200, ms(0), false),
            Action::Publish(vec![c("Larga.")])
        );
        assert_eq!(d.tick(ms(5399), true, false, false), Action::None);
        assert_eq!(d.tick(ms(5400), true, false, false), Action::Clear);
        // 1000 ms + 400 ms beats the 1.2 s minimum.
        assert_eq!(
            d.clip(S, C, Some("Media."), 1000, 1200, ms(0), false),
            Action::Publish(vec![c("Media.")])
        );
        assert_eq!(d.tick(ms(1399), true, false, false), Action::None);
        assert_eq!(d.tick(ms(1400), true, false, false), Action::Clear);
    }

    #[test]
    fn overlapping_clips_stack_newest_first_up_to_three_lines() {
        let mut d = PoliceDisplay::default();
        assert_eq!(
            d.clip(S, C, Some("Uno."), 4000, 1200, ms(0), false),
            Action::Publish(vec![c("Uno.")])
        );
        assert_eq!(
            d.clip(S2, C, Some("Dos."), 4000, 1200, ms(500), false),
            Action::Publish(vec![c("Dos."), c("Uno.")])
        );
        assert_eq!(
            d.clip((1, 4), C, Some("Tres."), 4000, 1200, ms(600), false),
            Action::Publish(vec![c("Tres."), c("Dos."), c("Uno.")])
        );
        // A fourth retires the oldest.
        assert_eq!(
            d.clip((1, 5), C, Some("Cuatro."), 4000, 1200, ms(700), false),
            Action::Publish(vec![c("Cuatro."), c("Tres."), c("Dos.")])
        );
    }

    #[test]
    fn a_clip_without_text_changes_nothing() {
        let mut d = PoliceDisplay::default();
        assert!(matches!(
            d.clip(S, C, Some("Con texto."), 2000, 1200, ms(0), false),
            Action::Publish(_)
        ));
        assert_eq!(d.clip(S, C, None, 0, 1200, ms(100), false), Action::None);
        assert!(d.showing());
    }

    #[test]
    fn disabled_clears_and_pause_freezes_then_restores() {
        let mut d = PoliceDisplay::default();
        assert_eq!(
            d.clip(S, C, Some("En curso."), 3000, 1200, ms(0), false),
            Action::Publish(vec![c("En curso.")])
        );
        assert_eq!(d.tick(ms(500), false, false, false), Action::Clear);
        assert_eq!(d.tick(ms(600), true, false, false), Action::None);
        assert_eq!(
            d.clip(S, C, Some("Nueva."), 3000, 1200, ms(1000), false),
            Action::Publish(vec![c("Nueva.")])
        );
        assert_eq!(d.tick(ms(1500), true, true, false), Action::Clear);
        assert_eq!(d.tick(ms(2000), true, true, false), Action::None);
        assert_eq!(
            d.tick(ms(2500), true, false, false),
            Action::Publish(vec![c("Nueva.")])
        );
        // Shown 500 ms (until 4400 = 1000 + 3000 + 400), paused 1000 ms,
        // leaves 2900 ms; hides at 5400.
        assert_eq!(d.tick(ms(5399), true, false, false), Action::None);
        assert_eq!(d.tick(ms(5400), true, false, false), Action::Clear);
    }

    #[test]
    fn expiry_removes_only_the_due_lines() {
        let mut d = PoliceDisplay::default();
        // Dos (500 + 1000 + 400 = 1900) expires before Uno (0 + 4000 + 400 = 4400).
        assert_eq!(
            d.clip(S, C, Some("Uno."), 4000, 1200, ms(0), false),
            Action::Publish(vec![c("Uno.")])
        );
        assert_eq!(
            d.clip(S2, C, Some("Dos."), 1000, 1200, ms(500), false),
            Action::Publish(vec![c("Dos."), c("Uno.")])
        );
        assert_eq!(d.tick(ms(1899), true, false, false), Action::None);
        assert_eq!(
            d.tick(ms(1900), true, false, false),
            Action::Publish(vec![c("Uno.")])
        );
        assert_eq!(d.tick(ms(4399), true, false, false), Action::None);
        assert_eq!(d.tick(ms(4400), true, false, false), Action::Clear);
    }

    #[test]
    fn arriving_packets_keep_the_streams_line_alive() {
        let mut d = PoliceDisplay::default();
        assert_eq!(
            d.clip(S, C, Some("Sigue."), 1000, 1200, ms(0), false),
            Action::Publish(vec![c("Sigue.")])
        );
        // Without packets it would expire at 1400.
        d.touch(S, ms(1300));
        assert_eq!(d.tick(ms(1699), true, false, false), Action::None);
        assert_eq!(d.tick(ms(1700), true, false, false), Action::Clear);
    }

    #[test]
    fn another_stream_or_a_released_stream_does_not_extend_the_line() {
        let mut d = PoliceDisplay::default();
        assert_eq!(
            d.clip(S, C, Some("Corta."), 1000, 1200, ms(0), false),
            Action::Publish(vec![c("Corta.")])
        );
        d.touch(S2, ms(1300));
        d.tick(ms(1301), true, false, false);
        d.release(S);
        d.touch(S, ms(1380));
        assert_eq!(d.tick(ms(1400), true, false, false), Action::Clear);
    }

    #[test]
    fn native_subtitle_hides_and_restores_only_if_the_clip_is_still_alive() {
        let mut d = PoliceDisplay::default();
        assert_eq!(
            d.clip(S, C, Some("Aviso."), 5000, 1200, ms(0), false),
            Action::Publish(vec![c("Aviso.")])
        );
        // Native starts: overlay clears, line keeps its deadline.
        assert_eq!(d.tick(ms(500), true, false, true), Action::Clear);
        assert!(!d.showing());
        assert!(d.tracking());
        // While hidden it stays cleared; incoming packets still extend it.
        assert_eq!(d.tick(ms(1000), true, false, true), Action::None);
        d.touch(S, ms(1500));
        // Native ends while the clip is still alive: line comes back.
        assert_eq!(
            d.tick(ms(2000), true, false, false),
            Action::Publish(vec![c("Aviso.")])
        );
    }

    #[test]
    fn native_subtitle_does_not_bring_back_an_expired_clip() {
        let mut d = PoliceDisplay::default();
        // Short clip: expires at 0 + 1000 + 400 = 1400.
        assert_eq!(
            d.clip(S, C, Some("Corta."), 1000, 1200, ms(0), false),
            Action::Publish(vec![c("Corta.")])
        );
        assert_eq!(d.tick(ms(200), true, false, true), Action::Clear);
        // Deadline passes while the native subtitle is up.
        assert_eq!(d.tick(ms(1500), true, false, true), Action::None);
        // Native ends afterwards: the old clip must not reappear late.
        assert_eq!(d.tick(ms(1600), true, false, false), Action::Clear);
        assert!(!d.showing());
    }

    #[test]
    fn a_clip_arriving_during_a_native_subtitle_waits_for_it_to_end() {
        let mut d = PoliceDisplay::default();
        assert_eq!(
            d.clip(S, C, Some("Uno."), 5000, 1200, ms(0), false),
            Action::Publish(vec![c("Uno.")])
        );
        assert_eq!(d.tick(ms(100), true, false, true), Action::Clear);
        // New clip while native is active: tracked but not painted.
        assert_eq!(
            d.clip(S2, C, Some("Dos."), 5000, 1200, ms(200), true),
            Action::None
        );
        assert!(!d.showing());
        assert_eq!(
            d.tick(ms(300), true, false, false),
            Action::Publish(vec![c("Dos."), c("Uno.")])
        );
    }

    #[test]
    fn with_yield_disabled_police_lines_stack_normally_during_native_speech() {
        let mut d = PoliceDisplay::default();
        assert_eq!(
            d.clip(S, C, Some("Uno."), 5000, 1200, ms(0), false),
            Action::Publish(vec![c("Uno.")])
        );
        // Toggle off: native speech does not clear or pause police lines.
        assert_eq!(d.tick(ms(400), true, false, false), Action::None);
        assert!(d.showing());
        assert_eq!(
            d.clip(S2, C, Some("Dos."), 5000, 1200, ms(500), false),
            Action::Publish(vec![c("Dos."), c("Uno.")])
        );
        assert_eq!(d.tick(ms(600), true, false, false), Action::None);
    }

    #[test]
    fn lines_keep_the_speaker_of_their_bank() {
        let mut d = PoliceDisplay::default();
        assert_eq!(
            d.clip(S, C, Some("Uno."), 4000, 1200, ms(0), false),
            Action::Publish(vec![c("Uno.")])
        );
        assert_eq!(
            d.clip(S2, P, Some("Dos."), 4000, 1200, ms(500), false),
            Action::Publish(vec![p("Dos."), c("Uno.")])
        );
    }
}
