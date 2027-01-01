//! Command-line interface.

use crate::app::laws;
use crate::verbs::{self, Line};
use clap::{Parser, ValueEnum};
use omni_collect::Machine;
use omni_collect::replay::Moment;
use omni_lumen::cells::Family;
use std::io::Write;
use std::path::PathBuf;

/// A real-time system observatory for the terminal.
///
/// Streaming statistics (P² percentiles, Welford moments, sliding-window
/// peaks), adaptive anomaly detection, a fuzzy-searchable process tree, time
/// travel through the last N samples and into the next minute, and lossless
/// session recording.
#[derive(Debug, Parser)]
#[allow(clippy::struct_excessive_bools)] // every flag is its own
#[command(name = "omni", version, about, long_about = None, after_help = format!("{}\n{EXAMPLES}", verbs::list()))]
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

    /// Record the session to a .omni file; one that is there already is kept with a ~ after its name.
    #[arg(short, long, value_name = "FILE", conflicts_with = "replay")]
    pub record: Option<PathBuf>,

    /// Replay a .omni recording at its original cadence.
    #[arg(long, value_name = "FILE")]
    pub replay: Option<PathBuf>,

    /// Compare --replay with an earlier recording, lined up by what the CPU did.
    #[arg(long, value_name = "FILE", requires = "replay")]
    pub against: Option<PathBuf>,

    /// A law the machine has to keep, such as "cpu > 80 -> cpu < 50 within 1m" (can be repeated).
    #[arg(short, long, value_name = "LAW", value_parser = laws::statement)]
    pub law: Vec<String>,

    /// A file with a law on every line; empty lines and lines with # are skipped.
    #[arg(long, value_name = "FILE")]
    pub laws: Option<PathBuf>,

    /// Judge a .omni recording by the laws given and exit: with status 0 if all were kept, 1 if not.
    #[arg(long, value_name = "FILE", conflicts_with_all = ["replay", "record", "export_svg", "inspect", "backtest"])]
    pub check: Option<PathBuf>,

    /// Playback speed multiplier for --replay.
    #[arg(long, default_value_t = 1.0)]
    pub speed: f64,

    /// Begin --replay at a time of day in UTC (14:30) or so long after the start (1h20m), with the past before it.
    #[arg(long, value_name = "WHEN", requires = "replay",
          conflicts_with_all = ["against", "frames", "demo", "record", "check", "inspect", "backtest"])]
    pub at: Option<Moment>,

    /// Samples kept for charts and time travel.
    #[arg(long, default_value_t = 600, value_parser = clap::value_parser!(u64).range(16..=100_000))]
    pub history: u64,

    /// Start with charts of 2^N samples a dot (z and Z zoom out and in).
    #[arg(long, value_name = "N", default_value_t = 0, value_parser = clap::value_parser!(u32).range(0..=20))]
    pub zoom: u32,

    /// Show what the machine would have looked like without a program; with --check, judge the laws without it.
    #[arg(long, value_name = "NAME", conflicts_with_all = ["inspect", "backtest"])]
    pub without: Option<String>,

    /// Find out what a program causes: pause it at random moments and watch the others.
    #[arg(long = "try", value_name = "NAME|PID", conflicts_with = "replay")]
    pub attempt: Option<String>,

    /// Watch another machine, over ssh, where omni has to be installed too; repeat it for several. TARGET is what ssh
    /// takes, "." for this machine, "!COMMAND" for anything that leads to an `omni --pipe`, or demo:SEED[+SECONDS]
    /// for a fictional one whose story runs so many seconds late.
    #[arg(short, long, value_name = "[NAME=]TARGET",
          conflicts_with_all = ["demo", "replay", "record", "check", "inspect", "contents", "mine", "repack", "backtest", "attempt", "without", "ahead", "pipe"])]
    pub machine: Vec<Machine>,

    /// Answer every byte that comes in with a sample, written to standard output as a recording, until there are no
    /// more: what --machine starts on the other machine.
    #[arg(long, conflicts_with_all = ["replay", "record", "check", "inspect", "contents", "mine", "repack", "backtest", "attempt", "export_svg"])]
    pub pipe: bool,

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

    /// Begin with the past as land: each row as long as a turn of the machine's rhythm (the o key).
    #[arg(long)]
    pub overlook: bool,

    /// Begin with the hidden clocks: whatever comes back at regular times, and when it does next (the b key).
    #[arg(long, conflicts_with = "overlook")]
    pub beats: bool,

    /// For --overlook: let the sea around the land stand at the number of this law, the first one being 1 (the s key).
    #[arg(long, value_name = "LAW", requires = "overlook", value_parser = clap::value_parser!(u16).range(1..))]
    pub sea: Option<u16>,

    /// The characters that pictures are made of; `auto` takes the finest that the terminal is known to draw.
    #[arg(long, value_enum, default_value_t = CellMode::Auto)]
    pub cells: CellMode,

    /// Move nothing on the screen but what has happened: the eye goes at once where it is sent.
    #[arg(long)]
    pub still: bool,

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

    /// Print the table of contents of a .omni recording: what the machine was doing, chapter by chapter, and exit.
    #[arg(long, value_name = "FILE", conflicts_with_all = ["replay", "record", "export_svg", "inspect", "backtest", "check"])]
    pub contents: Option<PathBuf>,

    /// Print which programs of a .omni recording move together, and exit.
    #[arg(long, value_name = "FILE",
          conflicts_with_all = ["replay", "record", "export_svg", "inspect", "backtest", "check", "contents", "mine", "machine", "pipe", "without"])]
    pub atlas: Option<PathBuf>,

    /// Print what comes back at regular times in a .omni recording, by what kind of clock and when next, and exit.
    #[arg(long, value_name = "FILE",
          conflicts_with_all = ["replay", "record", "export_svg", "inspect", "backtest", "check", "contents", "atlas", "mine", "machine", "pipe", "without"])]
    pub hear: Option<PathBuf>,

    /// Do a job in the lulls of the machine: run COMMAND, which takes so long (20m, 1h30m), while others need little, and
    /// pause it while they need much. Together with --demo or --replay the job is only imagined.
    #[arg(long, value_name = "TAKES", value_parser = span_ms, requires = "within",
          conflicts_with_all = ["inspect", "backtest", "check", "contents", "atlas", "mine", "repack", "machine", "pipe", "attempt"])]
    pub lull: Option<u64>,

    /// For --lull: it has to be done after so long at the latest. Then it runs whatever the others do.
    #[arg(long, value_name = "TIME", value_parser = span_ms, requires = "lull")]
    pub within: Option<u64>,

    /// For --lull: wait for the right moment, but once the job has begun do not pause it.
    #[arg(long, requires = "lull")]
    pub whole: bool,

    /// For --lull: learn the habits of the machine from this recording first.
    #[arg(long, value_name = "FILE", requires = "lull")]
    pub learn: Option<PathBuf>,

    /// For --lull: try it on a .omni recording, print what would have come of it, and exit.
    #[arg(long, value_name = "FILE", requires = "lull",
          conflicts_with_all = ["replay", "record", "export_svg", "inspect", "backtest", "check", "contents", "atlas", "mine", "repack", "machine", "pipe", "without", "attempt", "learn", "demo", "command"])]
    pub rehearse: Option<PathBuf>,

    /// For --lull: the job, after --, with everything it needs.
    #[arg(last = true, value_name = "COMMAND", requires = "lull")]
    pub command: Vec<String>,

    /// Write down the laws that a .omni recording has kept, for --laws to read, and exit; with --law "cpu < ?", the
    /// tightest value for each ?.
    #[arg(long, value_name = "FILE",
          conflicts_with_all = ["replay", "record", "export_svg", "inspect", "backtest", "check", "contents", "laws", "without"])]
    pub mine: Option<PathBuf>,

    /// Write a .omni recording anew, in the newest and smallest format, to the file --record names, and exit.
    #[arg(long, value_name = "FILE", requires = "record", conflicts_with_all = ["demo", "inspect", "export_svg", "check", "attempt"])]
    pub repack: Option<PathBuf>,

    /// Print the shortest stretch of a .omni recording that shows the --law to be broken, and exit. With --record it
    /// goes into a recording of its own, in which there is nothing but what the law speaks of.
    #[arg(long, value_name = "FILE",
          conflicts_with_all = ["demo", "replay", "export_svg", "inspect", "backtest", "check", "contents", "atlas", "mine", "repack", "laws", "machine", "pipe", "without", "attempt", "against", "lull"])]
    pub excerpt: Option<PathBuf>,

    /// Print a small story that would break this law, or that nothing can, and exit. With --record the story goes
    /// into a recording.
    #[arg(long, value_name = "LAW", value_parser = laws::law_text,
          conflicts_with_all = ["demo", "replay", "export_svg", "inspect", "backtest", "check", "contents", "atlas", "mine", "repack", "law", "laws", "machine", "pipe", "without", "attempt", "against", "lull", "excerpt"])]
    pub imagine: Option<String>,

    /// Score the forecasts against a .omni recording, next to simpler ones, and exit.
    #[arg(long, value_name = "FILE", conflicts_with_all = ["replay", "record", "export_svg", "inspect"])]
    pub backtest: Option<PathBuf>,
}

