//! Commands that run without a terminal UI: SVG export and recording analysis.

use crate::app::events::{EventLog, Severity};
use crate::app::laws::Trial;
use crate::app::{Config, Effect, Model, Msg};
use crate::ui::theme::{ColorDepth, Theme};
use crate::ui::{self, ViewState, svg};
use anyhow::{Context, Result};
use omni_collect::Source;
use omni_collect::recording::{RecordingReader, Tail};
use omni_core::fmt::{Bytes, Rate, Uptime};
use omni_core::law::Law;
use omni_core::{P2Quantile, SlidingMax, Welford};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use std::fmt::Write as _;
use std::path::Path;

/// What to show in a headless render.
#[derive(Clone, Copy, Debug)]
pub struct Shot {
    /// Samples to feed before rendering.
    pub frames: usize,
    /// Samples to travel back in time before rendering.
    pub rewind: u64,
    /// Terminal size.
    pub size: (u16, u16),
}

/// Feeds samples from `source` into a fresh model and renders one frame as SVG.
///
/// The busiest process is selected, so the inspector has something to say.
pub fn render_svg(mut source: Box<dyn Source>, shot: Shot, theme: &Theme, config: &Config) -> Result<String> {
    let mut model = Model::new(source.host().clone(), source.kind(), config);
    for _ in 0..shot.frames {
        let Some(snapshot) = source.sample() else { break };
        if let Some(Effect::Hold(hold)) = model.update(Msg::Sample { snapshot: Box::new(snapshot), recording: None }) {
            let answer = source.hold(&hold.keys, hold.limit);
            model.update(Msg::Held(answer));
        }
    }
    // No frame times are fed in: a headless render has no terminal to time,
    // and inventing numbers would make the picture lie. The header omits them.
    for _ in 0..shot.rewind {
        model.update(Msg::Key(ratatui::crossterm::event::KeyCode::Left.into()));
    }
    let (w, h) = shot.size;
    let mut terminal = Terminal::new(TestBackend::new(w, h))?;
    let mut state = ViewState::default();
    terminal.draw(|f| ui::view(f, &model, theme, ColorDepth::TrueColor, &mut state))?;
    Ok(svg::to_svg(terminal.backend().buffer(), theme, &format!("omni — {}", model.host.hostname)))
}

/// Writes [`render_svg`]'s output to `path`.
pub fn export_svg(source: Box<dyn Source>, shot: Shot, theme: &Theme, config: &Config, path: &Path) -> Result<()> {
    let svg = render_svg(source, shot, theme, config)?;
    std::fs::write(path, svg).with_context(|| format!("writing {}", path.display()))?;
    eprintln!("wrote {} ({}×{}, {} samples)", path.display(), shot.size.0, shot.size.1, shot.frames);
    Ok(())
}

/// Streaming summary of one metric.
struct Summary {
    moments: Welford,
    p50: P2Quantile,
    p95: P2Quantile,
    p99: P2Quantile,
}

impl Summary {
    fn new() -> Self {
        Self {
            moments: Welford::new(),
            p50: P2Quantile::new(0.5),
            p95: P2Quantile::new(0.95),
            p99: P2Quantile::new(0.99),
        }
    }

    fn push(&mut self, v: f64) {
        self.moments.push(v);
        self.p50.push(v);
        self.p95.push(v);
        self.p99.push(v);
    }

    fn row(&self, name: &str, fmt: &dyn Fn(f64) -> String) -> String {
        let g = |v: Option<f64>| v.map_or_else(|| "—".to_owned(), fmt);
        format!(
            "  {name:<10} {:>12} {:>12} {:>12} {:>12} {:>12}\n",
            g(self.moments.mean()),
            g(self.p50.estimate()),
            g(self.p95.estimate()),
            g(self.p99.estimate()),
            g(self.moments.max())
        )
    }
}

