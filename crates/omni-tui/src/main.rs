//! `omni` — a real-time system observatory for the terminal.

use anyhow::{Context, Result, anyhow, bail, ensure};
use omni_collect::{Fleet, LiveSource, ReplaySource, Sampler, Source, SyntheticSource, fleet, hold};
use omni_core::Law;
use omni_lumen::cells::Family;
use omni_tui::app::constellation::Constellation;
use omni_tui::app::experiment::SLOWEST;
use omni_tui::app::laws::{self, Report};
use omni_tui::app::lull::{Errand, Habits, Lull};
use omni_tui::app::procs::SortKey;
use omni_tui::app::reference::Reference;
use omni_tui::app::without::Program;
use omni_tui::app::{Config, Model};
use omni_tui::attend::{self, attend};
use omni_tui::cli::{CellMode, Cli, ColorMode};
use omni_tui::job::Job;
use omni_tui::runtime::{self, Exit};
use omni_tui::signals::{self, ExitSignals};
use omni_tui::ui::theme::{ColorDepth, Theme};
use omni_tui::{backtest, headless, rehearsal, terminal::TerminalGuard};
use ratatui::crossterm::style::force_color_output;
use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::io::{BufReader, IsTerminal};
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

/// The laws on the command line, then those in the file, as `read` understands them.
fn laws<T>(cli: &Cli, read: impl Fn(&str) -> Result<T, String>) -> Result<Vec<T>> {
    let one = |text: &String| match read(text) {
        Err(e) if text.contains('?') => bail!("{text}: {e}; --mine FILE --law '{text}' does that"),
        read => read.map_err(|e| anyhow!("{text}: {e}")),
    };
    let mut all: Vec<T> = cli.law.iter().map(one).collect::<Result<_>>()?;
    if let Some(path) = &cli.laws {
        let text = std::fs::read_to_string(path).with_context(|| format!("reading {}", path.display()))?;
        all.extend(laws::parse_file(&text, &read).with_context(|| format!("in {}", path.display()))?);
    }
    Ok(all)
}

/// Answers whoever holds the other end of the pipes.
fn pipe(cli: &Cli) -> Result<()> {
    let (questions, answers) = (std::io::stdin(), std::io::stdout());
    ensure!(
        !questions.is_terminal() && !answers.is_terminal(),
        "--pipe talks to another omni, not to a person: omni --machine starts it on the other end"
    );
    // Unlocked and unbuffered on this side: an answer has to leave at once.
    if cli.demo {
        fleet::serve(&mut SyntheticSource::new(cli.seed), questions.lock(), answers.lock())?;
    } else {
        fleet::serve(&mut LiveSource::new(), questions.lock(), answers.lock())?;
    }
    Ok(())
}

/// Watches several machines.
fn watch_all(cli: &Cli, mut config: Config, themes: &[Theme], (depth, family): (ColorDepth, Family)) -> Result<()> {
    let mut machines = cli.machine.clone();
    fleet::tell_apart(&mut machines);
    let names: Vec<Arc<str>> = machines.iter().map(|m| m.name.as_str().into()).collect();
    let (common, own) = laws(cli, |text| laws::read_among(text, &names))?.into_iter().partition(|(_, p)| !p.is_empty());
    let (common, own): (Vec<_>, Vec<(Law, Vec<usize>)>) = (common, own);
    config.laws = own.into_iter().map(|(law, _)| law).collect();
    let sky = Constellation::new(names.iter().map(|name| &**name), config, common);
    if let Some(path) = &cli.export_svg {
        let shot = headless::Shot { frames: cli.frames, rewind: cli.rewind, size: cli.size, family, depth };
        return headless::export_all_svg(sky, &machines, shot, themes, path);
    }
    force_color_output(depth != ColorDepth::Monochrome);
    let exit_signals = ExitSignals::install()?;
    let fleet = Fleet::call(&machines, sky.interval);
    let mut guard = TerminalGuard::enter()?;
    let result = runtime::run_all(guard.terminal(), &fleet, &exit_signals, sky, themes, (depth, family));
    drop(guard);
    drop(fleet);
    if let Exit::Signal(signal) = result? {
        signals::terminate(signal)?;
    }
    Ok(())
}

/// What `--lull` asks for.
fn errand(cli: &Cli) -> Result<Option<Errand>> {
    let (Some(takes_ms), Some(within_ms)) = (cli.lull, cli.within) else { return Ok(None) };
    ensure!(takes_ms <= within_ms, "--lull is longer than --within: the job cannot be done in time");
    Ok(Some(Errand { takes_ms, within_ms, whole: cli.whole }))
}

