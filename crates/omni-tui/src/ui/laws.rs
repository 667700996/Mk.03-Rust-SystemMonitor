//! A lane per law under the CPU chart, and the line in which one is written.

use super::charts::{axis, split_future};
use super::overlay::centered;
use super::story::{draw_scene, heading};
use super::theme::Theme;
use super::widgets::{TimeAxis, put, put_bold, put_right};
use super::without::tally;
use super::{ViewState, panel, span, still_now, style, title};
use crate::app::laws::{Standing, Watched};
use crate::app::story::Breaking;
use crate::app::{LawPrompt, Model};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::{Line, Span};
use ratatui::widgets::{Clear, Widget};

/// A row per law: how it stood at every moment, on the time axis of a CPU chart that is
/// `chart` wide, borders included, and how it stands at the one on display.
pub(super) fn draw_laws(buf: &mut Buffer, area: Rect, chart: u16, model: &Model, theme: &Theme, state: &mut ViewState) {
    if area.height < 3 {
        return;
    }
    let (list, rows) = (model.laws.list(), usize::from(area.height - 2));
    let shown = model.shown_seq().unwrap_or(0);
    let count = if list.len() == 1 { "1 in force".to_owned() } else { format!("{} in force", list.len()) };
    let mut rest = vec![Span::styled(count, style(theme.text_dim))];
    if list.len() > rows {
        rest.push(Span::styled(format!("  {rows} shown"), style(theme.muted)));
    }
    rest.extend(tally(model).map(|text| Span::styled(text, style(theme.text_dim))));
    rest.extend(still_now(model, theme));
    // The reason, if one is broken at the moment on display.
    let reason = list.iter().find_map(|law| {
        let found = law.breaks().iter().rev().find(|b| (b.seq..b.seq + b.samples).contains(&shown))?;
        Some(Line::from(Span::styled(
            format!(" law {}: {} ", law.number(), law.explain(&found.worst)),
            style(theme.crit),
        )))
    });
    let inner = panel(buf, area, theme, title("LAWS", theme.accent, rest), reason);
    // The words stand beside the chart, or over the oldest part of the lane if it takes the whole width.
    let beside = chart < area.width;
    let words = if beside {
        Rect { x: area.x + chart + 1, width: inner.right().saturating_sub(area.x + chart + 1), ..inner }
    } else {
        Rect { width: inner.width / 2, ..inner }
    };
    let [past, future] = split_future(Rect { width: chart.saturating_sub(2).min(inner.width), ..inner }, model);
    let ax = axis(model, usize::from(past.width) * 2);
    state.hit.charts.push((past, ax));
    let court = Court {
        list,
        shown,
        ax,
        pace: model.history.pace_ms().unwrap_or(1_000).max(1),
        now: model.history.latest().map_or(0, |s| s.timestamp_ms),
        live: model.cursor.is_none(),
        finished: model.finished,
    };
    draw_lanes(buf, &court, [past, future, words], theme);
}

/// Some laws, and the moment they are looked at.
pub(super) struct Court<'a> {
    pub list: &'a [Watched],
    /// The sample on display.
    pub shown: u64,
    pub ax: TimeAxis,
    /// Milliseconds between two samples, and the time of the newest.
    pub pace: u64,
    pub now: u64,
    /// Whether the newest sample is on display, and whether it is the last.
    pub live: bool,
    pub finished: bool,
}

