//! Command-line interface.

use clap::{Parser, ValueEnum};
use omni_core::Law;
use std::path::PathBuf;

/// A real-time system observatory for the terminal.
///
/// Streaming statistics (P² percentiles, Welford moments, sliding-window
/// peaks), adaptive anomaly detection, a fuzzy-searchable process tree, time
/// travel through the last N samples and into the next minute, and lossless
/// session recording.
#[derive(Debug, Parser)]
#[command(name = "omni", version, about, long_about = None, after_help = AFTER_HELP)]
pub struct Cli {
    /// Sampling interval in milliseconds.
    #[arg(short, long, default_value_t = 1000, value_parser = clap::value_parser!(u64).range(100..=60_000))]
    pub interval: u64,

    /// Observe a deterministic synthetic workstation instead of this machine.
    #[arg(long, conflicts_with = "replay")]
    pub demo: bool,

    /// Seed for --demo.
    #[arg(long, default_value_t = 42)]
    pub seed: u64,

    /// Record the session to a .omni file.
    #[arg(short, long, value_name = "FILE", conflicts_with = "replay")]
    pub record: Option<PathBuf>,

    /// Replay a .omni recording at its original cadence.
    #[arg(long, value_name = "FILE")]
    pub replay: Option<PathBuf>,

    /// Compare --replay with an earlier recording, lined up by what the CPU did.
    #[arg(long, value_name = "FILE", requires = "replay")]
    pub against: Option<PathBuf>,

    /// A law the machine has to keep, such as "cpu > 80 -> cpu < 50 within 1m" (can be repeated).
    #[arg(short, long, value_name = "LAW", value_parser = crate::app::laws::read)]
    pub law: Vec<Law>,

    /// A file with a law on every line; empty lines and lines with # are skipped.
    #[arg(long, value_name = "FILE")]
    pub laws: Option<PathBuf>,

    /// Judge a .omni recording by the laws given and exit: with status 0 if all were kept, 1 if not.
    #[arg(long, value_name = "FILE", conflicts_with_all = ["replay", "record", "export_svg", "inspect", "backtest"])]
    pub check: Option<PathBuf>,

    /// Playback speed multiplier for --replay.
    #[arg(long, default_value_t = 1.0)]
    pub speed: f64,

    /// Samples kept for charts and time travel.
    #[arg(long, default_value_t = 600, value_parser = clap::value_parser!(u64).range(16..=100_000))]
    pub history: u64,

    /// Start with charts of 2^N samples a dot (z and Z zoom out and in).
    #[arg(long, value_name = "N", default_value_t = 0, value_parser = clap::value_parser!(u32).range(0..=20))]
    pub zoom: u32,

    /// Find out what a program causes: pause it at random moments and watch the others.
    #[arg(long = "try", value_name = "NAME|PID", conflicts_with = "replay")]
    pub attempt: Option<String>,

    /// Pause processes on orders from another omni, and let go when it is gone.
    #[arg(long, hide = true)]
    pub warden: bool,

    /// Do not forecast CPU and memory (the f key switches it on and off).
    #[arg(long)]
    pub no_forecast: bool,

    /// Start this many samples in the future, once there is a forecast.
    #[arg(long, value_name = "SAMPLES", default_value_t = 0, conflicts_with_all = ["no_forecast", "rewind"],
          value_parser = clap::value_parser!(u16).range(0..=60))]
    pub ahead: u16,

    /// Colour theme.
    #[arg(short, long, default_value = "nebula", value_parser = ["nebula", "aurora", "ember", "paper"])]
    pub theme: String,

    /// Start in process-tree view.
    #[arg(long)]
    pub tree: bool,

    /// Initial sort column.
    #[arg(long, value_parser = ["cpu", "mem", "pid", "name"], default_value = "cpu")]
    pub sort: String,

    /// Colour depth; `auto` turns it off if `NO_COLOR` is set.
    #[arg(long, value_enum, default_value_t = ColorMode::Auto)]
    pub color: ColorMode,

    /// Render one frame headlessly to an SVG file and exit (pairs well with --demo).
    #[arg(long, value_name = "FILE")]
    pub export_svg: Option<PathBuf>,

    /// Samples to collect before --export-svg renders.
    #[arg(long, default_value_t = 150)]
    pub frames: usize,

    /// For --export-svg: travel this many samples back in time before rendering.
    #[arg(long, default_value_t = 0)]
    pub rewind: u64,

    /// Terminal size for --export-svg, as COLSxROWS.
    #[arg(long, default_value = "164x50", value_parser = parse_size)]
    pub size: (u16, u16),

    /// Print a statistical summary of a .omni recording and exit.
    #[arg(long, value_name = "FILE", conflicts_with_all = ["replay", "record", "export_svg"])]
    pub inspect: Option<PathBuf>,

    /// Score the forecasts against a .omni recording, next to simpler ones, and exit.
    #[arg(long, value_name = "FILE", conflicts_with_all = ["replay", "record", "export_svg", "inspect"])]
    pub backtest: Option<PathBuf>,
}

/// Colour depth selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum ColorMode {
    /// Detect from the environment.
    Auto,
    /// 24-bit colour.
    Truecolor,
    /// The xterm 256-colour palette.
    #[value(name = "256")]
    Ansi256,
}

const AFTER_HELP: &str = "\
Examples:
  omni                                  observe this machine
  omni --demo                           a deterministic synthetic workstation
  omni -r today.omni                    observe and record
  omni --replay today.omni --speed 4    play it back at 4x
  omni --replay new.omni --against old.omni
                                        what is different this time?
  omni --inspect today.omni             summarise a recording
  omni --backtest today.omni            how good would the forecasts have been?
  omni -l 'cpu > 90 -> cpu < 60 within 30s'
                                        hold this machine to a law
  omni --check today.omni -l 'mem < 85' was it kept? (exit status 0 or 1)
  omni --try postgres                   what does it cause? pause it at random and see
  omni --demo --export-svg shot.svg     render a frame to SVG

Press ? inside omni for every key binding.";

fn parse_size(s: &str) -> Result<(u16, u16), String> {
    let (w, h) = s.split_once(['x', 'X', '×']).ok_or("expected COLSxROWS, e.g. 160x48")?;
    let w: u16 = w.trim().parse().map_err(|e| format!("bad width: {e}"))?;
    let h: u16 = h.trim().parse().map_err(|e| format!("bad height: {e}"))?;
    if w < 20 || h < 8 {
        return Err("size must be at least 20x8".into());
    }
    Ok((w, h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    #[test]
    fn cli_definition_is_valid() {
        Cli::command().debug_assert();
    }

    #[test]
    fn parses_sizes_and_conflicts() {
        assert_eq!(parse_size("160x48"), Ok((160, 48)));
        assert_eq!(parse_size("80×24"), Ok((80, 24)));
        assert!(parse_size("10x2").is_err());
        assert!(Cli::try_parse_from(["omni", "--demo", "--replay", "x.omni"]).is_err());
        let cli = Cli::try_parse_from(["omni", "-i", "250", "--color", "256", "-t", "ember"]).unwrap();
        assert_eq!((cli.interval, cli.color, cli.theme.as_str()), (250, ColorMode::Ansi256, "ember"));
        assert!(Cli::try_parse_from(["omni", "-i", "5"]).is_err());
    }
}
