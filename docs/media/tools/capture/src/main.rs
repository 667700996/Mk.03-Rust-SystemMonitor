//! Regenerates the README's screenshots, demo frames and measurements from the real code.
//!
//! Every image comes from `omni_tui::ui::view` drawing a real `Model` fed by the deterministic
//! `SyntheticSource`, exactly as `omni --demo --export-svg` does. This tool only adds what the CLI
//! cannot express: key presses before the shot (search, help), the 256-colour fallback, and frame
//! sequences for the animated demo.
//!
//! ```text
//! cargo run --release -- shot   <out.svg> <scene> [theme] [COLSxROWS]
//! cargo run --release -- frames <out-dir> [COLSxROWS]
//! cargo run --release -- measure <recording.omni>
//! cargo run --release -- series <out.json> [samples]
//! cargo run --release -- events <recording.omni>
//! cargo run --release -- p2lag [samples]
//! cargo run --release -- bands <recording.omni | cpu.csv> <out-prefix>
//! cargo run --release -- runs <out-dir>
//! ```

use omni_collect::recording::{Encoder, RecordingReader};
use omni_collect::{Snapshot, Source, SourceKind, SyntheticSource};
use omni_core::Forecaster;
use omni_core::forecast::HORIZON;
use omni_lumen::cells::Family;
use omni_tui::app::{Config, Model, Msg};
use omni_tui::ui::theme::{ColorDepth, Theme};
use omni_tui::ui::{self, ViewState, svg};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent};
use ratatui::style::Color;
use std::fmt::Write as _;
use std::path::Path;

const SEED: u64 = 42;

struct Session {
    source: SyntheticSource,
    model: Model,
    themes: Vec<Theme>,
}

impl Session {
    fn new(theme: usize, tree: bool) -> Self {
        let source = SyntheticSource::new(SEED).with_chores();
        let themes = Theme::all();
        let config = Config { theme, theme_count: themes.len(), tree, ..Config::default() };
        let model = Model::new(source.host().clone(), SourceKind::Synthetic, &config);
        Self { source, model, themes }
    }

    fn sample(&mut self, n: usize) {
        for _ in 0..n {
            let snapshot = self.source.sample().expect("the synthetic source never ends");
            self.model.update(Msg::Sample { snapshot: Box::new(snapshot), recording: None });
        }
    }

    fn key(&mut self, code: KeyCode) {
        self.model.update(Msg::Key(KeyEvent::from(code)));
    }

    fn type_str(&mut self, s: &str) {
        for c in s.chars() {
            self.key(KeyCode::Char(c));
        }
    }

    fn render(&self, (w, h): (u16, u16), depth: ColorDepth) -> String {
        let theme = &self.themes[self.model.theme % self.themes.len()];
        let mut terminal = Terminal::new(TestBackend::new(w, h)).expect("test backend");
        let mut state = ViewState::with(Family::Octant);
        terminal.draw(|f| ui::view(f, &self.model, theme, depth, &mut state)).expect("draw");
        let mut buf = terminal.backend().buffer().clone();
        if depth == ColorDepth::Ansi256 {
            // `to_svg` only understands RGB; show the indexed colours the terminal would display.
            for cell in &mut buf.content {
                cell.fg = indexed_to_rgb(cell.fg);
                cell.bg = indexed_to_rgb(cell.bg);
            }
        }
        svg::to_svg(&buf, theme, &format!("omni — {}", self.model.host.hostname))
    }
}

/// The xterm-256 palette entries `to_ansi256` can produce (the 6×6×6 cube and the grey ramp).
fn indexed_to_rgb(c: Color) -> Color {
    const LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];
    match c {
        Color::Indexed(i @ 16..=231) => {
            let i = i - 16;
            Color::Rgb(LEVELS[usize::from(i / 36)], LEVELS[usize::from(i / 6 % 6)], LEVELS[usize::from(i % 6)])
        }
        Color::Indexed(i @ 232..=255) => {
            let v = 8 + 10 * (i - 232);
            Color::Rgb(v, v, v)
        }
        other => other,
    }
}

