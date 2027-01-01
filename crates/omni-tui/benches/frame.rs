//! End-to-end frame cost: reducer + full view of a busy demo machine.
#![allow(missing_docs)]

use criterion::measurement::WallTime;
use criterion::{BenchmarkGroup, Criterion, black_box, criterion_group, criterion_main};
use omni_collect::{Machine, Source, SyntheticSource};
use omni_core::Law;
use omni_lumen::cells::Family;
use omni_tui::app::constellation::Constellation;
use omni_tui::app::lull::{Errand, Habits, Lull};
use omni_tui::app::without::{Program, Without};
use omni_tui::app::{Config, Model, Msg};
use omni_tui::headless::Story;
use omni_tui::ui::theme::{ColorDepth, Theme};
use omni_tui::ui::{ViewState, view, view_all};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::KeyCode;

type Group<'a> = BenchmarkGroup<'a, WallTime>;

/// A usual terminal, and a large one.
const SIZES: [(u16, u16); 2] = [(120, 36), (200, 60)];

/// Times how long a picture of `model` takes, on a terminal of this size that already shows one.
fn draw(g: &mut Group<'_>, name: &str, model: &Model, (w, h): (u16, u16)) {
    let theme = Theme::nebula();
    g.bench_function(name.replace("view", &format!("view_{w}x{h}")), |b| {
        let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
        let mut state = ViewState::with(Family::Octant);
        b.iter(|| {
            terminal.draw(|f| view(f, black_box(model), &theme, ColorDepth::TrueColor, &mut state)).unwrap();
        });
    });
}

fn frame(c: &mut Criterion) {
    let mut source = SyntheticSource::new(42);
    let mut model = Model::new(source.host().clone(), source.kind(), &Config::default());
    for _ in 0..600 {
        model.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
    }
    let mut g = c.benchmark_group("frame");
    SIZES.into_iter().for_each(|size| draw(&mut g, "view", &model, size));
    // Four hours, of which an hour and a half are in view.
    let mut long = SyntheticSource::new(42);
    let mut deep = Model::new(long.host().clone(), long.kind(), &Config { zoom: 5, ..Config::default() });
    for _ in 0..14_400 {
        deep.update(Msg::Sample { snapshot: Box::new(long.sample().unwrap()), recording: None });
    }
    draw(&mut g, "view_zoomed_out", &deep, SIZES[0]);
    // The same past as land: every picture is traced anew, as when the eye moves.
    deep.update(Msg::Key(KeyCode::Char('o').into()));
    SIZES.into_iter().for_each(|size| draw(&mut g, "view_overlook", &deep, size));
    // And with the sea at a law, so that most of it is seen through water.
    deep.laws.add(Law::parse("cpu < 50").unwrap(), &deep.history);
    deep.update(Msg::Key(KeyCode::Char('s').into()));
    deep.update(Msg::Frame(9.0));
    SIZES.into_iter().for_each(|size| draw(&mut g, "view_overlook_sea", &deep, size));
    // The hidden clocks of an hour: the picture of them, and to listen to all signs of life anew.
    let mut hour = SyntheticSource::new(42).with_chores();
    let mut clocks = Model::new(hour.host().clone(), hour.kind(), &Config { history: 3_600, ..Config::default() });
    for _ in 0..3_600 {
        clocks.update(Msg::Sample { snapshot: Box::new(hour.sample().unwrap()), recording: None });
    }
    clocks.update(Msg::Key(KeyCode::Char('b').into()));
    SIZES.into_iter().for_each(|size| draw(&mut g, "view_clocks", &clocks, size));
    g.bench_function("listen_3600_samples", |b| {
        b.iter(|| {
            clocks.update(Msg::Key(KeyCode::Char('b').into()));
            clocks.update(Msg::Key(KeyCode::Char('b').into()));
        });
    });
    g.bench_function("update_sample", |b| {
        b.iter_batched(
            || source.sample().unwrap(),
            |s| model.update(Msg::Sample { snapshot: Box::new(s), recording: None }),
            criterion::BatchSize::SmallInput,
        );
    });
    // The map of the programs, during a build.
    g.bench_function("survey_600_samples", |b| b.iter(|| model.unfold()));
    model.update(Msg::Seek(638));
    SIZES.into_iter().for_each(|size| draw(&mut g, "view_atlas", &model, size));
    model.update(Msg::Key(KeyCode::Esc.into()));
    model.update(Msg::Key(KeyCode::Esc.into()));
    // Four builds, thought away, and four laws judged again.
    let laws = ["cpu < 80", "temp < 60", "mem < 60", "cpu > 80 -> cpu < 50 within 25s"].map(|l| Law::parse(l).unwrap());
    laws.into_iter().for_each(|law| model.laws.add(law, &model.history));
    let program = || Program::new("rustc".into(), None);
    g.bench_function("without_600_samples", |b| {
        b.iter(|| Without::new(program(), black_box(&model.history), model.laws.list()));
    });
    model.without = Some(Without::new(program(), &model.history, model.laws.list()));
    draw(&mut g, "view_without", &model, SIZES[0]);
    // A job that waits for lulls, in the middle of its time: the screen, and a sample with a decision.
    let errand = Errand { takes_ms: 480_000, within_ms: 1_500_000, whole: false };
    let lull = Some(Lull::new(errand, Habits::new(&errand), None));
    let mut source = SyntheticSource::new(42);
    let mut model = Model::new(source.host().clone(), source.kind(), &Config { lull, ..Config::default() });
    for _ in 0..600 {
        model.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
    }
    SIZES.into_iter().for_each(|size| draw(&mut g, "view_lull", &model, size));
    // Sixteen machines, a line each, and four with charts.
    for (name, count, size) in
        [("view_120x36_of_16_machines", 16, (120, 36)), ("view_160x48_of_4_machines", 4, (160, 48))]
    {
        let machines: Vec<Machine> =
            (0..count).map(|i| format!("m{i}=demo:{i}+{}", i * 7 % 75).parse().unwrap()).collect();
        let config = Config::default();
        let mut sky = Constellation::new(machines.iter().map(|m| m.name.as_str()), config, Vec::new());
        let mut story = Story::of(&machines).unwrap();
        (0..600).for_each(|_| story.advance(&mut sky));
        g.bench_function(name, |b| {
            let mut terminal = Terminal::new(TestBackend::new(size.0, size.1)).unwrap();
            let mut state = ViewState::default();
            b.iter(|| {
                terminal
                    .draw(|f| view_all(f, black_box(&sky), &Theme::nebula(), ColorDepth::TrueColor, &mut state))
                    .unwrap();
            });
        });
        g.bench_function(name.replace("view", "round"), |b| b.iter(|| story.advance(&mut sky)));
    }
    g.finish();
}

criterion_group!(benches, frame);
criterion_main!(benches);
