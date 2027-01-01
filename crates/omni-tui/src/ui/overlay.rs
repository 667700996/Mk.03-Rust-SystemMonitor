//! What lies over everything else: the keys and the question before a signal.

use super::theme::Theme;
use super::widgets::{put, put_bold};
use super::{panel, style, title};
use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::text::Span;
use ratatui::widgets::{Clear, Widget};

pub(super) fn centered(area: Rect, w: u16, h: u16) -> Rect {
    let (w, h) = (w.min(area.width), h.min(area.height));
    Rect::new(area.x + (area.width - w) / 2, area.y + (area.height - h) / 2, w, h)
}

/// Keys and what they do. A line without a deed is a title; what follows a bar may be left out.
pub(super) type Keys = [&'static [(&'static str, &'static str)]; 2];

/// A page of the help: the keys in two columns, and what is under the hood.
pub(super) struct Page {
    pub keys: Keys,
    hood: [&'static str; 4],
}

/// The keys while the panels are shown.
pub(super) const ON_PANELS: Page = Page {
    keys: [
        &[
            ("PROCESSES", ""),
            ("↑ ↓  j k", "select"),
            ("PgUp/Dn g G", "page| / top, bottom"),
            ("/", "fuzzy search| (fzy)"),
            ("s", "cycle sort| column"),
            ("c m p n", "sort| cpu/mem/pid/name"),
            ("t", "process tree"),
            ("x", "signal| (TERM / KILL)"),
            ("VIEW", ""),
            ("+  -  T", "interval / theme"),
            ("[  ]  C", "turn a chapter| / all"),
            ("u  r", "unwritten laws| / job"),
            ("a  v  o", "atlas, vs, land"),
            ("Esc  q", "put away / quit"),
        ],
        &[
            ("TIME TRAVEL", ""),
            ("space", "pause / resume| live"),
            ("← →  h l", "step one dot"),
            ("⇧← ⇧→  H L", "step ten dots"),
            ("z  Z  0", "zoom out / in| / reset"),
            ("Home  End", "oldest / live"),
            ("click", "seek| on any chart"),
            ("→  at live", "the forecast"),
            ("d", "similar moment"),
            ("f", "forecast| on / off"),
            ("QUESTIONS", ""),
            ("w", "past without it"),
            ("e  E", "what it causes| / end"),
            (":  1…9  y", "law / last break| / why"),
        ],
    ],
    hood: [
        "Under the hood: P² quantiles · Welford moments · monotonic-deque peaks ·",
        "nearest-neighbour forecasts with a proven miss rate · temporal-logic",
        "laws · exact permutation tests · optimal change points · context-mixing",
        "arithmetic coding · fzy-optimal fuzzy matching · OKLab gradients.",
    ],
};

/// The keys while the past is seen as land.
pub(super) const ON_LAND: Page = Page {
    keys: [
        &[
            ("THE EYE", ""),
            ("<  >", "turn| round the land"),
            ("PgUp/Dn", "rise / sink"),
            ("+  -", "nearer / further"),
            ("drag", "turn and rise"),
            ("TIME", ""),
            ("← →  h l", "step one dot"),
            ("→  at live", "the forecast"),
            ("↑ ↓", "a row back / on"),
            ("Home  End", "oldest / live"),
            ("click", "that moment"),
            ("space", "pause / resume"),
        ],
        &[
            ("TIME IN A ROW", ""),
            (",  .", "shorter / longer| by a little"),
            ("z  Z", "twice / half| as long"),
            ("0", "one turn| of rhythm"),
            ("HEIGHT", ""),
            ("c m n", "cpu / mem / net"),
            ("s", "sea at a law"),
            (":", "write a law"),
            ("VIEW", ""),
            ("T", "theme|, and with it the hour"),
            ("o  Esc", "the panels"),
            ("q", "quit"),
        ],
    ],
    hood: [
        "Under the hood: rows as long as one turn of a rhythm, so what returns",
        "stands behind itself · rays through a pyramid of maxima · light that air",
        "and ozone scatter · Fresnel's mirror · for every character the shape and",
        "the two colours that come closest. No library, no picture file.",
    ],
};

/// The keys while the hidden clocks are on display.
pub(super) const ON_CLOCKS: Page = Page {
    keys: [
        &[
            ("THE CLOCKS", ""),
            ("↑ ↓  j k", "which one"),
            ("enter", "a law for it|: to go on"),
            ("o", "its land|, a beat a row"),
            ("1 … 9", "last break| of a law"),
            ("THE EYE", ""),
            ("<  >", "turn| round the sun"),
            ("PgUp/Dn", "rise / sink"),
            ("+  -", "nearer / further"),
            ("drag", "turn and rise"),
        ],
        &[
            ("TIME", ""),
            ("← →  h l", "step one dot"),
            ("→  at live", "beats to come"),
            ("Home  End", "oldest / live"),
            ("click", "clock| or moment"),
            ("space", "pause / resume"),
            ("VIEW", ""),
            ("T", "theme"),
            ("b  Esc", "the panels"),
            ("q", "quit"),
        ],
    ],
    hood: [
        "Under the hood: Kalman's filter over every way that the beats could be",
        "counted · Student's distribution for the next one · each beat a bet",
        "against chance, and Ville's inequality for what it proves · many are",
        "listened to at once, and what is told of them is chance once in 100.",
    ],
};

pub(super) fn draw_help(buf: &mut Buffer, area: Rect, theme: &Theme, page: &Page) {
    let r = centered(area, 76, 24);
    Clear.render(r, buf);
    let inner =
        panel(buf, r, theme, title("omni", theme.accent, vec![Span::styled("— keys", style(theme.text_dim))]), None);
    let columns = page.keys;
    let notes = wrapped(&page.hood.join(" "), usize::from(inner.width.saturating_sub(2)));
    // The keys come first; the air around them and the rest are for larger terminals.
    let longest = columns.iter().map(|c| c.len()).max().unwrap_or(0) as u16;
    let top = inner.y + u16::from(inner.height > longest);
    let fits = usize::from(inner.height) >= usize::from(longest) + notes.len() + 2;
    let col_w = inner.width / 2;
    // On the narrowest terminals a description ends at its bar.
    let keys = if col_w < 36 { 12 } else { 14 };
    let room = usize::from(col_w.saturating_sub(keys + 1));
    for (ci, col) in columns.iter().enumerate() {
        let x0 = inner.x + 1 + col_w * ci as u16;
        for (ri, (k, v)) in col.iter().enumerate() {
            let y = top + ri as u16;
            if y >= inner.bottom() {
                break;
            }
            if v.is_empty() {
                put_bold(buf, x0, y, k, col_w, theme.accent);
            } else {
                put_bold(buf, x0 + 1, y, k, 12, theme.text);
                let (short, rest) = v.split_once('|').unwrap_or((v, ""));
                let whole = format!("{short}{rest}");
                let text = if whole.chars().count() <= room { &whole } else { short };
                put(buf, x0 + keys, y, text, room as u16, style(theme.text_dim));
            }
        }
    }
    for (i, n) in notes.iter().enumerate().filter(|_| fits) {
        let y = inner.bottom().saturating_sub(notes.len() as u16 + 1) + i as u16;
        put(buf, inner.x + 1, y, n, inner.width.saturating_sub(2), style(theme.muted));
    }
}

/// Text in lines of at most `wide` letters, broken between words.
pub(super) fn wrapped(text: &str, wide: usize) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    for word in text.split(' ') {
        match lines.last_mut() {
            Some(line) if line.chars().count() + 1 + word.chars().count() <= wide => {
                line.push(' ');
                line.push_str(word);
            }
            _ => lines.push(word.to_owned()),
        }
    }
    lines
}

pub(super) fn draw_confirm(buf: &mut Buffer, area: Rect, theme: &Theme, name: &str, pid: u32) {
    let r = centered(area, 58, 7);
    Clear.render(r, buf);
    let inner = panel(buf, r, theme, title("SIGNAL", theme.crit, vec![]), None);
    let x = inner.x + 2;
    let y = put(buf, x, inner.y + 1, "Terminate ", inner.width, style(theme.text));
    let y2 = put_bold(buf, y, inner.y + 1, name, inner.width.saturating_sub(y - inner.x + 12), theme.text);
    put(buf, y2, inner.y + 1, &format!(" (pid {pid})?"), inner.right().saturating_sub(y2), style(theme.text_dim));
    let mut x = x;
    for (k, v, c) in
        [("y", " SIGTERM   ", theme.warn), ("K", " SIGKILL   ", theme.crit), ("esc", " cancel", theme.text_dim)]
    {
        x = put_bold(buf, x, inner.y + 3, k, 4, c);
        x = put(buf, x, inner.y + 3, v, 12, style(theme.text_dim));
    }
}