fn parse_size(s: Option<&String>, default: (u16, u16)) -> (u16, u16) {
    s.and_then(|s| s.split_once('x')).map_or(default, |(w, h)| (w.parse().unwrap(), h.parse().unwrap()))
}

fn theme_index(name: Option<&String>) -> usize {
    let names = Theme::names();
    name.map_or(0, |n| names.iter().position(|t| t == n).expect("unknown theme"))
}

fn shot(out: &Path, scene: &str, theme: usize, size: (u16, u16)) {
    let mut s = Session::new(theme, false);
    // 192 samples: the newest falls inside the third synthetic build storm, as in the CLI shots. Land needs a longer past.
    s.sample(match scene {
        "land" | "aslant" => 2_400,
        "atlas" => 638,
        _ => 192,
    });
    let depth = match scene {
        // The busiest process, then a fuzzy query that matches several names.
        "search" => {
            s.key(KeyCode::Char('/'));
            s.type_str("rust");
            ColorDepth::TrueColor
        }
        "help" => {
            s.key(KeyCode::Char('?'));
            ColorDepth::TrueColor
        }
        // The past as land, in rows as long as its rhythm, and in rows eight samples longer.
        "land" | "aslant" => {
            s.key(KeyCode::Char('o'));
            (0..if scene == "land" { 0 } else { 8 }).for_each(|_| s.key(KeyCode::Char('.')));
            ColorDepth::TrueColor
        }
        // The map of the programs during a build.
        "atlas" => {
            s.key(KeyCode::Char('a'));
            ColorDepth::TrueColor
        }
        "ansi256" => ColorDepth::Ansi256,
        "main" => ColorDepth::TrueColor,
        other => panic!("unknown scene {other}"),
    };
    std::fs::write(out, s.render(size, depth)).expect("write svg");
    eprintln!("wrote {} ({scene}, {}×{})", out.display(), size.0, size.1);
}

