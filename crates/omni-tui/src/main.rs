//! `omni` — a real-time system observatory for the terminal.

use anyhow::{Context, Result};
use clap::Parser;
use omni_collect::{LiveSource, RecordingWriter, ReplaySource, Sampler, Source, SyntheticSource};
use omni_tui::app::procs::SortKey;
use omni_tui::app::reference::Reference;
use omni_tui::app::{Config, Model};
use omni_tui::cli::{Cli, ColorMode};
use omni_tui::runtime::{self, Exit};
use omni_tui::signals::{self, ExitSignals};
use omni_tui::ui::theme::{ColorDepth, Theme};
use omni_tui::{backtest, headless, terminal::TerminalGuard};
use ratatui::crossterm::style::force_color_output;
use std::fs::File;
use std::io::BufWriter;
use std::sync::Arc;
use std::time::Duration;

fn main() -> Result<()> {
    let cli = Cli::parse();

    if let Some(path) = &cli.inspect {
        print!("{}", headless::inspect(path)?);
        return Ok(());
    }

    if let Some(path) = &cli.backtest {
        print!("{}", backtest::backtest(path)?);
        return Ok(());
    }

    let themes = Theme::all();
    let theme = themes.iter().position(|t| t.name == cli.theme).unwrap_or(0);
    let depth = match cli.color {
        ColorMode::Auto => ColorDepth::detect(),
        ColorMode::Truecolor => ColorDepth::TrueColor,
        ColorMode::Ansi256 => ColorDepth::Ansi256,
    };
    let interval = Duration::from_millis(cli.interval);
    let mut config = Config {
        interval,
        history: cli.history as usize,
        theme,
        theme_count: themes.len(),
        recording_to: cli.record.as_ref().map(|p| p.display().to_string()),
        tree: cli.tree,
        sort: match cli.sort.as_str() {
            "mem" => SortKey::Memory,
            "pid" => SortKey::Pid,
            "name" => SortKey::Name,
            _ => SortKey::Cpu,
        },
        forecast: !cli.no_forecast,
        ahead: cli.ahead,
        reference: match (&cli.against, &cli.replay) {
            (Some(against), Some(replay)) => Some(Arc::new(Reference::open(against, replay)?)),
            _ => None,
        },
    };

    let source: Box<dyn Source> = if let Some(path) = &cli.replay {
        Box::new(ReplaySource::open(path, cli.speed).with_context(|| format!("opening {}", path.display()))?)
    } else if cli.demo || cli.export_svg.is_some() {
        Box::new(SyntheticSource::new(cli.seed))
    } else {
        Box::new(LiveSource::new())
    };

    if let Some(path) = &cli.export_svg {
        config.recording_to = None;
        let shot = headless::Shot { frames: cli.frames, rewind: cli.rewind, size: cli.size };
        return headless::export_svg(source, shot, &themes[theme], &config, path);
    }

    let recorder = match &cli.record {
        Some(path) => {
            let file = File::create(path).with_context(|| format!("creating {}", path.display()))?;
            Some(RecordingWriter::new(BufWriter::new(file), source.host())?)
        }
        None => None,
    };

    let model = Model::new(source.host().clone(), source.kind(), &config);
    // crossterm drops colours by itself when NO_COLOR is set; `depth` has already
    // taken that into account, and an explicit --color outranks it.
    force_color_output(depth != ColorDepth::Monochrome);
    let exit_signals = ExitSignals::install()?;
    let sampler = Sampler::spawn(source, interval, recorder);
    let mut guard = TerminalGuard::enter()?;
    let result = runtime::run(guard.terminal(), &sampler, &exit_signals, model, &themes, depth);
    drop(guard);
    drop(sampler);
    if let Exit::Signal(signal) = result? {
        signals::terminate(signal)?;
    }
    Ok(())
}
