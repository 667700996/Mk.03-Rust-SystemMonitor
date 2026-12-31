//! The chapters: a ribbon under the CPU chart, and a panel with the activities that come back.

use super::theme::Theme;
use super::widgets::{TimeAxis, put, put_bold, put_right};
use super::{panel, still_now, style, title};
use crate::app::Model;
use crate::app::chapters::{Book, Row, length};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::Color;
use ratatui::text::Span;

/// The background of an activity; what is quiet stays quiet.
fn tint(book: &Book, activity: Option<usize>, theme: &Theme) -> Color {
    match activity {
        Some(a) if book.name_of(a) != "quiet" => theme.tint(a).color(),
        _ => theme.surface_alt.color(),
    }
}

/// What usually comes after a chapter, if it does so more often than not.
fn next(row: &Row) -> Option<usize> {
    row.next.filter(|(_, n, of)| *of >= 3 && n * 2 > *of).map(|(next, ..)| next)
}

/// Draws the chapters on the time axis of the chart above, and what should come next where the future is.
pub(super) fn draw_ribbon(buf: &mut Buffer, [past, future]: [Rect; 2], model: &Model, ax: TimeAxis, theme: &Theme) {
    let (book, w) = (&model.book, usize::from(past.width) * 2);
    // How long a chapter went on after the moment on display is none of its business.
    let now = model.shown().map_or(0, |s| s.timestamp_ms);
    let chapter = |cell: u16| {
        let px = usize::from(cell) * 2 + 1;
        ax.dot_at(px, w).and_then(|_| book.at(ax.seq_at(px, w)))
    };
    let mut from = 0;
    while from < past.width {
        let Some((c, certain)) = chapter(from) else {
            from += 1;
            continue;
        };
        let to = (from + 1..past.width).find(|&x| chapter(x).is_none_or(|(d, _)| d.start != c.start));
        let to = to.unwrap_or(past.width);
        let (x, end) = (past.x + from, past.x + to);
        for x in x..end {
            buf[(x, past.y)].set_char(' ').set_bg(tint(book, c.activity, theme));
        }
        let begins = from > 0 || ax.dot_at(0, w).is_none_or(|dot| dot << ax.zoom <= c.start);
        put(
            buf,
            x,
            past.y,
            if !begins {
                "‹"
            } else if certain {
                "▏"
            } else {
                "┊"
            },
            1,
            style(theme.text_dim),
        );
        let room = end - x - 1;
        let letter = c.activity.map_or_else(String::new, Book::letter);
        let wide = |s: &str| Span::raw(s).width() as u16;
        if wide(&letter) <= room {
            let x = put_bold(buf, x + 1, past.y, &letter, room, theme.text);
            let x = if letter.is_empty() { x } else { x + 1 };
            let name = book.name_in(c);
            let long = length(c.so_far(now));
            let left = end.saturating_sub(x);
            if wide(name) <= left {
                let x = put(buf, x, past.y, name, left, style(theme.text));
                if x + 2 + wide(&long) <= end {
                    put(buf, x + 1, past.y, &long, end - x, style(theme.text));
                }
            } else if left >= 5 {
                let x = put(buf, x, past.y, name, left - 1, style(theme.text));
                put(buf, x, past.y, "…", 1, style(theme.text));
            }
        }
        from = to;
    }
    let cursor = ax.cursor.and_then(|c| ax.px_of(c, w));
    if let Some(px) = cursor {
        buf[(past.x + px as u16 / 2, past.y)].set_bg(theme.cursor.color());
    }

    // At the live edge: what comes next, and when.
    let present = book.chapters().next_back().filter(|_| model.cursor.is_none() && !model.finished);
    let Some((now, activity)) = present.and_then(|c| Some((c, c.activity?))) else { return };
    let rows = book.table(None);
    let Some(row) = rows.iter().find(|row| row.activity == activity) else { return };
    let (Some(next), Some((usual, ..))) = (next(row), row.usual) else { return };
    let wait = usual - now.secs;
    let when = if wait > 0.5 { format!(" in {}", length(wait)) } else { " due".to_owned() };
    let texts = [format!("{}{when}", book.title(next)), format!("{}{when}", Book::letter(next))];
    if let Some(text) = texts.iter().find(|t| Span::raw(t.as_str()).width() + 2 <= usize::from(future.width)) {
        put(buf, future.x + 1, future.y, text, future.width, style(theme.muted));
    }
}