/// The animated demo: the past as land, the hidden clocks, a law as its sea, past now, the forecast coming true, its check, search, laws, tree.
fn frames(dir: &Path, size: (u16, u16)) {
    std::fs::create_dir_all(dir).expect("create dir");
    let mut s = Session::new(0, false);
    // Between two compile storms, 38 samples before the next one. By now the forecast has seen fifteen.
    s.sample(1192);
    let mut n = 0usize;
    // A hold of one is 0.4 s.
    let mut snap = |s: &Session, hold: f64, list: &mut String| {
        let file = format!("{n:03}.svg");
        std::fs::write(dir.join(&file), s.render(size, ColorDepth::TrueColor)).expect("write frame");
        let _ = writeln!(list, "{file} {hold}");
        n += 1;
    };
    let mut list = String::new();
    // Lets what was sent on its way arrive, in so many pictures, and rests there.
    let mut arrive = |s: &mut Session, pictures: usize, rest: f64, list: &mut String| {
        for _ in 0..pictures {
            s.model.update(Msg::Frame(0.08));
            snap(s, 0.2, list);
        }
        s.model.update(Msg::Frame(9.0));
        snap(s, rest, list);
    };
    // 1. The past as land; the eye goes round it, and back.
    s.key(KeyCode::Char('o'));
    arrive(&mut s, 0, 4.0, &mut list);
    for (key, times, pictures, rest) in [('>', 5, 9, 2.0), ('<', 5, 8, 0.2)] {
        for _ in 0..times {
            s.key(KeyCode::Char(key));
        }
        arrive(&mut s, pictures, rest, &mut list);
    }
    // 2. The hidden clocks, two samples at a time into the next minute, and back.
    s.type_str("ob");
    arrive(&mut s, 0, 4.0, &mut list);
    for i in 0..30 {
        (0..2).for_each(|_| s.key(KeyCode::Right));
        arrive(&mut s, 0, if i == 29 { 2.5 } else { 0.3 }, &mut list);
    }
    s.type_str(" bo");
    // 3. Memory at another hour. A law is written, and with every key the sea follows it.
    s.type_str("mTT");
    arrive(&mut s, 0, 3.0, &mut list);
    s.type_str(":mem <");
    arrive(&mut s, 0, 1.0, &mut list);
    for (key, rest) in [(" 4", 0.8), ("7", 7.0)] {
        s.type_str(key);
        arrive(&mut s, 9, rest, &mut list);
    }
    s.key(KeyCode::Esc);
    s.type_str("TTc");
    arrive(&mut s, 7, 2.0, &mut list);
    // 4. Past now, a few samples at a time: first on land that is not solid yet, then on the charts, into the storm
    // that has not happened.
    for (steps, hold) in [(1, 2.0), (6, 0.8), (6, 0.8), (6, 0.8), (6, 4.0), (0, 2.0), (6, 1.0), (6, 1.0), (5, 7.0)] {
        if steps == 0 {
            s.key(KeyCode::Char('o'));
        }
        for _ in 0..steps {
            s.key(KeyCode::Right);
        }
        arrive(&mut s, 0, hold, &mut list);
    }
    // 5. Back to live, and it comes.
    s.key(KeyCode::Char(' '));
    snap(&s, 1.0, &mut list);
    for _ in 0..15 {
        s.sample(4);
        snap(&s, 1.0, &mut list);
    }
    // 6. Back to the moment it was forecast: what was said, over what happened.
    for _ in 0..6 {
        for _ in 0..10 {
            s.key(KeyCode::Left);
        }
        snap(&s, 1.0, &mut list);
    }
    snap(&s, 6.0, &mut list);
    // 7. Fuzzy search, back at live.
    s.key(KeyCode::Char(' '));
    s.key(KeyCode::Char('/'));
    for c in "rust".chars() {
        s.key(KeyCode::Char(c));
        snap(&s, 1.0, &mut list);
    }
    s.key(KeyCode::Esc);
    // 8. Two laws, tried on the past while they are written; then back to where one was broken.
    let laws = [["cpu > 80", " -> cpu < 50", " within 25s"].as_slice(), &["temp < 80", " for 5s"]];
    for law in laws {
        s.key(KeyCode::Char(':'));
        for (i, part) in law.iter().enumerate() {
            s.type_str(part);
            snap(&s, if i + 1 == law.len() { 4.0 } else { 1.0 }, &mut list);
        }
        s.key(KeyCode::Enter);
    }
    snap(&s, 3.0, &mut list);
    s.key(KeyCode::Char('2'));
    snap(&s, 5.0, &mut list);
    s.key(KeyCode::Char(' '));
    // 9. Process tree.
    s.key(KeyCode::Char('t'));
    s.sample(1);
    snap(&s, 3.0, &mut list);
    std::fs::write(dir.join("frames.txt"), list).expect("write list");
    eprintln!("wrote {n} frames to {}", dir.display());
}

