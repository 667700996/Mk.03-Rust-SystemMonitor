//! End-to-end frame cost: reducer + full view of a busy demo machine.
#![allow(missing_docs)]

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use omni_collect::{Machine, Source, SyntheticSource};
use omni_core::Law;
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

fn frame(c: &mut Criterion) {
    let mut source = SyntheticSource::new(42);
    let mut model = Model::new(source.host().clone(), source.kind(), &Config::default());
    for _ in 0..600 {
        model.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
    }
    let theme = Theme::nebula();
    let mut g = c.benchmark_group("frame");
    for (w, h) in [(120u16, 36u16), (200, 60)] {
        g.bench_function(format!("view_{w}x{h}"), |b| {
            let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
            let mut state = ViewState::default();
            b.iter(|| {
                terminal.draw(|f| view(f, black_box(&model), &theme, ColorDepth::TrueColor, &mut state)).unwrap();
            });
        });
    }
    // Four hours, of which an hour and a half are in view.
    let mut long = SyntheticSource::new(42);
    let mut deep = Model::new(long.host().clone(), long.kind(), &Config { zoom: 5, ..Config::default() });
    for _ in 0..14_400 {
        deep.update(Msg::Sample { snapshot: Box::new(long.sample().unwrap()), recording: None });
    }
    g.bench_function("view_120x36_zoomed_out", |b| {
        let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
        let mut state = ViewState::default();
        b.iter(|| {
            terminal.draw(|f| view(f, black_box(&deep), &theme, ColorDepth::TrueColor, &mut state)).unwrap();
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
    for (w, h) in [(120u16, 36u16), (200, 60)] {
        g.bench_function(format!("view_{w}x{h}_atlas"), |b| {
            let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
            let mut state = ViewState::default();
            b.iter(|| {
                terminal.draw(|f| view(f, black_box(&model), &theme, ColorDepth::TrueColor, &mut state)).unwrap();
            });
        });
    }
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
    g.bench_function("view_120x36_without", |b| {
        let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
        let mut state = ViewState::default();
        b.iter(|| {
            terminal.draw(|f| view(f, black_box(&model), &theme, ColorDepth::TrueColor, &mut state)).unwrap();
        });
    });
    // A job that waits for lulls, in the middle of its time: the screen, and a sample with a decision.
    let errand = Errand { takes_ms: 480_000, within_ms: 1_500_000, whole: false };
    let lull = Some(Lull::new(errand, Habits::new(&errand), None));
    let mut source = SyntheticSource::new(42);
    let mut model = Model::new(source.host().clone(), source.kind(), &Config { lull, ..Config::default() });
    for _ in 0..600 {
        model.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
    }
    for (w, h) in [(120u16, 36u16), (200, 60)] {
        g.bench_function(format!("view_{w}x{h}_lull"), |b| {
            let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
            let mut state = ViewState::default();
            b.iter(|| {
                terminal.draw(|f| view(f, black_box(&model), &theme, ColorDepth::TrueColor, &mut state)).unwrap();
            });
        });
    }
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
                terminal.draw(|f| view_all(f, black_box(&sky), &theme, ColorDepth::TrueColor, &mut state)).unwrap();
            });
        });
        g.bench_function(name.replace("view", "round"), |b| b.iter(|| story.advance(&mut sky)));
    }
    g.finish();
}

criterion_group!(benches, frame);
criterion_main!(benches);