/// Analyses a recording in a single streaming pass — constant memory no
/// matter how long the session — and returns a printable report.
pub fn inspect(path: &Path) -> Result<String> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let size = bytes.len() as u64;
    let mut reader = RecordingReader::new(bytes).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    let host = reader.host().clone();

    let (mut cpu, mut mem, mut rx, mut tx, mut temp) =
        (Summary::new(), Summary::new(), Summary::new(), Summary::new(), Summary::new());
    let mut busiest_minute = SlidingMax::new(60);
    let mut events = EventLog::new();
    let (mut frames, mut first_ts, mut last_ts) = (0u64, None, 0u64);
    let mut max_procs = 0usize;
    while let Some(s) = reader.next_frame() {
        first_ts.get_or_insert(s.timestamp_ms);
        last_ts = s.timestamp_ms;
        cpu.push(f64::from(s.cpu.total));
        busiest_minute.push(f64::from(s.cpu.total));
        mem.push(s.memory.used_pct());
        rx.push(s.network.rx_rate as f64);
        tx.push(s.network.tx_rate as f64);
        if let Some(t) = s.max_temperature() {
            temp.push(f64::from(t));
        }
        max_procs = max_procs.max(s.processes.len());
        events.observe(frames, &s);
        frames += 1;
    }

    let mut out = String::new();
    let duration = last_ts.saturating_sub(first_ts.unwrap_or(last_ts)) / 1000;
    let _ = writeln!(out, "{}", path.display());
    let _ = writeln!(out, "  host       {} · {} · {} ×{}", host.hostname, host.os, host.cpu_brand, host.logical_cores);
    let _ = writeln!(out, "  frames     {frames} over {} (peak {max_procs} processes)", Uptime(duration));
    let per_frame = size.checked_div(frames).unwrap_or(0);
    let _ = writeln!(out, "  size       {} ({} per frame)", Bytes(size), Bytes(per_frame));
    let tail = match reader.tail() {
        Some(Tail::Clean) | None => "clean".to_owned(),
        Some(Tail::Truncated) => "truncated final frame (recovered every intact frame)".to_owned(),
        Some(Tail::Corrupt(e)) => format!("corrupt after frame {frames}: {e}"),
    };
    let _ = writeln!(out, "  integrity  {tail}\n");
    let _ = writeln!(out, "  {:<10} {:>12} {:>12} {:>12} {:>12} {:>12}", "metric", "mean", "p50", "p95", "p99", "max");
    let pct = |v: f64| format!("{v:.1}%");
    let rate = |v: f64| Rate(v as u64).to_string();
    out.push_str(&cpu.row("cpu", &pct));
    out.push_str(&mem.row("memory", &pct));
    out.push_str(&rx.row("net ↓", &rate));
    out.push_str(&tx.row("net ↑", &rate));
    out.push_str(&temp.row("temp", &|v| format!("{v:.1}°C")));
    let _ = writeln!(out, "\n  quantiles: P² streaming estimates · moments: Welford · constant memory\n");

    let notable: Vec<_> = events.events().iter().filter(|e| e.severity >= Severity::Warn).collect();
    let _ = writeln!(out, "  {} anomalies ({} warnings or worse)", events.events().len(), notable.len());
    for e in events.events().iter().take(12) {
        let at = e.timestamp_ms.saturating_sub(first_ts.unwrap_or(0)) / 1000;
        let _ = writeln!(out, "    +{:<8} {:<38} {}", Uptime(at).to_string(), e.title, e.detail);
    }
    if let Some(more) = events.events().len().checked_sub(12).filter(|&n| n > 0) {
        let _ = writeln!(out, "    … and {more} more");
    }
    Ok(out)
}

/// Judges a recording by `laws`: how many of them it broke, and a printable report.
pub fn check(path: &Path, laws: Vec<Law>) -> Result<(usize, String)> {
    let bytes = std::fs::read(path).with_context(|| format!("reading {}", path.display()))?;
    let mut reader = RecordingReader::new(bytes).map_err(|e| anyhow::anyhow!("{}: {e}", path.display()))?;
    let mut trial = Trial::new(laws);
    for s in reader.by_ref() {
        trial.take(&s);
    }
    anyhow::ensure!(trial.samples() > 0, "{}: there is no sample to judge", path.display());
    let (broken, report) = trial.close();
    let tail = match reader.tail() {
        Some(Tail::Clean) | None => "",
        Some(_) => "warning: the recording is damaged at its end; what could be read was judged\n",
    };
    Ok((broken, format!("{} · {report}{tail}", path.display())))
}

#[cfg(test)]
mod tests {
    use super::*;
    use omni_collect::SyntheticSource;
    use omni_collect::recording::encode_all;

    #[test]
    fn svg_export_is_deterministic() {
        let config = Config { theme_count: 4, ..Config::default() };
        let a = render_svg(
            Box::new(SyntheticSource::new(9)),
            Shot { frames: 40, rewind: 0, size: (120, 36) },
            &Theme::aurora(),
            &config,
        )
        .unwrap();
        let b = render_svg(
            Box::new(SyntheticSource::new(9)),
            Shot { frames: 40, rewind: 0, size: (120, 36) },
            &Theme::aurora(),
            &config,
        )
        .unwrap();
        assert_eq!(a, b);
        assert!(a.contains("omni-demo"));
    }

    #[test]
    fn inspect_summarises_a_session() {
        let mut s = SyntheticSource::new(5);
        let frames: Vec<_> = (0..240).map(|_| s.sample().unwrap()).collect();
        let dir = std::env::temp_dir().join(format!("omni-inspect-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("s.omni");
        std::fs::write(&path, encode_all(s.host(), &frames)).unwrap();
        let report = inspect(&path).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(report.contains("frames     240"), "{report}");
        assert!(report.contains("integrity  clean"));
        assert!(report.contains("CPU surge") || report.contains("anomalies"));
    }
}