/// The job that `--lull` asks for, and what is known of the machine already.
fn lull(cli: &Cli) -> Result<Option<Lull>> {
    let Some(errand) = errand(cli)? else { return Ok(None) };
    let imagined = cli.demo || cli.replay.is_some() || cli.export_svg.is_some();
    ensure!(
        cli.command.is_empty() || !imagined,
        "with --demo, --replay or --export-svg a job is only imagined: leave out the command"
    );
    ensure!(!cli.command.is_empty() || imagined, "--lull needs a job: put -- and the command at the end");
    let mut habits = Habits::new(&errand);
    if let Some(path) = &cli.learn {
        let mut before = None;
        for shot in headless::open(path)?.0 {
            let ms = before.map_or(0, |before| shot.timestamp_ms.saturating_sub(before));
            before = Some(shot.timestamp_ms);
            habits.learn(ms, f64::from(shot.cpu.total) / 100.0);
        }
        habits.pause();
    }
    Ok(Some(Lull::new(errand, habits, (!imagined).then(|| cli.command.join(" ")))))
}

/// Samples that the demo has behind it when it begins with its past as land.
const MADE_UP: usize = 1_200;
/// The same for its hidden clocks: the slowest of them takes five minutes from beat to beat.
const LISTENED: usize = 3_000;

/// The status `--check` reports trouble with: 1 is taken, it means "broken".
const TROUBLE: u8 = 2;

fn main() -> ExitCode {
    let cli = Cli::from_line();
    if cli.warden {
        return match signals::withstand() {
            Ok(()) => {
                hold::warden(BufReader::new(std::io::stdin()), std::io::stdout());
                ExitCode::SUCCESS
            }
            Err(_) => ExitCode::FAILURE,
        };
    }
    let outcome = if let Some(path) = &cli.check {
        let judged = laws(&cli, laws::read).and_then(|laws| {
            ensure!(!laws.is_empty(), "--check needs a law: give one with --law or --laws");
            headless::check(path, laws, cli.without.as_deref().map(|name| Program::new(name.into(), None)))
        });
        judged.map(|report| {
            print!("{}", headless::plain(&report.text));
            ExitCode::from(match report {
                Report { broken: 1.., .. } => 1,
                Report { unclear: 1.., .. } => TROUBLE,
                _ => 0,
            })
        })
    } else {
        run(&cli).map(ExitCode::from)
    };
    outcome.unwrap_or_else(|e| {
        eprintln!("Error: {e:?}");
        ExitCode::from(if cli.check.is_some() { TROUBLE } else { 1 })
    })
}

