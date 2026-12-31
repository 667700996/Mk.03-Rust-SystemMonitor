//! The same past without one program: hatched out of the charts, and what would have become of it all.

use super::theme::Theme;
use super::widgets::{TimeAxis, put, put_bold};
use super::{panel, style, title};
use crate::app::laws::{Answer, Outcome};
use crate::app::without::{Moment, Without};
use crate::app::{Model, without};
use omni_core::fmt::Bytes;
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

/// One value, or the two it lies between: "12.4%" or "12.4–93.1%".
fn between([low, high]: [f32; 2]) -> String {
    if format!("{low:.1}") == format!("{high:.1}") { format!("{low:.1}%") } else { format!("{low:.1}–{high:.1}%") }
}

/// Beside a value without the program: the value with it.
fn not(without: &str, with: &str) -> String {
    if without == with { "as it was".to_owned() } else { format!("not {with}") }
}

/// What the title of a chart says about the moment on display.
pub(super) fn caption(model: &Model, value: fn(&Moment) -> [f32; 2]) -> Option<String> {
    let without = model.without.as_ref()?;
    let name = &without.program().name;
    if model.ahead() > 0 {
        return None;
    }
    let known = without.at(model.shown_seq()?).filter(|_| without.program().ran());
    Some(
        known.map_or_else(
            || format!("  without {name} not known"),
            |m| format!("  without {name} {}", between(value(m))),
        ),
    )
}

/// How many laws would be broken, for the title of theirs.
pub(super) fn tally(model: &Model) -> Option<String> {
    let without = model.without.as_ref()?;
    let count = |which| without.laws().iter().filter(|a| Outcome::of(a.answer()) == which).count();
    let (broken, unclear) = (count(Outcome::Broken), count(Outcome::Unclear));
    let unclear = if unclear > 0 { format!(", {unclear} unclear") } else { String::new() };
    Some(format!("  without {} {broken} broken{unclear}", without.program().name))
}

/// Hatches the part of a chart from 0 to 100 percent that would not be there: what is gone for certain in another
/// colour, and densely, in its own, what may be there or not.
pub(super) fn draw_absence(
    buf: &mut Buffer,
    chart: Rect,
    model: &Model,
    ax: TimeAxis,
    value: fn(&Moment) -> [f32; 2],
    theme: &Theme,
) {
    let Some(without) = model.without.as_ref().filter(|w| w.program().ran()) else { return };
    let w = usize::from(chart.width) * 2;
    for c in 0..usize::from(chart.width) {
        let dot = |px| without.dot(ax.zoom, ax.dot_at(px, w)?, ax.latest + 1);
        let Some(moment) = [dot(2 * c), dot(2 * c + 1)].into_iter().flatten().reduce(without::Moment::higher) else {
            continue;
        };
        let [low, high] = value(&moment);
        for r in 0..chart.height {
            let cell = &mut buf[(chart.x + c as u16, chart.y + r)];
            // What the foot of the cell stands for: only cells that lie wholly above what is left are hatched.
            let level = (1.0 - f32::from(r + 1) / f32::from(chart.height)) * 100.0;
            let used = cell.symbol() != " " && cell.fg != theme.muted.color();
            if !used || level < low {
                continue;
            }
            let sure = level >= high;
            // Bodies are hatched, so that it shows without colour; the line on top of them stays as it is.
            let dots = cell.symbol().chars().next().map_or(0, |c| (c as u32).wrapping_sub(0x2800));
            if cell.symbol() == "█" || (dots <= 0xFF && dots.count_ones() >= 5) {
                cell.set_char(if sure { '░' } else { '▒' });
            }
            if sure {
                cell.set_fg(theme.warn.dim(0.8).color());
            }
        }
    }
}