/// The characters that pictures are made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum CellMode {
    /// Detect from the environment.
    Auto,
    /// Two parts to a character: every terminal has them.
    Half,
    /// Four parts.
    Quadrant,
    /// Six parts: Unicode 13.
    Sextant,
    /// Eight parts: Unicode 16.
    Octant,
    /// Eight dots.
    Braille,
    /// Letters and signs of ASCII.
    Letters,
}

impl CellMode {
    /// The family that is meant, on a terminal that says this of itself. Whoever draws these characters itself has them
    /// whatever the font is; elsewhere quarters are the finest that can be relied on.
    #[must_use]
    pub fn family(self, term: &str, program: &str) -> Family {
        let draws = |name: &str| term.contains(name) || program.to_ascii_lowercase().contains(name);
        match self {
            Self::Auto if ["kitty", "ghostty", "wezterm", "foot"].into_iter().any(draws) => Family::Sextant,
            Self::Auto | Self::Quadrant => Family::Quadrant,
            Self::Half => Family::Half,
            Self::Sextant => Family::Sextant,
            Self::Octant => Family::Octant,
            Self::Braille => Family::Braille,
            Self::Letters => Family::Letters,
        }
    }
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
    /// No colour at all, as with `NO_COLOR`.
    None,
}

impl Cli {
    /// Reads the command line, in verbs or in flags, or ends the program with what there is to say about it.
    #[must_use]
    pub fn from_line() -> Self {
        match verbs::read(std::env::args_os().collect()) {
            Ok(Line::Flags(flags)) => Self::parse_from(flags),
            Ok(Line::Page(page)) => {
                // Whoever has closed the other end has read enough.
                _ = std::io::stdout().write_all(page.as_bytes());
                std::process::exit(0)
            }
            Err(why) => {
                eprintln!("error: {why}");
                std::process::exit(2)
            }
        }
    }
}