/// Bytes each part of a frame costs, measured by encoding the stream with that part removed.
fn measure(path: &Path) {
    let bytes = std::fs::read(path).expect("read recording");
    let total_file = bytes.len();
    let mut reader = RecordingReader::new(bytes).expect("a valid recording");
    let frames: Vec<Snapshot> = reader.by_ref().collect();
    let tail = reader.tail();
    let stream = |f: &dyn Fn(&Snapshot) -> Snapshot| -> Vec<usize> {
        let mut enc = Encoder::new();
        frames
            .iter()
            .map(|s| {
                let mut out = Vec::new();
                enc.encode(&f(s), &mut out);
                out.len()
            })
            .collect()
    };
    let full = stream(&|s| s.clone());
    let no_procs = stream(&|s| Snapshot { processes: Vec::new(), ..s.clone() });
    let no_cores = stream(&|s| {
        let mut s = s.clone();
        s.cpu.per_core.clear();
        s
    });
    let no_dev = stream(&|s| Snapshot { disks: Vec::new(), sensors: Vec::new(), ..s.clone() });
    let context_free: Vec<usize> = frames
        .iter()
        .map(|s| {
            let mut out = Vec::new();
            Encoder::new().encode(s, &mut out);
            out.len()
        })
        .collect();
    let framing = |len: usize| omni_core::codec::uvarint_len(len as u64) + 4;
    let steady = 1..frames.len();
    let n = steady.len() as f64;
    let mean = |v: &[usize]| v[steady.clone()].iter().sum::<usize>() as f64 / n;
    let framed: Vec<usize> = full.iter().map(|&l| l + framing(l)).collect();
    let cf_framed: Vec<usize> = context_free.iter().map(|&l| l + framing(l)).collect();
    let procs = mean(&full) - mean(&no_procs);
    let cores = mean(&full) - mean(&no_cores);
    let dev = mean(&full) - mean(&no_dev);
    let scalars = mean(&full) - procs - cores - dev;
    let first = &frames[0];
    println!("file              {total_file} bytes, {} frames, tail {tail:?}", frames.len());
    println!("first frame       {} processes · {} cores", first.processes.len(), first.cpu.per_core.len());
    println!("processes (max)   {}", frames.iter().map(|s| s.processes.len()).max().unwrap_or(0));
    println!(
        "processes (mean)  {:.1}",
        frames.iter().map(|s| s.processes.len()).sum::<usize>() as f64 / frames.len() as f64
    );
    println!("processes (min)   {}", frames.iter().map(|s| s.processes.len()).min().unwrap_or(0));
    println!("steady frames     {} (frame 0 excluded)", steady.len());
    println!("frame, framed     {:.1} B", mean(&framed));
    println!("  processes       {procs:.1} B");
    println!("  per-core cpu    {cores:.1} B");
    println!("  disks+sensors   {dev:.1} B");
    println!("  scalars         {scalars:.1} B");
    println!("  framing         {:.1} B", mean(&framed) - mean(&full));
    println!("context-free      {:.1} B  ({:.2}x the delta frame)", mean(&cf_framed), mean(&cf_framed) / mean(&framed));
    println!("first frame       {} B framed", framed[0]);
    let collect: Vec<f64> = frames.iter().map(|s| f64::from(s.collect_us) / 1000.0).collect();
    let mut sorted = collect.clone();
    sorted.sort_by(f64::total_cmp);
    println!(
        "collect_us        mean {:.1} ms · p50 {:.1} ms · max {:.1} ms",
        collect.iter().sum::<f64>() / collect.len() as f64,
        sorted[sorted.len() / 2],
        sorted[sorted.len() - 1]
    );
}

/// CPU history of the demo machine and the samples the real detector flagged, for the artwork.
fn series(out: &Path, samples: usize) {
    let mut s = Session::new(0, false);
    let mut total = Vec::new();
    let mut cores: Vec<Vec<f32>> = Vec::new();
    for _ in 0..samples {
        s.sample(1);
        let latest = s.model.history.latest().expect("just pushed");
        total.push(latest.cpu.total);
        cores.resize(latest.cpu.per_core.len(), Vec::new());
        for (c, v) in cores.iter_mut().zip(&latest.cpu.per_core) {
            c.push(*v);
        }
    }
    let list = |v: &[f32]| v.iter().map(|x| format!("{x:.2}")).collect::<Vec<_>>().join(",");
    let cores = cores.iter().map(|c| format!("[{}]", list(c))).collect::<Vec<_>>().join(",");
    let marks = s.model.events.cpu_marks().iter().map(u64::to_string).collect::<Vec<_>>().join(",");
    std::fs::write(
        out,
        format!("{{\"seed\":{SEED},\"total\":[{}],\"cores\":[{cores}],\"cpu_marks\":[{marks}]}}\n", list(&total)),
    )
    .expect("write json");
}