/// Does what is asked for. Returns the status to end with, which is that of a job, if there is one.
fn run(cli: &Cli) -> Result<u8> {
    if cli.pipe {
        return pipe(cli).map(|()| 0);
    }

    if let Some(path) = &cli.inspect {
        print!("{}", headless::plain(&headless::inspect(path)?));
        return Ok(0);
    }

    if let Some(path) = &cli.contents {
        print!("{}", headless::plain(&headless::contents(path)?));
        return Ok(0);
    }

    if let Some(path) = &cli.atlas {
        print!("{}", headless::plain(&headless::atlas(path)?));
        return Ok(0);
    }

    if let Some(path) = &cli.hear {
        print!("{}", headless::plain(&headless::hear(path)?));
        return Ok(0);
    }

    if let Some(path) = &cli.mine {
        print!("{}", headless::plain(&headless::mine(path, &cli.law)?));
        return Ok(0);
    }

    if let (Some(path), Some(errand)) = (&cli.rehearse, errand(cli)?) {
        print!("{}", headless::plain(&rehearsal::report(path, errand)?));
        return Ok(0);
    }

    if let (Some(old), Some(new)) = (&cli.repack, &cli.record) {
        print!("{}", headless::plain(&headless::repack(old, new)?));
        return Ok(0);
    }

    if let Some(path) = &cli.excerpt {
        let laws = laws(cli, laws::read)?;
        let [law] = laws.as_slice() else { bail!("--excerpt is about one law: give it with --law") };
        print!("{}", headless::plain(&headless::excerpt(path, law, cli.record.as_deref())?));
        return Ok(0);
    }

    if let Some(text) = &cli.imagine {
        let law = laws::read(text).map_err(|e| anyhow!("{text}: {e}"))?;
        print!("{}", headless::plain(&headless::imagine(&law, cli.record.as_deref())?));
        return Ok(0);
    }

    if let Some(path) = &cli.backtest {
        print!("{}", headless::plain(&backtest::backtest(path)?));
        return Ok(0);
    }

    let themes = Theme::all();
    let theme = themes.iter().position(|t| t.name == cli.theme).unwrap_or(0);
    let depth = match cli.color {
        // A file has room for every colour, whatever this terminal can show.
        ColorMode::Auto if cli.export_svg.is_some() => ColorDepth::TrueColor,
        ColorMode::Auto => ColorDepth::detect(),
        ColorMode::None => ColorDepth::Monochrome,
        ColorMode::Truecolor => ColorDepth::TrueColor,
        ColorMode::Ansi256 => ColorDepth::Ansi256,
    };
    let var = |name| std::env::var(name).unwrap_or_default();
    // A file has room for the finest characters, whatever this terminal can draw.
    let drawn = if cli.export_svg.is_some() && cli.cells == CellMode::Auto { CellMode::Octant } else { cli.cells };
    let family = drawn.family(&var("TERM"), &var("TERM_PROGRAM"));
    let interval = Duration::from_millis(cli.interval);
    ensure!(cli.attempt.is_none() || interval <= SLOWEST, "--try needs a sample every 2 s or faster (--interval)");
    let mut config = Config {
        interval,
        history: cli.history as usize,
        zoom: cli.zoom,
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
        damage: None,
        laws: if cli.machine.is_empty() { laws(cli, laws::read)? } else { Vec::new() },
        without: cli.without.clone(),
        attempt: cli.attempt.clone(),
        released: 0,
        overlook: cli.overlook,
        beats: cli.beats,
        sea: cli.sea.map(usize::from),
        still: cli.still,
        // The demo is the same every time. Elsewhere nobody can foresee the coins: the standard library
        // keys its hash maps with numbers from the operating system.
        lull: lull(cli)?,
        coin: if cli.demo || cli.export_svg.is_some() { cli.seed } else { RandomState::new().build_hasher().finish() },
    };

    if !cli.machine.is_empty() {
        return watch_all(cli, config, &themes, (depth, family)).map(|()| 0);
    }

    let mut frames = cli.frames;
    let mut source: Box<dyn Source> = if let Some(path) = &cli.replay {
        let mut replay = ReplaySource::open(path, cli.speed).with_context(|| format!("opening {}", path.display()))?;
        config.damage = replay.damage().map(|damage| damage.to_string());
        if let Some(moment) = cli.at {
            let found = replay.go_to(moment, cli.history - 1);
            frames = found.with_context(|| format!("{} ends before that", path.display()))? as usize;
        }
        Box::new(replay)
    } else if cli.demo || cli.export_svg.is_some() {
        Box::new(SyntheticSource::new(cli.seed).with_chores())
    } else {
        config.released = hold::release_forgotten();
        Box::new(match std::env::current_exe() {
            Ok(program) => LiveSource::new().guarded_by(program),
            Err(_) => LiveSource::new(),
        })
    };

    if let Some(path) = &cli.export_svg {
        config.recording_to = None;
        let shot = headless::Shot { frames, rewind: cli.rewind, size: cli.size, family, depth };
        return headless::export_svg(source, shot, &themes[theme], &config, path).map(|()| 0);
    }

    let mut model = Model::new(source.host().clone(), source.kind(), &config);
    let behind = match (cli.overlook, cli.beats) {
        (true, _) => MADE_UP,
        (_, true) => LISTENED,
        _ => 0,
    };
    if cli.demo && cli.record.is_none() {
        // Nobody wants to wait for a past that is made up.
        headless::advance_by(behind, &mut model, &mut *source);
    }
    let real = model.lull.as_ref().is_some_and(Lull::is_real);
    // Whoever looks for lulls in a script, or in the background, has no use for a screen, and what is piped in is meant
    // for the job.
    let seen = !real || (std::io::stdout().is_terminal() && std::io::stdin().is_terminal());
    let omni = || std::env::current_exe().ok();
    let mut job =
        if real { Some(Job::new(&cli.command, seen, omni()).context("making ready for the job")?) } else { None };
    // crossterm drops colours by itself when NO_COLOR is set; `depth` has already
    // taken that into account, and an explicit --color outranks it.
    force_color_output(depth != ColorDepth::Monochrome);
    let exit_signals = if real { ExitSignals::install_politely()? } else { ExitSignals::install()? };
    let mut guard = if seen { Some(TerminalGuard::enter()?) } else { None };
    // Last of all, when nothing else can go wrong: whoever cannot begin leaves the files as they are.
    let (recorder, aside) = match &cli.record {
        Some(path) => {
            let (recorder, aside) = headless::begin_recording(path, source.host())?;
            (Some(recorder), aside)
        }
        None => (None, None),
    };
    let sampler = Sampler::spawn(source, interval, recorder);
    let mut result = match &mut guard {
        Some(guard) => {
            runtime::run(guard.terminal(), &sampler, &exit_signals, &mut model, &themes, (depth, family), job.as_mut())
        }
        None => Ok(Exit::Quit),
    };
    drop(guard);
    let mut status = 0;
    if let (Some(job), Some(lull)) = (&mut job, &mut model.lull) {
        job.uncover();
        if matches!(result, Ok(Exit::Quit)) {
            if seen && !lull.ended() {
                eprintln!("omni: {} is not done yet and goes on here; Ctrl-C ends it", lull.name);
            }
            result = attend(&sampler, &exit_signals, lull, job, model.interval);
        }
        if matches!(result, Ok(Exit::Signal(_))) {
            job.end();
            attend::farewell(&exit_signals, lull, job);
        }
        status = attend::status(lull);
    }
    drop(job);
    drop(sampler);
    if let Some(old) = aside {
        eprintln!("omni: the recording that was there before is now {}", old.display());
    }
    if let Exit::Signal(signal) = result? {
        signals::terminate(signal)?;
    }
    Ok(status)
}
