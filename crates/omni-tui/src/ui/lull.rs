//! The job that waits: how far it is, and the shore between running and resting.
//!
//! From left to right lies all the time there is, from bottom to top how much of the machine others use. What was is
//! drawn as columns: full ones where the job ran. What is to come is drawn as the sea: up to there the job would run,
//! with the work that is left. The nearer the deadline, the higher the sea, until it covers everything.

use super::theme::{ColorDepth, Rgb, Theme};
use super::widgets::{put, put_bold, put_right, slim_gauge};
use super::{panel, still_now, style, title};
use crate::app::Model;
use crate::app::lull::{Lull, Stage};
use omni_core::fmt::{Clock, Uptime};
use omni_core::lull::{LEVELS, bounds, level};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Span;

/// The rows it is worth, borders included.
pub(super) const HEIGHT: u16 = 21;

const fn time(ms: u64) -> Uptime {
    Uptime(ms / 1_000)
}

/// What the job does at the moment, and why.
pub fn state(lull: &Lull) -> String {
    let pilot = &lull.pilot;
    let others = pilot.others().map_or_else(String::new, |share| format!(": others use {:.0}%", share * 100.0));
    match &lull.stage {
        Stage::Done(None) => format!("would be done after {}", time(pilot.passed_ms)),
        Stage::Done(Some(status)) => format!("done after {}, status {status}", time(pilot.passed_ms)),
        Stage::Killed(signal) => format!("ended by signal {signal} after {}", time(pilot.passed_ms)),
        Stage::Failed(why) => format!("could not begin: {why}"),
        Stage::Waiting if pilot.running => "begins".to_owned(),
        Stage::Waiting => format!("waits{others}"),
        Stage::Begun if lull.stuck => "is stopped: perhaps it wants to ask something".to_owned(),
        Stage::Begun if lull.unstoppable.is_some() => "runs to the end".to_owned(),
        Stage::Begun if pilot.work_ms() == 0 => "takes longer than was said".to_owned(),
        Stage::Begun if pilot.running => format!("runs{others}"),
        Stage::Begun => format!("rests{others}"),
    }
}

/// What it was in the way of, compared with what it could have been.
pub fn account(lull: &Lull) -> Option<String> {
    let [ran, all] = lull.pilot.in_the_way();
    let (ran, all) = (ran? * 100.0, all? * 100.0);
    let breaks = lull.pilot.starts.saturating_sub(1);
    let noun = if breaks == 1 { "break" } else { "breaks" };
    Some(format!("others used {ran:.0}% while it ran, {all:.0}% in all · {breaks} {noun}"))
}

pub(super) fn draw_lull(buf: &mut Buffer, area: Rect, model: &Model, lull: &Lull, theme: &Theme, depth: ColorDepth) {
    let pilot = &lull.pilot;
    let mut rest = vec![Span::styled(lull.name.clone(), style(theme.text_dim))];
    rest.extend(still_now(model, theme));
    let inner = panel(buf, area, theme, title("LULL", theme.accent, rest), None);
    if inner.height < 2 || inner.width < 24 {
        return;
    }
    let tone = match lull.stage {
        Stage::Failed(_) | Stage::Killed(_) => theme.crit,
        Stage::Done(Some(1..)) => theme.warn,
        _ if lull.stuck => theme.warn,
        _ if pilot.running => theme.ok,
        Stage::Done(_) => theme.ok,
        _ => theme.text_dim,
    };
    let glyph = match lull.stage {
        Stage::Done(None | Some(0)) => "✓",
        Stage::Failed(_) | Stage::Killed(_) | Stage::Done(_) => "✗",
        _ if pilot.running => "▶",
        _ => "⏸",
    };
    let mut y = inner.y;
    let x = put_bold(buf, inner.x, y, glyph, 2, tone);
    let x = put_bold(buf, x + 1, y, &state(lull), inner.right() - x - 1, theme.text);
    if !lull.ended() {
        let hurry = lull.choice_ms();
        let text = if hurry == 0 { "no time to spare".to_owned() } else { format!("{} to spare", time(hurry)) };
        if x + 2 + (text.len() as u16) < inner.right() {
            put_right(buf, inner.right(), y, &text, style(if hurry == 0 { theme.warn } else { theme.muted }));
        }
    }
    y += 1;
    let done = format!(" {} of {}", time(pilot.worked_ms), time(pilot.errand.takes_ms));
    let wide = Span::raw(&done).width() as u16;
    let ratio = pilot.worked_ms as f64 / pilot.errand.takes_ms.max(1) as f64;
    let bar = Rect::new(inner.x, y, inner.width.saturating_sub(wide), 1);
    slim_gauge(buf, bar, ratio, &theme.mem, depth.track(theme.surface_alt));
    put(buf, bar.right(), y, &done, wide, style(theme.text));
    y += 1;
    let foot = [account(lull), lull.said.clone().or_else(|| lull.unstoppable.clone())];
    let foot: Vec<String> = foot.into_iter().flatten().collect();
    let left = inner.bottom().saturating_sub(y);
    let below = (foot.len() as u16).min(left);
    // The shore is the last thing to shrink away: three rows and the hours below them are the least that says anything.
    let rows = left.saturating_sub(below + 1).min(LEVELS as u16);
    if rows >= 3 {
        draw_shore(buf, Rect::new(inner.x, y, inner.width, rows + 1), model, lull, theme);
        y += rows + 1;
    }
    for (y, (i, line)) in (y..inner.bottom()).zip(foot.iter().enumerate()) {
        put(buf, inner.x, y, line, inner.width, style(if i == 0 { theme.text_dim } else { theme.muted }));
    }
}

