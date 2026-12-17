//! Off-screen test copies only (`MDM_OFFSCREEN=1`): pointer moves, presses and releases played
//! into the main window's input, one step a pass, as the window system would hand them over
//! (`/show pointer:<steps>`). A drag can then be checked and pictured in a window off the
//! screens, where a mouse message posted from outside loses its place before it is seen (the
//! real pointer is elsewhere, and the window is told it left). The real pointer, the keyboard
//! and other programs are never touched.
//!
//! Steps, separated by `;`, in points from the window's top-left: `m:x,y` moves there, `d:x,y`
//! presses the primary button there, `u:x,y` lets it go there, `w:ms` waits that long (the
//! pointer held where it is). For #2692's checks: rows dragged onto a queue.

use std::collections::VecDeque;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use egui::Pos2;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Step {
    Move(Pos2),
    Press(Pos2),
    Release(Pos2),
    Wait(Duration),
}

/// The steps still to play, and the end of a wait under way.
static SCRIPT: Mutex<(VecDeque<Step>, Option<Instant>)> = Mutex::new((VecDeque::new(), None));

fn parse(script: &str) -> Option<Vec<Step>> {
    let point = |s: &str| {
        let (x, y) = s.split_once(',')?;
        Some(Pos2::new(x.trim().parse().ok()?, y.trim().parse().ok()?))
    };
    script
        .split(';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| {
            let (kind, arg) = s.split_once(':')?;
            Some(match kind {
                "m" => Step::Move(point(arg)?),
                "d" => Step::Press(point(arg)?),
                "u" => Step::Release(point(arg)?),
                "w" => Step::Wait(Duration::from_millis(arg.trim().parse().ok()?)),
                _ => return None,
            })
        })
        .collect()
}

/// Plays `script` in the main window from its next pass (off-screen copies only). False when
/// it can't be read, and nothing is played.
pub fn play(ctx: &egui::Context, script: &str) -> bool {
    if !crate::offscreen() {
        return false;
    }
    let Some(steps) = parse(script) else {
        tracing::warn!("test pointer: can't read {script:?}");
        return false;
    };
    let mut s = SCRIPT.lock().unwrap_or_else(|e| e.into_inner());
    s.0.extend(steps);
    // Added once: a second plugin of a type is ignored.
    ctx.add_plugin(Player);
    ctx.request_repaint_of(egui::ViewportId::ROOT);
    true
}

struct Player;

impl egui::Plugin for Player {
    fn debug_name(&self) -> &'static str {
        "mdm-test-pointer"
    }

    fn input_hook(&mut self, ctx: &egui::Context, input: &mut egui::RawInput) {
        if input.viewport_id != egui::ViewportId::ROOT {
            return;
        }
        let mut s = SCRIPT.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(until) = s.1 {
            if Instant::now() < until {
                ctx.request_repaint_after_for(until - Instant::now(), egui::ViewportId::ROOT);
                return;
            }
            s.1 = None;
        }
        let Some(step) = s.0.pop_front() else {
            return;
        };
        let button = |pos, pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        match step {
            Step::Move(p) => input.events.push(egui::Event::PointerMoved(p)),
            Step::Press(p) => {
                input.events.push(egui::Event::PointerMoved(p));
                input.events.push(button(p, true));
            }
            Step::Release(p) => {
                input.events.push(egui::Event::PointerMoved(p));
                input.events.push(button(p, false));
            }
            Step::Wait(d) => s.1 = Some(Instant::now() + d),
        }
        tracing::info!("test pointer: {step:?}");
        if !s.0.is_empty() || s.1.is_some() {
            ctx.request_repaint_of(egui::ViewportId::ROOT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Step, parse};
    use egui::Pos2;
    use std::time::Duration;

    #[test]
    fn a_pointer_script_is_read_or_refused_whole() {
        assert_eq!(
            parse("d:10,20; m:30.5,40 ;w:250;u:30,40;"),
            Some(vec![
                Step::Press(Pos2::new(10.0, 20.0)),
                Step::Move(Pos2::new(30.5, 40.0)),
                Step::Wait(Duration::from_millis(250)),
                Step::Release(Pos2::new(30.0, 40.0)),
            ])
        );
        assert_eq!(parse("d:10,20;x:1,2"), None);
        assert_eq!(parse("d:10"), None);
    }
}