/// In place of the inspector: what is different without the program.
pub(super) fn draw_without(buf: &mut Buffer, area: Rect, model: &Model, without: &Without, theme: &Theme) {
    let program = without.program();
    let mut about = vec![Span::styled(program.name.to_string(), style(theme.text).add_modifier(Modifier::BOLD))];
    let rest = if program.knows_causes() { " and what it causes" } else { "" };
    about.push(Span::styled(rest, style(theme.text_dim)));
    let inner = panel(buf, area, theme, title("WITHOUT", theme.accent, about), None);
    let line = |buf: &mut Buffer, y: u16, what: &str, now: &str, was: &[&str], tone: Style| {
        if y < inner.bottom() {
            let x = put(buf, inner.x, y, &format!("{what:<9}"), inner.width, style(theme.muted));
            let end = put_bold(buf, x + 1, y, now, inner.right().saturating_sub(x + 1), theme.text);
            // The longest that fits whole: part of a number is another number.
            let room = inner.right().saturating_sub(end + 1);
            let fits = |text: &&&str| Span::raw(**text).width() <= usize::from(room);
            put(buf, end + 1, y, was.iter().find(fits).unwrap_or(&""), room, tone);
        }
    };
    let dim = style(theme.text_dim);
    // Where not everything fits, the number of processes says the least.
    let short = usize::from(inner.height) < 5 + without.laws().len();
    let mut y = inner.y;
    if !program.ran() {
        put(buf, inner.x, y, "it has not run in this time", inner.width, style(theme.muted));
        return;
    }
    if let (Some(moment), Some(shown)) = (model.shown_seq().and_then(|seq| without.at(seq)), model.shown()) {
        let cpu = format!("{:.1}%", shown.cpu.total);
        line(buf, y, "cpu", &between(moment.cpu), &[&not(&between(moment.cpu), &cpu)], dim);
        let whole = shown.memory.total as f64 / 100.0;
        let least = Bytes((f64::from(moment.mem[0]) * whole) as u64);
        let used = Bytes(shown.memory.used);
        let same = least.to_string() == used.to_string();
        let memory = if same { used.to_string() } else { format!("{least} at least") };
        line(buf, y + 1, "memory", &memory, &[&not(&memory, &used.to_string())], dim);
        y += 2;
        if !short {
            let count = shown.processes.len();
            let left = count.saturating_sub(moment.gone as usize).to_string();
            line(buf, y, "processes", &left, &[&not(&left, &count.to_string())], dim);
            y += 1;
        }
    }
    let [mean, peak] = without.cpu();
    let samples = without.span();
    let not_so = |(value, was): ([f32; 2], f32)| not(&between(value), &format!("{was:.1}%"));
    // From where on it is known, if that is not the beginning.
    let since = if samples.start > 0 { format!(" since #{}", samples.start) } else { String::new() };
    let count = samples.end - samples.start;
    let was = not_so(mean);
    let forms = [format!("{was}, {count} samples{since}"), format!("{was}, {count} samples"), was];
    line(buf, y, "average", &between(mean.0), &forms.each_ref().map(|s| &**s), dim);
    y += 1;
    if without.laws().is_empty() || y + 1 < inner.bottom() {
        line(buf, y, "peak", &between(peak.0), &[&not_so(peak)], dim);
        y += 1;
    }
    let laws = without.laws();
    let room = usize::from(inner.bottom().saturating_sub(y));
    let fit = if laws.len() > room { room.saturating_sub(1) } else { laws.len() };
    if fit < laws.len() {
        let (rest, s) = (laws.len() - fit, if laws.len() - fit == 1 { "" } else { "s" });
        let at = y + fit as u16;
        if at < inner.bottom() {
            put(buf, inner.x, at, &format!("and {rest} more law{s}"), inner.width, style(theme.muted));
        }
    }
    for (alibi, law) in laws[..fit].iter().zip(model.laws.list()) {
        let (word, rest, tone) = verdict(alibi.answer(), theme);
        line(buf, y, &format!("law {}", law.number()), word, &rest.each_ref().map(|s| &**s), tone);
        y += 1;
    }
}

/// What a law comes to without the program, in a word and in a longer and a shorter line.
fn verdict(answer: Option<Answer>, theme: &Theme) -> (&'static str, [String; 2], Style) {
    let outcome = Outcome::of(answer);
    let tone = match outcome {
        Outcome::Broken => theme.crit,
        Outcome::Unclear => theme.warn,
        Outcome::Undecided | Outcome::Untested => theme.text_dim,
        Outcome::Kept => theme.ok,
    };
    let rest = match answer {
        None => ["it needs exact readings", ""].map(str::to_owned),
        Some(Answer { was: 0, most: 0, .. }) => ["as it was", ""].map(str::to_owned),
        Some(Answer { most: 0, was, .. }) => [format!("not broken at {was} samples"), format!("not {was}×")],
        Some(a) => {
            [format!("at {a} samples, not {}", a.was), format!("{}, not {}", a.to_string().replace(" to ", "–"), a.was)]
        }
    };
    let word = if outcome == Outcome::Broken { "still broken" } else { outcome.word() };
    (word, rest, style(tone))
}