fn draw_shore(buf: &mut Buffer, area: Rect, model: &Model, lull: &Lull, theme: &Theme) {
    let pilot = &lull.pilot;
    let (rows, chart) = (usize::from(area.height - 1), Rect { x: area.x + 4, width: area.width - 4, ..area });
    let columns = usize::from(chart.width);
    let (tape, steps) = pilot.tape();
    // Every row stands for some levels, the quietest at the bottom.
    let levels = |row: usize| (rows - 1 - row) * LEVELS / rows..((rows - row) * LEVELS / rows);
    for row in 0..rows {
        let (_, high) = bounds(levels(row).end - 1);
        if row % 2 == 0 || rows < 6 {
            put_right(buf, area.x + 3, area.y + row as u16, &format!("{:.0}", high * 100.0), style(theme.muted));
        }
    }
    let now = pilot.passed_ms / pilot.step_ms();
    for column in 0..columns {
        let these = column * steps / columns..((column + 1) * steps).div_ceil(columns);
        let x = chart.x + column as u16;
        let was = tape.get(these.start..these.end.min(tape.len())).unwrap_or_default();
        // The present belongs to what was, and to what comes when it is over.
        if !was.is_empty() {
            let share = was.iter().map(|s| s.share).sum::<f64>() / was.len() as f64;
            let ran = was.iter().map(|s| s.ran).sum::<f64>() / was.len() as f64;
            for row in 0..rows {
                let reached = levels(row).start <= level(share);
                let (glyph, tone) = match (reached, ran >= 0.5) {
                    (true, true) => ("█", theme.ok),
                    (true, false) => ("┊", theme.muted),
                    _ => continue,
                };
                put(buf, x, area.y + row as u16, glyph, 1, style(tone));
            }
        } else if !lull.ended() {
            let ahead = these.start.saturating_sub(now as usize);
            for row in 0..rows {
                let middle = levels(row).start;
                let (low, high) = bounds(middle);
                if pilot.would_run(ahead, f64::midpoint(low, high)) {
                    let deep: Rgb = theme.surface.mix(theme.ok, 0.55);
                    put(buf, x, area.y + row as u16, "░", 1, style(deep));
                }
            }
        }
    }
    // The hours below: when it was given, now, and when it has to be done.
    let y = area.bottom() - 1;
    let end = model.history.latest().map_or(0, |s| s.timestamp_ms);
    let end = lull.last_ms().unwrap_or(end);
    let begin = end.saturating_sub(pilot.passed_ms);
    let clock = |ms: u64| Clock(ms / 1_000).to_string();
    let x = put(buf, chart.x, y, &clock(begin), chart.width, style(theme.muted));
    let due = clock(begin + pilot.errand.within_ms);
    put_right(buf, chart.right(), y, &due, style(theme.muted));
    let here = chart.x + ((now as usize * columns / steps.max(1)) as u16).min(chart.width - 1);
    if !lull.ended() && here > x && here + 10 < chart.right() {
        put(buf, here, y, "↑", 1, style(theme.text));
    }
}