/// A row per law: its past, what it waits for, and its words, which may stand beside its past or over it.
pub(super) fn draw_lanes(buf: &mut Buffer, court: &Court<'_>, [past, future, words]: [Rect; 3], theme: &Theme) {
    let Court { list, shown, ax, pace, now, live, finished } = *court;
    let cursor = ax.cursor.and_then(|c| ax.px_of(c, usize::from(past.width) * 2)).map(|px| px as u16 / 2);
    let beside = words.x >= past.right();
    for (law, y) in list.iter().zip(past.y..past.bottom()) {
        let hidden = if beside { 0 } else { words.width + 1 };
        for c in hidden.min(past.width)..past.width {
            // Two dots to a cell; the graver one shows.
            let w = usize::from(past.width) * 2;
            let pair =
                [0, 1].map(|px| ax.dot_at(usize::from(c) * 2 + px, w).and_then(|i| law.dot(ax.zoom, i, ax.latest + 1)));
            let standing = pair.into_iter().flatten().reduce(Standing::graver);
            let (glyph, colour) = match standing {
                None => (" ", theme.muted),
                Some(Standing::Idle) => ("─", theme.muted),
                Some(Standing::Kept(spare)) => ("━", theme.warn.mix(theme.ok, (spare / 0.1).clamp(0.0, 1.0))),
                Some(Standing::Open) => ("╍", theme.accent),
                Some(Standing::Broken(_)) => ("█", theme.crit),
            };
            put(buf, past.x + c, y, glyph, 1, style(colour));
            if cursor == Some(c) {
                buf[(past.x + c, y)].set_bg(theme.cursor.color());
            }
        }
        // After the end of a replay nothing more will be decided.
        let due = law.due().filter(|_| !finished).map(|due| due.saturating_sub(now));
        if let Some(wait) = due.filter(|_| live && future.width > 0) {
            // As far as the verdict is away, on the forecast's scale.
            let cells = (wait.div_ceil(pace).div_ceil(2 << ax.zoom) as u16).max(1);
            let end = cells.min(future.width);
            for c in 0..end - 1 {
                put(buf, future.x + c, y, "╍", 1, style(theme.accent));
            }
            put(buf, future.x + end - 1, y, if cells > end { "›" } else { "◇" }, 1, style(theme.accent));
        }

        let (mark, word, tone) = match law.standing(shown) {
            None => (" ", String::new(), theme.muted),
            Some(Standing::Idle) => ("·", "untested".to_owned(), theme.muted),
            Some(Standing::Kept(spare)) if spare.is_finite() => {
                ("✓", format!("{:.0}% to spare", spare * 100.0), theme.ok)
            }
            Some(Standing::Kept(_)) => ("✓", "kept".to_owned(), theme.ok),
            Some(Standing::Open) if live && !finished => {
                ("?", format!("due in {}", span(due.unwrap_or(0).next_multiple_of(1_000))), theme.accent)
            }
            Some(Standing::Open) => ("?", "undecided".to_owned(), theme.accent),
            Some(Standing::Broken(_)) => ("✗", "broken".to_owned(), theme.crit),
        };
        // What broke while omni kept a program paused is not held against the machine.
        let (all, paused) = (law.times_broken(), law.times_paused());
        let tallies = match (all.saturating_sub(paused), paused) {
            (0, 0) => [String::new(), String::new()],
            (own, 0) => [format!(" {own}×"), format!(" {own}×")],
            (own, paused) => [format!(" {own}× +{paused} by pause"), format!(" {own}×+{paused}")],
        };
        // The marks say the same as most words, so on a narrow lane a word gives way to the law, but never in part.
        let brief = word.split_once(" to spare").map_or("", |(spare, _)| spare);
        let text = law.law().text();
        let wide = |s: &str| Span::raw(s).width();
        let least = wide(text).min(14) + 5;
        let [long, short] = &tallies;
        let forms = [(long, &*word), (short, &*word), (short, brief), (short, "")];
        let fits = |(tally, word): &(&String, &str)| least + wide(tally) + wide(word) < usize::from(words.width);
        let (tally, word) = forms.into_iter().find(fits).unwrap_or((short, ""));
        let right = put_right(buf, words.right(), y, tally, style(theme.crit));
        let right = put_right(buf, right, y, word, style(tone));
        let x = put(buf, words.x, y, &format!("{} ", law.number()), 3, style(theme.muted));
        let x = put_bold(buf, x, y, mark, 1, tone);
        let room = right.saturating_sub(x + 2);
        put(buf, x + 1, y, text, room, style(theme.text));
        if Span::raw(text).width() > usize::from(room) && room > 0 {
            put(buf, x + room, y, "…", 1, style(theme.muted));
        }
    }
}

/// What can be said about one machine.
pub(super) const NOTES: [&str; 4] = [
    "values  cpu core mem swap temp load rx tx procs · rustc · rustc.mem/.count",
    "time    for 10s · in last 10s · within 10s · for next 10s · avg(cpu, 30s)",
    "logic   and · or · not · this -> that      cpu < ?  asks the past",
    "laws    drop 1  repeals law 1 · keep 1  lays down an unwritten one (u)",
];

/// The line a law is written on, with what it would have meant for the past. Over the land it is only as high as it has
/// to be, at the lower edge: the water there says the rest.
pub(super) fn draw_law_prompt(
    buf: &mut Buffer,
    area: Rect,
    theme: &Theme,
    prompt: &LawPrompt,
    notes: &[&str],
    on_land: bool,
) {
    let mut r = centered(area, 78, if on_land { 6 } else { 19 });
    if on_land {
        // Above the line that says how high the water stands, and the keys.
        r.y = area.bottom().saturating_sub(r.height + 2).max(area.y);
    }
    Clear.render(r, buf);
    let rest = vec![Span::styled("— what must always be true?", style(theme.text_dim))];
    let inner = panel(buf, r, theme, title("LAW", theme.accent, rest), None);
    let (x, width) = (inner.x + 1, inner.width.saturating_sub(2));
    // The end of a long line is where the typing happens.
    let room = usize::from(width.saturating_sub(3));
    let hidden = prompt.text.chars().count().saturating_sub(room);
    let visible: String = prompt.text.chars().skip(hidden).collect();
    let end = put_bold(buf, x, inner.y + 1, if hidden > 0 { "…" } else { ":" }, 1, theme.accent);
    let end = put(buf, end + 1, inner.y + 1, &visible, width.saturating_sub(3), style(theme.text));
    put(buf, end, inner.y + 1, "▏", 1, style(theme.accent));
    let tone = if prompt.ready { theme.ok } else { theme.warn };
    put(buf, x + 2, inner.y + 2, &prompt.answer, width.saturating_sub(2), style(tone));
    if let Some(reading) = &prompt.reading {
        let end = put(buf, x + 2, inner.y + 3, "read as ", width.saturating_sub(2), style(theme.muted));
        put(buf, end, inner.y + 3, reading, (inner.right() - 1).saturating_sub(end), style(theme.text_dim));
    }
    if on_land {
        return;
    }
    let mut below = Rect { x, y: inner.y + 5, width, height: inner.height.saturating_sub(5) };
    if let Some(breaking) = &prompt.breaking {
        // On the smallest terminals the air above goes first.
        let y = below.y - u16::from(below.height < 6);
        put(buf, x, y, &heading(breaking), width, style(theme.text_dim));
        below = Rect { y: y + 1, height: (inner.bottom()).saturating_sub(y + 1), ..below };
        if let Breaking::So(scene) = breaking {
            return draw_scene(buf, below, scene, theme);
        }
        below = Rect { y: below.y + 1, height: below.height.saturating_sub(1), ..below };
    }
    for (note, y) in notes.iter().zip(below.y..below.bottom()) {
        put(buf, x, y, note, width, style(theme.muted));
    }
}