/// P² p95 against the exact (nearest-rank) p95 over the demo machine's total CPU, sample by sample:
/// the data of the README's "P² lag after a sudden jump" chart and its error bound.
fn p2lag(samples: usize) {
    let mut s = Session::new(0, false);
    let mut q = omni_core::quantile::P2Quantile::new(0.95);
    let mut seen: Vec<f64> = Vec::new();
    let (mut max_err, mut sum_err, mut n_err) = (0.0f64, 0.0f64, 0usize);
    for i in 0..samples {
        s.sample(1);
        let x = f64::from(s.model.history.latest().expect("just pushed").cpu.total);
        q.push(x);
        seen.push(x);
        let mut sorted = seen.clone();
        sorted.sort_by(f64::total_cmp);
        let exact = sorted[((0.95 * sorted.len() as f64).ceil() as usize).max(1) - 1];
        let est = q.estimate().unwrap_or(f64::NAN);
        if i >= 40 {
            let e = (est - exact).abs();
            max_err = max_err.max(e);
            sum_err += e;
            n_err += 1;
        }
        println!("{i} {est:.3} {exact:.3}");
    }
    println!("# samples 40..{samples}: max |P2 - exact| = {max_err:.3}, mean = {:.3}", sum_err / n_err as f64);
}

/// Feeds a recording through omni's own event journal and counts the anomalies by kind.
/// This is how the README's detector figures (surges, runaway cores, downloads, 90 % onsets)
/// are reproduced: `cargo run --release -- events hour.omni`.
fn events(path: &Path) {
    let bytes = std::fs::read(path).expect("read recording");
    let mut reader = RecordingReader::new(bytes).expect("open recording");
    let mut log = omni_tui::app::events::EventLog::new();
    // A second copy of the journal's CPU detector (events.rs), only to read each surge's exact z.
    let mut cpu = omni_core::anomaly::SpikeDetector::new(45, 3.5).with_noise_floor(4.0).with_refractory(20);
    let mut zs: Vec<(u64, f64)> = Vec::new();
    let (mut n, mut above, mut onsets) = (0u64, false, Vec::new());
    while let Some(s) = reader.next_frame() {
        let over = s.cpu.total > 90.0;
        if over && !above {
            onsets.push(n);
        }
        above = over;
        if let Some(a) = cpu.observe(f64::from(s.cpu.total)) {
            zs.push((n, a.z));
        }
        log.observe(n, &s);
        n += 1;
    }
    let (mut surges, mut cores, mut multi, mut downloads, mut other) = (Vec::new(), 0, 0, 0, 0);
    let kept = log.events().len();
    if kept >= 256 {
        eprintln!("warning: the journal is full (it keeps the last 256 events), so the event counts may be short");
    }
    for e in log.events().iter() {
        if e.title.starts_with("CPU surge") {
            surges.push(e.seq);
        } else if e.title.starts_with("Core") {
            cores += 1;
        } else if e.title.contains("cores spiked") {
            multi += 1;
        } else if e.title.starts_with("Download") {
            downloads += 1;
        } else {
            other += 1;
        }
    }
    let on_onset = surges.iter().filter(|s| onsets.contains(s)).count();
    println!(
        "{n} frames, {} events: {} CPU surges ({on_onset} on the first sample above 90 %), {cores} runaway cores, {multi} multi-core spikes, {downloads} download bursts, {other} other",
        kept,
        surges.len()
    );
    println!("{} onsets above 90 % total CPU (a plain 90 % alarm)", onsets.len());
    let z: Vec<f64> = zs.iter().filter(|(seq, _)| surges.contains(seq)).map(|&(_, z)| z).collect();
    assert_eq!(z.len(), surges.len(), "the detector copy has drifted from events.rs");
    if let (Some(lo), Some(hi)) = (z.iter().copied().reduce(f64::min), z.iter().copied().reduce(f64::max)) {
        println!("CPU surge z from {lo:.2} to {hi:.2}");
    }
}