const EXAMPLES: &str = "\
Examples:
  omni                                  observe this machine
  omni -r today.omni                    observe and record
  omni -l 'cpu > 90 -> cpu < 60 within 30s'
                                        hold this machine to a law
  omni -m web1 -m db1 -l 'cpu@web1 > 80 -> cpu@db1 > 50 within 5s'
                                        a law between two of them

Press ? inside omni for every key binding.";

/// Reads `1h30m`, `90s` or `90`, in milliseconds.
fn span_ms(text: &str) -> Result<u64, String> {
    match text.parse() {
        Ok(Moment::After(secs)) if (1..=31 * 86_400).contains(&secs) => Ok(secs * 1_000),
        _ => Err(format!("'{text}' is no length of time between a second and 31 days, such as 1h30m")),
    }
}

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

    #[test]
    fn a_job_is_never_dropped_in_silence() {
        let parse = |more: &[&str]| {
            let all = ["omni", "--lull", "1m", "--within", "1h"].iter().chain(more).chain(&["--", "true"]);
            Cli::try_parse_from(all)
        };
        let cli = parse(&["-r", "new.omni", "--whole", "--learn", "old.omni"]).unwrap();
        assert_eq!((cli.lull, cli.within, cli.command), (Some(60_000), Some(3_600_000), vec!["true".to_owned()]));
        for mode in ["--inspect", "--check", "--contents", "--atlas", "--mine", "--backtest", "--rehearse"] {
            assert!(parse(&[mode, "x.omni"]).is_err(), "{mode}");
        }
        assert!(parse(&["-m", "a=demo:1"]).is_err() && parse(&["--pipe"]).is_err() && parse(&["--try", "1"]).is_err());
        assert!(parse(&["--repack", "x.omni", "-r", "y.omni"]).is_err());
        assert!(Cli::try_parse_from(["omni", "--", "true"]).is_err());
        let rehearse = ["omni", "--rehearse", "x.omni", "--lull", "1m", "--within", "1h"];
        assert!(Cli::try_parse_from(rehearse).is_ok());
    }
}
