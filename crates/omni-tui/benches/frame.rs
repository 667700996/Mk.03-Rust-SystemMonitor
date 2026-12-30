//! End-to-end frame cost: reducer + full view of a busy demo machine.
#![allow(missing_docs)]

use criterion::{Criterion, black_box, criterion_group, criterion_main};
use omni_collect::{Source, SyntheticSource};
use omni_tui::app::{Config, Model, Msg};
use omni_tui::ui::theme::{ColorDepth, Theme};
use omni_tui::ui::{ViewState, view};
use ratatui::Terminal;
use ratatui::backend::TestBackend;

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
    g.finish();
}

criterion_group!(benches, frame);
criterion_main!(benches);