/// Writes `PREFIX.csv` (CPU in hundredths of a percent, a line per sample) and `PREFIX.bands.csv` (every
/// forecast issued on it: sample, samples ahead, five edges), the input of `forecast_rivals.py`.
fn bands(input: &Path, prefix: &str) {
    let bytes = std::fs::read(input).expect("read input");
    let cpu: Vec<u16> = if input.extension().is_some_and(|e| e == "csv") {
        let text = String::from_utf8(bytes).expect("a text file");
        text.lines().map(|l| l.trim().parse().expect("a whole number per line")).collect()
    } else {
        let mut reader = RecordingReader::new(bytes).expect("open recording");
        let percent = std::iter::from_fn(|| reader.next_frame()).map(|s| f64::from(s.cpu.total).clamp(0.0, 100.0));
        percent.map(|p| (p * 100.0).round() as u16).collect()
    };
    let (mut series, mut issued) = (String::new(), String::new());
    let mut forecaster = Forecaster::new(600);
    for (t, &x) in cpu.iter().enumerate() {
        writeln!(series, "{x}").unwrap();
        forecaster.push(x);
        let Some(fan) = forecaster.fan() else { continue };
        for h in 1..=HORIZON {
            let b = fan.at(h).expect("within the horizon");
            writeln!(issued, "{t},{h},{},{},{},{},{}", b.outer.0, b.inner.0, b.median, b.inner.1, b.outer.1).unwrap();
        }
    }
    std::fs::write(format!("{prefix}.csv"), series).expect("write the series");
    std::fs::write(format!("{prefix}.bands.csv"), issued).expect("write the bands");
    println!("{} samples", cpu.len());
}

/// Writes two recordings of the same demo job, `before.omni` and `after.omni`, for `--against`. In the
/// second the noise is another seed's, the time between builds is up to ten samples shorter, and every
/// build takes a third longer: each third sample of it is there twice.
fn runs(dir: &Path) {
    std::fs::create_dir_all(dir).expect("create dir");
    let record = |seed: u64| -> Vec<Snapshot> {
        let mut source = SyntheticSource::new(seed);
        (0..450).map(|_| source.sample().expect("the synthetic source never ends")).collect()
    };
    let host = SyntheticSource::new(SEED).host().clone();
    let before = record(SEED);
    let mut rng = omni_core::Pcg32::new(SEED, 1);
    let mut after: Vec<Snapshot> = Vec::new();
    for cycle in record(SEED + 1).chunks(75) {
        let skipped = rng.below(11) as usize;
        let building = |s: &Snapshot| s.processes.iter().any(|p| &*p.name == "rustc");
        for (i, s) in cycle.iter().enumerate().skip(skipped) {
            after.extend(std::iter::repeat_n(s.clone(), if building(s) && i % 3 == 0 { 2 } else { 1 }));
        }
    }
    for (s, i) in after.iter_mut().zip(0..) {
        s.timestamp_ms = before[0].timestamp_ms + 3_600_000 + i * 1_000;
    }
    for (name, frames) in [("before.omni", before), ("after.omni", after)] {
        std::fs::write(dir.join(name), omni_collect::recording::encode_all(&host, &frames)).expect("write");
        eprintln!("wrote {name}, {} samples", frames.len());
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("shot") => {
            shot(Path::new(&args[1]), &args[2], theme_index(args.get(3)), parse_size(args.get(4), (164, 50)))
        }
        Some("frames") => frames(Path::new(&args[1]), parse_size(args.get(2), (150, 45))),
        Some("measure") => measure(Path::new(&args[1])),
        Some("series") => series(Path::new(&args[1]), args.get(2).map_or(240, |s| s.parse().unwrap())),
        Some("events") => events(Path::new(&args[1])),
        Some("p2lag") => p2lag(args.get(1).map_or(240, |s| s.parse().unwrap())),
        Some("bands") => bands(Path::new(&args[1]), &args[2]),
        Some("runs") => runs(Path::new(&args[1])),
        _ => eprintln!(
            "usage: shot <out.svg> <main|search|help|ansi256> [theme] [COLSxROWS] | frames <dir> [size] | measure <file.omni> | series <out.json> [n] | events <file.omni> | p2lag [n] | bands <file.omni|cpu.csv> <out-prefix> | runs <dir>"
        ),
    }
}