/// The rows the panel is worth, borders included.
pub(super) fn chapters_height(model: &Model) -> u16 {
    (model.book.activities() as u16).clamp(4, 12) + 5
}

/// The chapter on display, and all activities up to that moment.
pub(super) fn draw_chapters(buf: &mut Buffer, area: Rect, model: &Model, theme: &Theme) {
    let (book, seq) = (&model.book, model.shown_seq().unwrap_or(0));
    let now = model.shown().map_or(0, |s| s.timestamp_ms);
    let rows = book.table(Some((seq, now)));
    let here = book.at(seq);
    let mut rest = vec![Span::styled(
        format!("{} {}", rows.len(), if rows.len() == 1 { "activity" } else { "activities" }),
        style(theme.text_dim),
    )];
    rest.extend(still_now(model, theme));
    let inner = panel(buf, area, theme, title("CHAPTERS", theme.accent, rest), None);
    let Some((c, certain)) = here.filter(|_| inner.height >= 3) else { return };
    let row = c.activity.and_then(|a| rows.iter().find(|row| row.activity == a));

    // The present one, up to the moment on display.
    let name = c.activity.map_or_else(|| book.name_in(c).to_owned(), |a| book.title(a));
    let x = put_bold(buf, inner.x, inner.y, &name, inner.width, theme.text);
    let ended = seq + 1 == c.end && book.chapters().any(|d| d.start == c.end);
    let long = format!("{} {}", if ended { "for" } else { "so far" }, length(c.so_far(now)));
    let usual = row.and_then(|row| row.usual).map_or_else(String::new, |(usual, least, most)| {
        format!(", usually {} ({}–{})", length(usual), length(least), length(most))
    });
    let begin = if certain { "" } else { ", its beginning may still move" };
    let forms = [format!("{long}{usual}{begin}"), format!("{long}{usual}"), long];
    let room = usize::from(inner.right().saturating_sub(x + 2));
    if let Some(text) = forms.iter().find(|t| Span::raw(t.as_str()).width() <= room) {
        put(buf, x + 2, inner.y, text, inner.width, style(theme.text_dim));
    }

    let y = inner.y + 1;
    let columns = [0, 6, 11, 19].map(|left| inner.right().saturating_sub(left));
    for (right, head) in columns.into_iter().zip(["SHARE", "NEXT", "USUALLY", "TIMES"]) {
        put_right(buf, right, y, head, style(theme.muted));
    }
    put(buf, inner.x + 2, y, "ACTIVITY", 8, style(theme.muted));
    let all: f64 = rows.iter().map(|row| row.secs).sum();
    let (list, places) = (y + 1..inner.bottom(), usize::from(inner.bottom().saturating_sub(y + 1)));
    // The one on display is always among them.
    let current = rows.iter().position(|row| Some(row.activity) == c.activity);
    let mut order: Vec<usize> = (0..rows.len()).collect();
    if let Some(i) = current.filter(|&i| i >= places && places > 0) {
        order.swap(places - 1, i);
    }
    for (y, i) in list.zip(order) {
        let row = &rows[i];
        if current == Some(i) {
            put(buf, inner.x, y, "▌", 1, style(theme.accent));
        }
        let x = inner.x + 2;
        let letter = Book::letter(row.activity);
        for (n, ch) in format!("{letter:^3}").chars().enumerate() {
            buf[(x + n as u16, y)].set_char(ch).set_fg(theme.text.color()).set_bg(tint(
                book,
                Some(row.activity),
                theme,
            ));
        }
        let [share, then, usual, times] = [
            format!("{:.0}%", row.secs / all.max(1.0) * 100.0),
            next(row).map_or_else(|| "—".to_owned(), Book::letter),
            row.usual.map_or_else(|| "—".to_owned(), |(usual, ..)| length(usual)),
            format!("{}×", row.times),
        ];
        for (right, text) in columns.into_iter().zip([share, then, usual, times]) {
            put_right(buf, right, y, &text, style(theme.text_dim));
        }
        let room = inner.right().saturating_sub(25 + x + 4);
        let name = book.name_of(row.activity);
        put(buf, x + 4, y, name, room, style(theme.text));
        if Span::raw(name).width() > usize::from(room) && room > 0 {
            put(buf, x + 3 + room, y, "…", 1, style(theme.text));
        }
    }
}
