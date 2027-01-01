use super::charts::window_ms;
use super::experiment::draw_pauses;
use super::*;
use crate::app::LawPrompt;
use crate::app::chapters::Book;
use crate::app::laws::Standing;
use crate::app::lull::{Errand, Habits, Lull, News};
use crate::app::overlook::{Overlook, Reading};
use crate::app::reference::Reference;
use crate::app::reference::tests::two_runs;
use crate::app::without::{Program, Without};
use crate::app::{Config, KillTarget};
use omni_collect::{HostInfo, ProcessKey, Snapshot, Source, SyntheticSource};
use omni_lumen::light::{Light, from_srgb, oklab};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use ratatui::style::Color;

fn demo_model(frames: usize) -> Model {
    model_of(SyntheticSource::new(42), frames)
}

fn model_of(mut source: SyntheticSource, frames: usize) -> Model {
    let mut model = Model::new(source.host().clone(), source.kind(), &Config { theme_count: 4, ..Config::default() });
    for _ in 0..frames {
        model.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
    }
    model
}

fn render(model: &Model, w: u16, h: u16, state: &mut ViewState) -> String {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| view(f, model, &Theme::nebula(), ColorDepth::TrueColor, state)).unwrap();
    terminal.backend().to_string()
}

/// The demo, `frames` samples into an experiment with its poller.
fn experimented(frames: usize) -> Model {
    let mut source = SyntheticSource::new(42);
    let config = Config { theme_count: 4, attempt: Some("python3".into()), coin: 42, ..Config::default() };
    let mut model = Model::new(source.host().clone(), source.kind(), &config);
    for _ in 0..frames {
        assert!(crate::headless::advance(&mut model, &mut source));
    }
    model
}

#[test]
fn the_border_under_the_chart_swells_where_something_was_new() {
    let mut source = SyntheticSource::new(42);
    let mut model = Model::new(source.host().clone(), source.kind(), &Config { theme_count: 4, ..Config::default() });
    for i in 0..400 {
        let mut s = source.sample().unwrap();
        if i == 380 {
            let one = s.processes[0].clone();
            s.processes.extend((0..30).map(|n| omni_collect::ProcessSample {
                pid: 4_000_000 + n,
                name: "locust".into(),
                cpu: 0.0,
                memory: u64::from(n) * 7_777_777,
                ..one.clone()
            }));
        }
        model.update(Msg::Sample { snapshot: Box::new(s), recording: None });
    }
    for (w, h) in [(164, 50), (120, 34), (80, 24), (60, 16)] {
        let mut state = ViewState::default();
        let screen = render(&model, w, h, &mut state);
        let (chart, ax) = state.hit.charts[0];
        let border = screen.lines().find(|l| l.trim_start_matches('"').starts_with('╰')).unwrap();
        let border: Vec<char> = border.trim_start_matches('"').chars().collect();
        let x = usize::from(chart.x) + ax.px_of(380, usize::from(chart.width) * 2).unwrap() / 2;
        assert_eq!(border[x], '█', "{w}×{h}\n{screen}");
        let lit = border[..usize::from(chart.right())].iter().filter(|c| "━█".contains(**c)).count();
        assert!(lit <= usize::from(chart.width) / 4, "most of it is quiet\n{screen}");
    }
    let screen = render(&model, 164, 50, &mut ViewState::default());
    assert!(screen.contains("Something new") && screen.contains("Something new  locust"), "{screen}");
    assert!(!screen.contains("top 1%"), "a figure for the present would only flicker\n{screen}");
    model.update(Msg::Seek(380));
    let screen = render(&model, 164, 50, &mut ViewState::default());
    let figures = screen.lines().find(|l| l.contains("surprise ") && !l.contains('╰')).unwrap();
    assert!(figures.contains("bits, top 1%, locust"), "{figures}");
    // Zoomed out it is still the one that stands out.
    model.update(Msg::Key(KeyCode::Esc.into()));
    (0..2).for_each(|_| drop(model.update(Msg::Key(KeyCode::Char('z').into()))));
    let mut state = ViewState::default();
    let screen = render(&model, 120, 34, &mut state);
    let (chart, ax) = state.hit.charts[0];
    let border = screen.lines().find(|l| l.trim_start_matches('"').starts_with('╰')).unwrap();
    let x = usize::from(chart.x) + ax.px_of(380, usize::from(chart.width) * 2).unwrap() / 2;
    assert_eq!(border.trim_start_matches('"').chars().nth(x), Some('█'), "{screen}");
}

#[test]
fn zoomed_out_the_border_still_has_quiet_parts() {
    let mut source = SyntheticSource::new(42);
    let config = Config { zoom: 5, ..Config::default() };
    let mut model = Model::new(source.host().clone(), source.kind(), &config);
    for _ in 0..6_000 {
        model.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
    }
    let mut state = ViewState::default();
    let screen = render(&model, 164, 50, &mut state);
    let width = usize::from(state.hit.charts[0].0.width);
    let border = screen.lines().find(|l| l.trim_start_matches('"').starts_with('╰')).unwrap();
    let blocks = border.chars().filter(|&c| c == '█').count();
    let lit = border.chars().take(width).filter(|c| "━█".contains(*c)).count();
    assert!((1..=3).contains(&blocks) && lit <= width / 8, "{blocks} {lit}\n{border}");
}

#[test]
fn an_experiment_shows_its_course_and_then_its_verdict() {
    let row = |screen: &str, name: &str| screen.lines().find(|l| l.contains(name)).map(str::to_owned);
    for (w, h) in [(164, 50), (120, 36), (80, 24), (60, 20)] {
        let screen = render(&experimented(30), w, h, &mut ViewState::default());
        assert!(screen.contains("EXPERIMENT python3"), "{screen}");
        assert!(screen.contains(" left"), "{screen}");
        assert!(row(&screen, "itself").unwrap().contains('•'), "a dot per pair\n{screen}");
        assert!(!screen.contains("makes"), "no verdict before the end\n{screen}");
        assert!(screen.contains('▀'), "pauses are marked on the chart\n{screen}");

        let model = experimented(80);
        let screen = render(&model, w, h, &mut ViewState::default());
        assert!(screen.contains("python3 uses 1.4%") && screen.contains("makes"), "{screen}");
        let shown = screen.lines().any(|l| l.contains("node  ") && l.contains('●'));
        assert!(shown || h < 24, "what moved comes first\n{screen}");
        if h >= 36 {
            assert!(row(&screen, "nginx: worker").unwrap().contains('●'), "{screen}");
            assert!(screen.contains("19 watched · ○ not shown"), "{screen}");
        }
        if h >= 50 {
            assert!(!row(&screen, "all others").unwrap().contains('●'), "{screen}");
        }
    }
    for h in 14..20 {
        let screen = render(&experimented(30), 60, h, &mut ViewState::default());
        assert!(screen.contains(" left") || h < 16, "{h}\n{screen}");
        let screen = render(&experimented(80), 60, h, &mut ViewState::default());
        assert!(screen.contains("python3 uses") || h < 16, "{h}\n{screen}");
    }
    let mut model = experimented(80);
    model.update(Msg::Key(KeyCode::Char('E').into()));
    let screen = render(&model, 164, 50, &mut ViewState::default());
    assert!(screen.contains("EVENTS") && screen.contains("Experiment made"), "{screen}");
}

#[test]
fn what_is_not_shown_has_a_hollow_dot() {
    for (p, dot) in [(0.002, "●"), (0.73, "○")] {
        let e = omni_core::trial::Effect { mean: 1.0, low: 0.0, high: 2.0, p };
        let mut buf = Buffer::empty(Rect::new(0, 0, 21, 1));
        experiment::draw_effect(&mut buf, 21, &e, &Theme::nebula());
        assert!(buf.content().iter().any(|c| c.symbol() == dot), "{buf:?}");
    }
}

#[test]
fn pauses_are_marked_where_they_were() {
    let model = experimented(80);
    let experiment = model.experiment.as_ref().unwrap();
    for zoom in 0..3 {
        let chart = Rect::new(0, 0, 70, 4);
        let mut buf = Buffer::empty(chart);
        let ax = TimeAxis { latest: 79, cursor: None, zoom };
        draw_pauses(&mut buf, chart, &model, ax, &Theme::nebula());
        for px in 0..140 {
            let seqs = ax.dot_at(px, 140).map(|dot| (dot << zoom)..((dot + 1) << zoom));
            let paused = seqs.into_iter().flatten().any(|seq| experiment.paused_at(seq));
            let marks = if px % 2 == 0 { ["▀", "▘"] } else { ["▀", "▝"] };
            assert_eq!(marks.contains(&buf[(px as u16 / 2, 0)].symbol()), paused, "zoom {zoom}, dot {px}");
        }
    }
}

#[test]
fn the_question_before_an_experiment_says_what_will_happen() {
    let mut model = demo_model(20);
    let mut subject = |name: &str| {
        let shot = model.shown().unwrap();
        let key = crate::app::experiment::Subject::find(shot, name).unwrap();
        let subject = crate::app::experiment::Subject::choose(shot, key, Some(1541)).unwrap();
        model.mode = Mode::Try(subject);
        render(&model, 80, 24, &mut ViewState::default())
    };
    let screen = subject("firefox");
    for words in [
        "What does firefox cause?",
        "4 processes below it",
        "10 times for 3s within 1m",
        "at most 6s on end",
        "y begin",
    ] {
        assert!(screen.contains(words), "{words}\n{screen}");
    }
    assert!(!screen.contains("suspended"));
    let screen = subject("nvim");
    assert!(screen.contains("zsh started it") && screen.contains("type fg there"), "{screen}");
}

#[test]
fn full_layout_shows_every_panel() {
    let model = demo_model(120);
    let screen = render(&model, 180, 50, &mut ViewState::default());
    for needle in [
        "omni",
        "CPU",
        "CORES",
        "MEMORY",
        "NETWORK",
        "STORAGE",
        "PROCESSES",
        "INSPECT",
        "EVENTS",
        "DEMO",
        "rust-analyzer",
    ] {
        assert!(screen.contains(needle), "missing {needle}:\n{screen}");
    }
}

#[test]
fn compact_and_tiny_layouts_degrade_gracefully() {
    let model = demo_model(30);
    let screen = render(&model, 90, 28, &mut ViewState::default());
    assert!(screen.contains("PROCESSES") && !screen.contains("INSPECT"));
    let tiny = render(&model, 40, 10, &mut ViewState::default());
    assert!(tiny.contains("omni needs"));
    for (w, h) in [(1, 1), (60, 16), (61, 17), (119, 33), (120, 34)] {
        render(&model, w, h, &mut ViewState::default());
    }
    // Narrow full layout: titles and the header degrade by whole words.
    let narrow = render(&model, 120, 36, &mut ViewState::default());
    let header = narrow.lines().next().unwrap();
    assert!(header.contains("Linux 6.12 (synthetic)") && !header.contains("Synthetic Workstation"), "{header}");
    assert!(!narrow.contains("test #"), "a clipped right title leaked:\n{narrow}");
}

#[test]
fn without_colour_the_screen_still_tells_things_apart() {
    let mut model = demo_model(120);
    model.update(Msg::Key(KeyCode::Left.into()));
    for theme in Theme::all() {
        let mut terminal = Terminal::new(TestBackend::new(180, 50)).unwrap();
        let mut state = ViewState::default();
        terminal.draw(|f| view(f, &model, &theme, ColorDepth::Monochrome, &mut state)).unwrap();
        let buf = terminal.backend().buffer();
        assert!(buf.content.iter().all(|c| c.fg == Color::Reset && c.bg == Color::Reset), "{}", theme.name);

        let reversed = |y: u16| (0..180).filter(move |&x| buf[(x, y)].modifier.contains(Modifier::REVERSED));
        let badge: String = reversed(0).map(|x| buf[(x, 0)].symbol()).collect();
        assert_eq!(badge, " ⏸ T−1s ", "{}", theme.name);
        assert!((1..18).all(|y| reversed(y).count() <= 2), "only the time cursor's column is reversed");
        assert!((2..17).any(|y| reversed(y).count() == 2), "in the CPU chart and in the heatmap");

        let screen = terminal.backend().to_string();
        assert!(!screen.contains('▀') && screen.contains('░') && screen.contains('▒'), "{screen}");
        let ram = screen.lines().find(|l| l.contains("RAM ")).unwrap();
        let gauge = ram.split('│').nth(1).unwrap();
        assert!(gauge.contains("▄ ") || gauge.contains("▖ "), "the track is not drawn as filled: {ram}");
    }
}

#[test]
fn a_search_with_no_matches_renders_an_empty_table() {
    // Regression: found by tests/state_machine.rs. `selected_index` used
    // `bool::then_some`, whose argument is evaluated eagerly, so drawing an
    // empty table computed `0 - 1` and panicked in debug builds.
    let mut model = demo_model(10);
    for c in "/qqqzzz".chars() {
        model.update(Msg::Key(KeyCode::Char(c).into()));
    }
    assert_eq!(model.procs.rows().len(), 0);
    let screen = render(&model, 164, 50, &mut ViewState::default());
    assert!(screen.contains("INSPECT"), "the rest of the layout still renders");
}

#[test]
fn overlays_and_time_travel_render() {
    let mut model = demo_model(60);
    model.update(Msg::Key(ratatui::crossterm::event::KeyEvent::new(KeyCode::Left, KeyModifiers::NONE)));
    let screen = render(&model, 160, 48, &mut ViewState::default());
    assert!(screen.contains("⏸ T−1s"), "{screen}");
    model.mode = Mode::Help;
    assert!(render(&model, 160, 48, &mut ViewState::default()).contains("TIME TRAVEL"));
    model.mode = Mode::Confirm(KillTarget { key: ProcessKey { pid: 4242, start_time: 0 }, name: "victim".into() });
    assert!(render(&model, 160, 48, &mut ViewState::default()).contains("victim (pid 4242)?"));
}

#[test]
fn the_future_has_its_own_panels_in_every_layout_and_without_colour() {
    let mut model = demo_model(442);
    model.update(Msg::Seek(441 + 42));
    let screen = render(&model, 164, 50, &mut ViewState::default());
    for needle in ["» T+42s", "PROCESSES likely in 42s", "THEN%", "TWINS", "ago", "leans on", "NETWORK", "  now"] {
        assert!(screen.contains(needle), "missing {needle}:\n{screen}");
    }
    assert!(screen.lines().any(|l| l.contains("▲ rustc")), "the next build:\n{screen}");
    for (w, h) in [(60, 16), (61, 17), (80, 24), (119, 33), (120, 34), (250, 80)] {
        let screen = render(&model, w, h, &mut ViewState::default());
        assert!(screen.contains("» T+42s") && screen.contains("THEN%"), "{w}×{h}:\n{screen}");
    }

    let mut terminal = Terminal::new(TestBackend::new(164, 50)).unwrap();
    let mut state = ViewState::default();
    terminal.draw(|f| view(f, &model, &Theme::nebula(), ColorDepth::Monochrome, &mut state)).unwrap();
    let buf = terminal.backend().buffer();
    let (past, _) = state.hit.charts[0];
    let (future, _) = state.hit.charts[1];
    let glyphs = |r: Rect| {
        let cells = (r.y..r.bottom()).flat_map(|y| (r.x..r.right()).map(move |x| (x, y)));
        cells.map(|c| buf[c].symbol().to_owned()).collect::<String>()
    };
    assert!(glyphs(past).contains('█') && !glyphs(future).contains('█'), "solid past, dotted future");
}

#[test]
fn a_forecast_is_announced_and_later_put_to_the_test() {
    let mut model = demo_model(442);
    let screen = render(&model, 164, 50, &mut ViewState::default());
    assert!(screen.contains("▲ 9") && screen.contains("promised 90%, kept"), "{screen}");
    model.update(Msg::Seek(300));
    let screen = render(&model, 164, 50, &mut ViewState::default());
    assert!(screen.contains(" of 60") && screen.contains("the forecast made then"), "{screen}");
    assert!(render(&demo_model(12), 164, 50, &mut ViewState::default()).contains("12 of 30 samples"));
    model.update(Msg::Key(KeyCode::End.into()));
    model.update(Msg::Key(KeyCode::Char('f').into()));
    assert!(!render(&model, 164, 50, &mut ViewState::default()).contains("promised"));
}

#[test]
fn a_click_beyond_now_lands_in_the_future() {
    let mut model = demo_model(200);
    let mut state = ViewState::default();
    render(&model, 164, 50, &mut state);
    let (future, _) = state.hit.charts[1];
    let mouse = |kind, column| MouseEvent { kind, column, row: future.y + 1, modifiers: KeyModifiers::NONE };
    let click = |column| mouse(MouseEventKind::Down(MouseButton::Left), column);
    for (x, ahead) in [(future.x, 2), (future.x + 9, 20), (future.right() - 1, usize::from(future.width) * 2)] {
        model.update(state.hit_test(click(x)).unwrap());
        assert_eq!((model.ahead(), model.cursor), (ahead, None));
    }
    model.update(state.hit_test(click(future.x)).unwrap());
    render(&model, 164, 50, &mut state);
    model.update(state.hit_test(mouse(MouseEventKind::ScrollDown, future.x)).unwrap());
    assert_eq!(model.ahead(), 3, "the wheel steps from the moment on display");
}

/// The glyphs inside `r`, row by row.
fn glyphs(buf: &Buffer, r: Rect) -> Vec<String> {
    (r.y..r.bottom()).map(|y| (r.x..r.right()).map(|x| buf[(x, y)].symbol()).collect()).collect()
}

#[test]
fn a_paused_view_holds_still_while_the_forecast_comes_true() {
    let mut source = SyntheticSource::new(42);
    let mut model = Model::new(source.host().clone(), source.kind(), &Config::default());
    let mut feed = |model: &mut Model, n: usize| {
        for _ in 0..n {
            model.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
        }
    };
    let mut state = ViewState::default();
    let mut draw = |model: &Model| {
        let mut terminal = Terminal::new(TestBackend::new(164, 50)).unwrap();
        terminal.draw(|f| view(f, model, &Theme::nebula(), ColorDepth::Monochrome, &mut state)).unwrap();
        let charts: Vec<Rect> = state.hit.charts.iter().map(|(r, _)| *r).collect();
        (terminal.backend().buffer().clone(), charts)
    };
    feed(&mut model, 442);
    model.update(Msg::Key(KeyCode::Char(' ').into()));
    let (before, charts) = draw(&model);
    feed(&mut model, 50);
    let (after, _) = draw(&model);
    // CPU and its future, memory and its future, network; then the heatmap.
    assert_eq!(charts.len(), 5);
    let cores = Rect { x: 106, y: 2, width: 55, height: 12 };
    for r in [charts[0], charts[2], charts[4], cores] {
        assert_eq!(glyphs(&before, r), glyphs(&after, r), "{r:?} moved");
    }
    assert_ne!(glyphs(&before, charts[1]), glyphs(&after, charts[1]), "the median gives way to the outcome");
    // Resumed, the chart catches up.
    model.update(Msg::Key(KeyCode::Char(' ').into()));
    assert_ne!(glyphs(&before, charts[0]), glyphs(&draw(&model).0, charts[0]));
}

#[test]
fn the_cursor_stays_on_every_chart_however_far_back_it_goes() {
    let mut model = demo_model(500);
    for seq in [0, 100, 300, 480] {
        model.update(Msg::Seek(seq));
        let mut state = ViewState::default();
        let screen = render(&model, 164, 50, &mut state);
        for (r, axis) in state.hit.charts.iter().step_by(2) {
            assert!(axis.px_of(seq, usize::from(r.width) * 2).is_some(), "sample {seq} is off a chart");
        }
        assert!(screen.contains('┃'), "and off the heatmap:\n{screen}");
    }
}

#[test]
fn a_zoomed_out_view_follows_the_cursor_through_all_of_time() {
    let mut model = demo_model(3_000);
    (0..3).for_each(|_| drop(model.update(Msg::Key(KeyCode::Char('z').into()))));
    model.update(Msg::Key(KeyCode::Left.into()));
    let mut visits = 0;
    loop {
        let seq = model.cursor.unwrap();
        let mut state = ViewState::default();
        let screen = render(&model, 164, 50, &mut state);
        for (r, axis) in state.hit.charts.iter().step_by(2) {
            assert!(axis.px_of(seq, usize::from(r.width) * 2).is_some(), "sample {seq} is off a chart");
        }
        assert!(screen.contains('┃'), "and off the heatmap:\n{screen}");
        model.update(Msg::Key(KeyCode::Char('H').into()));
        visits += 1;
        if model.cursor == Some(seq) {
            break;
        }
    }
    assert!(visits > 15 && model.cursor.unwrap() < 256, "{visits}");
    // Into the future a step is a dot, too, and a click leads to where it points.
    model.update(Msg::Seek(2_999));
    model.update(Msg::Key(KeyCode::Right.into()));
    assert_eq!((model.cursor, model.ahead()), (None, 8));
    let mut state = ViewState::default();
    render(&model, 164, 50, &mut state);
    let (future, _) = state.hit.charts[1];
    let click = MouseEventKind::Down(MouseButton::Left);
    let at = MouseEvent { kind: click, column: future.x + 1, row: future.y, modifiers: KeyModifiers::NONE };
    model.update(state.hit_test(at).unwrap());
    // The second cell ends with the fourth dot after 2,999, the last one of its own.
    assert_eq!(model.ahead(), 32);
}

#[test]
fn the_window_is_measured_by_the_samples_own_clock() {
    // Four samples a second, played back by an omni whose own interval is a second.
    let mut model = Model::new(HostInfo::default(), SourceKind::Replay, &Config::default());
    for i in 0..100 {
        let snapshot = Snapshot { timestamp_ms: 5_000 + i * 250, ..Snapshot::default() };
        model.update(Msg::Sample { snapshot: Box::new(snapshot), recording: None });
    }
    let window = |model: &Model, latest, dots, zoom| window_ms(model, TimeAxis { latest, cursor: None, zoom }, dots);
    assert_eq!((window(&model, 99, 80, 0), window(&model, 99, 300, 0)), (20_000, 25_000));
    assert_eq!(window(&model, 50, 40, 0), 10_000);
    // Four samples a dot: the last ten begin at sample 60.
    assert_eq!((window(&model, 99, 10, 2), window(&model, 99, 300, 2)), (10_000, 25_000));
    assert!(render(&model, 164, 50, &mut ViewState::default()).contains("window 25s"));
    // The clock is set back a second: about one step is lost, not the window.
    let snapshot = Snapshot { timestamp_ms: 28_750, ..Snapshot::default() };
    model.update(Msg::Sample { snapshot: Box::new(snapshot), recording: None });
    assert!((19_700..=19_750).contains(&window(&model, 100, 80, 0)));
}

#[test]
fn a_replay_is_compared_with_its_reference_wherever_the_cursor_goes() {
    let (before, after, bytes) = two_runs(17, "rustc");
    let reference = Reference::from_bytes("before.omni".into(), before, bytes).unwrap();
    let config = Config { reference: Some(reference.into()), ..Config::default() };
    let mut model = Model::new(HostInfo::default(), SourceKind::Replay, &config);
    for s in after.into_iter().take(200 + 17) {
        model.update(Msg::Sample { snapshot: Box::new(s), recording: None });
    }
    model.update(Msg::Seek(192 + 17));
    let mut state = ViewState::default();
    let screen = render(&model, 164, 50, &mut state);
    for needle in ["VERSUS before.omni at 3m 12s", "▲ rustc", "WAS%", "core-seconds, was", "  was "] {
        assert!(screen.contains(needle), "missing {needle}:\n{screen}");
    }
    assert!(!screen.contains("INSPECT") && !screen.contains("  load "));
    let colour = |model: &Model| {
        let mut terminal = Terminal::new(TestBackend::new(164, 50)).unwrap();
        let theme = Theme::nebula();
        terminal.draw(|f| view(f, model, &theme, ColorDepth::TrueColor, &mut ViewState::default())).unwrap();
        let buf = terminal.backend().buffer().clone();
        let (chart, _) = state.hit.charts[0];
        let cells = (chart.y..chart.bottom()).flat_map(|y| (chart.x + 4..chart.right()).map(move |x| (x, y)));
        cells.filter(|&c| buf[c].symbol() != " " && buf[c].fg == theme.text.color()).count()
    };
    assert!(colour(&model) >= 80, "a line across the chart, not {} cells", colour(&model));
    model.update(Msg::Key(KeyCode::Char('v').into()));
    assert!(render(&model, 164, 50, &mut ViewState::default()).contains("INSPECT"));
    for (w, h) in [(60, 16), (80, 24), (120, 34), (250, 80)] {
        assert!(render(&model, w, h, &mut ViewState::default()).contains("was"), "{w}×{h}");
    }
    // Without one there is nothing to switch to.
    model.reference = None;
    assert_eq!(colour(&model), 0);
    model.update(Msg::Key(KeyCode::Char('v').into()));
    assert!(model.side() == Side::Inspector && model.flash.is_some());
}

#[test]
fn the_reference_line_is_drawn_over_the_old_forecast_and_stains_nothing() {
    // The earlier run used half the CPU, so its line runs inside this one's body.
    let (_, after, bytes) = two_runs(0, "");
    let halved = after.iter().cloned().map(|mut s| {
        s.cpu.total /= 2.0;
        s
    });
    let halved = omni_collect::recording::encode_all(&HostInfo::default(), &halved.collect::<Vec<_>>());
    let reference = Reference::from_bytes("half.omni".into(), halved, bytes).unwrap();
    let mut model = Model::new(HostInfo::default(), SourceKind::Replay, &Config::default());
    for s in after.into_iter().take(200) {
        model.update(Msg::Sample { snapshot: Box::new(s), recording: None });
    }
    // The next storm comes after the cursor, under the forecast made there.
    model.update(Msg::Seek(160));
    let theme = Theme::nebula();
    let draw = |model: &Model, state: &mut ViewState| {
        let mut terminal = Terminal::new(TestBackend::new(164, 50)).unwrap();
        terminal.draw(|f| view(f, model, &theme, ColorDepth::TrueColor, state)).unwrap();
        terminal.backend().buffer().clone()
    };
    let mut state = ViewState::default();
    let without = draw(&model, &mut state);
    model.reference = Some(reference.into());
    let with = draw(&model, &mut state);
    let (chart, axis) = state.hit.charts[0];
    let cursor = chart.x + (axis.px_of(160, usize::from(chart.width) * 2).unwrap() / 2) as u16;
    let mut line = 0;
    for at in (chart.y + 1..chart.bottom()).flat_map(|y| (cursor + 1..chart.right()).map(move |x| (x, y))) {
        if with[at].fg == theme.text.color() && with[at] != without[at] {
            line += 1;
        } else {
            assert_eq!(with[at], without[at], "a stain at {at:?}");
        }
    }
    assert!(line >= 15, "{line} cells of the line after the cursor");
}

#[test]
fn past_the_end_of_the_reference_the_panel_says_so() {
    let (_, after, bytes) = two_runs(0, "");
    let short = omni_collect::recording::encode_all(&HostInfo::default(), &after[..100]);
    let reference = Reference::from_bytes("short.omni".into(), short, bytes).unwrap();
    let config = Config { reference: Some(reference.into()), ..Config::default() };
    let mut model = Model::new(HostInfo::default(), SourceKind::Replay, &config);
    for s in after.into_iter().take(150) {
        model.update(Msg::Sample { snapshot: Box::new(s), recording: None });
    }
    let ended = "that recording had ended by now";
    let screen = render(&model, 164, 50, &mut ViewState::default());
    assert!(screen.contains(ended) && !screen.contains("  was "), "{screen}");
    model.update(Msg::Seek(80));
    let screen = render(&model, 164, 50, &mut ViewState::default());
    assert!(!screen.contains(ended) && screen.contains("  was "), "{screen}");
}

#[test]
fn in_a_narrow_window_the_head_leaves_things_out_and_cuts_none() {
    let mut model = demo_model(90);
    model.recording = Some(omni_collect::RecordingStats { frames: 90, bytes: 7_000 });
    model.update(Msg::Rendered(std::time::Duration::from_micros(1_234)));
    // From the least important on, with what is always there first.
    let parts = [" ⟳ 1s ", "Z ", " REC 6.8 KiB ", " self ", " frame 1.23ms p99 1.23ms "];
    let mut before = 0;
    for width in 60..=200 {
        let screen = render(&model, width, 30, &mut ViewState::default());
        let head = screen.lines().next().unwrap().trim_matches('"');
        assert!(head.starts_with(" ◆ omni  omni-demo "), "{width}: {head}");
        assert!(head.contains(" ◆ DEMO "), "{width}: {head}");
        let there: Vec<bool> = parts.iter().map(|part| head.contains(part)).collect();
        // REC stays longest, then the clock, then the interval.
        assert!(there[2] && (there[1] || !there[0]) && (there[0] || !there[3]) && (there[3] || !there[4]), "{head}");
        for (whole, piece) in [(there[3], "MiB"), (there[4], "ms"), (there[0], "⟳")] {
            assert!(whole || !head.contains(piece), "{width}: a piece of something in {head}");
        }
        let count = there.iter().filter(|&&t| t).count();
        assert!(count >= before, "{width}: more room, less to see");
        before = count;
    }
    assert_eq!(before, 5);
}

#[test]
fn the_wheel_turns_the_table_by_three_rows() {
    let mut state = ViewState::default();
    render(&demo_model(60), 164, 50, &mut state);
    let (table, _) = state.hit.table.unwrap();
    let turn = |kind| MouseEvent { kind, column: table.x + 2, row: table.y + 1, modifiers: KeyModifiers::NONE };
    assert!(matches!(state.hit_test(turn(MouseEventKind::ScrollDown)), Some(Msg::Scroll(3))));
    assert!(matches!(state.hit_test(turn(MouseEventKind::ScrollUp)), Some(Msg::Scroll(-3))));
}

#[test]
fn mouse_hits_map_to_rows_and_time() {
    let model = demo_model(100);
    let mut state = ViewState::default();
    render(&model, 160, 48, &mut state);
    let (table, offset) = state.hit.table.unwrap();
    let click = |col, row| MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: col,
        row,
        modifiers: KeyModifiers::NONE,
    };
    assert!(matches!(state.hit_test(click(table.x + 3, table.y + 2)), Some(Msg::SelectRow(i)) if i == offset + 2));
    let (chart, _) = state.hit.charts[0];
    let Some(Msg::Seek(seq)) = state.hit_test(click(chart.right() - 1, chart.y + 1)) else { panic!() };
    assert_eq!(seq, 99, "the right edge is now");
}

#[test]
fn without_a_program_its_part_of_the_charts_is_hatched() {
    let mut model = demo_model(190);
    for text in ["cpu < 80", "temp < 60", "cpu < 5", "cpu * mem < 5"] {
        model.laws.add(omni_core::Law::parse(text).unwrap(), &model.history);
    }
    let plain = render(&model, 164, 50, &mut ViewState::default());
    assert!(!plain.contains('░') && !plain.contains("WITHOUT"), "{plain}");
    let rustc = |r: &crate::app::procs::Row| &*model.shown().unwrap().processes[r.index as usize].name == "rustc";
    let row = model.procs.rows().iter().position(rustc).unwrap();
    model.update(Msg::SelectRow(row));
    let key = |c| Msg::Key(ratatui::crossterm::event::KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE));
    model.update(key('w'));
    let screen = render(&model, 164, 50, &mut ViewState::default());
    let row = |text: &str| screen.lines().find(|l| l.contains(text)).unwrap_or_else(|| panic!("{screen}")).to_owned();
    assert!(row("CPU ").contains("without rustc") && row("│peak ").contains("not 9"), "{screen}");
    assert!(row("law 1  ").contains("kept") && row("law 1  ").contains("not broken at "), "{screen}");
    assert!(row("law 2  ").contains("unclear") && row("law 3  ").contains("still broken"), "{screen}");
    assert!(row("law 4  ").contains("needs exact readings"), "{screen}");
    let low = render(&model, 164, 40, &mut ViewState::default());
    assert!(low.contains("and 2 more laws") && !low.contains("law 3  "), "{low}");
    let narrow = render(&model, 110, 34, &mut ViewState::default());
    assert!(narrow.contains("without rustc 1 broken, 2 unclear"), "{narrow}");
    // Where there is no room beside the table, the panel lies over it, and steps back for whoever looks for something.
    let least = render(&model, 80, 24, &mut ViewState::default());
    assert!(least.contains("and 4 more laws"), "none is dropped in silence\n{least}");
    for w in 60..200 {
        let screen = render(&model, w, 40, &mut ViewState::default());
        let title = screen.lines().find(|l| l.contains("MEMORY")).unwrap().split('╮').next().unwrap().to_owned();
        assert!(title.contains("without rustc") || !title.contains("  w"), "whole or not at all\n{title}");
        assert!(title.contains("70%"), "{title}");
    }
    let both = render(&model, 110, 60, &mut ViewState::default());
    assert!(narrow.contains("WITHOUT") && !narrow.contains("PROCESSES"), "{narrow}");
    assert!(both.contains("WITHOUT") && both.contains("PROCESSES"), "{both}");
    model.update(key('/'));
    let search = render(&model, 110, 34, &mut ViewState::default());
    assert!(!search.contains("WITHOUT") && search.contains("PROCESSES"), "{search}");
    model.update(Msg::Key(KeyCode::Esc.into()));
    // Put away, it leaves the chart as it is.
    model.update(Msg::Key(KeyCode::Esc.into()));
    let away = render(&model, 164, 50, &mut ViewState::default());
    assert!(!away.contains("WITHOUT") && away.contains("INSPECT") && away.contains("without rustc"), "{away}");
    // The foot of the storm is not hatched: something else was running, too.
    let lines: Vec<&str> = screen.lines().collect();
    // The chapters lie between the chart and its figures.
    let foot = lines[lines.iter().position(|l| l.contains("since start: avg ")).unwrap() - 2];
    assert!(foot.contains('█') && !foot.contains(['░', '▒']), "{screen}");
    // Hatched is the storm, and nothing else: its top is gone, its foot stays, and so do the quiet minutes.
    let model_of = |seq: u64| model.without.as_ref().unwrap().at(seq).unwrap().cpu;
    assert!(model_of(185)[1] < 40.0 && screen.matches('░').count() > 50, "{screen}");
    let mut quiet = demo_model(60);
    let calm = render(&quiet, 164, 50, &mut ViewState::default());
    quiet.without = Some(Without::new(Program::new("nobody".into(), None), &quiet.history, &[]));
    quiet.call_up(Side::Without);
    let same = render(&quiet, 164, 50, &mut ViewState::default());
    assert!(same.contains("it has not run in this time") && !same.contains('░'), "{same}");
    let chart = |screen: &str| screen.lines().skip(2).take(10).map(str::to_owned).collect::<Vec<_>>();
    assert_eq!(chart(&calm)[1..], chart(&same)[1..]);
    // The same key brings the panel back, and then the program.
    model.update(key('w'));
    assert!(render(&model, 164, 50, &mut ViewState::default()).contains("WITHOUT rustc"));
    model.update(key('w'));
    assert!(model.without.is_none() && !render(&model, 164, 50, &mut ViewState::default()).contains('░'));
}

#[test]
fn laws_have_a_lane_under_the_chart_and_say_why_they_are_broken() {
    let mut model = demo_model(188);
    for text in ["cpu > 80 -> cpu < 50 within 25s", "temp < 60"] {
        model.laws.add(omni_core::Law::parse(text).unwrap(), &model.history);
    }
    let screen = render(&model, 164, 50, &mut ViewState::default());
    let row = |screen: &str, text: &str| screen.lines().find(|l| l.contains(text)).unwrap().to_owned();
    let open = row(&screen, "within 25s");
    // The storm is on: the law was kept in the last one, waits in this one, and says how long.
    assert!(open.contains('━') && open.contains('╍') && open.contains('◇') && open.contains("? cpu"), "{open}");
    assert!(open.contains("due in "), "{open}");
    assert!(row(&screen, "LAWS").contains("2 in force"), "{screen}");
    // Once a replay is over, nothing is due any more.
    model.finished = true;
    let over = render(&model, 164, 50, &mut ViewState::default());
    assert!(row(&over, "within 25s").contains("undecided") && !over.contains('◇'), "{over}");
    model.finished = false;
    // Rewound to a break, the panel gives the reading.
    let hot = model.laws.list()[1].breaks()[0].seq;
    model.update(Msg::Seek(hot));
    let mut state = ViewState::default();
    let screen = render(&model, 164, 50, &mut state);
    assert!(row(&screen, "LAWS").contains("law 2: temp was") && row(&screen, "✗ temp < 60").contains("broken"));
    assert!(!screen.contains('◇'), "the wait belongs to the present");
    // In the compact layout the lane keeps to the chart's columns, and its words to the left of them.
    let narrow = render(&model, 100, 30, &mut ViewState::default());
    let lane = row(&narrow, "temp < 60");
    let red: Vec<usize> = lane.chars().enumerate().filter(|(_, c)| *c == '█').map(|(i, _)| i).collect();
    let text = lane.chars().position(|c| c == '✗').unwrap();
    assert!(text < 6 && red.iter().all(|&i| i > 50), "{lane}");
    let cursor = |model: &Model| {
        let mut state = ViewState::default();
        render(model, 100, 30, &mut state);
        state.hit.charts.iter().map(|(area, _)| area.right()).collect::<Vec<_>>()
    };
    let edges = cursor(&model);
    assert!(edges.iter().filter(|&&right| right == edges[0]).count() >= 2, "one axis for both: {edges:?}");
    // The lane is as clickable as the chart above it.
    let y = screen.lines().position(|l| l.contains("within 25s")).unwrap() as u16;
    let click =
        MouseEvent { kind: MouseEventKind::Down(MouseButton::Left), column: 20, row: y, modifiers: KeyModifiers::NONE };
    assert!(matches!(state.hit_test(click), Some(Msg::Seek(_))));

    model.mode = Mode::Law(LawPrompt {
        text: "cpu < 5".into(),
        answer: "why not".into(),
        reading: Some("another".into()),
        ready: true,
        ..LawPrompt::default()
    });
    for (w, h) in [(60, 16), (100, 30), (164, 50)] {
        let screen = render(&model, w, h, &mut ViewState::default());
        assert!(screen.contains(": cpu < 5▏") && screen.contains("why not"), "{screen}");
        assert!(screen.contains("read as another"), "{screen}");
    }
}

#[test]
fn laws_never_squeeze_two_cores_into_a_row() {
    let mut model = demo_model(60);
    for text in ["mem < 85", "cpu < 99"] {
        model.laws.add(omni_core::Law::parse(text).unwrap(), &model.history);
    }
    for h in 44..60 {
        let screen = render(&model, 150, h, &mut ViewState::default());
        // Every core has its number, unless there was no room for that without the laws, either.
        assert!(screen.lines().any(|l| l.contains("│11 ")), "{h}:\n{screen}");
    }
}

#[test]
fn zoomed_out_laws_and_marks_reach_back_beyond_the_samples_kept() {
    let mut model = Model::new(HostInfo::default(), SourceKind::Live, &Config { history: 100, ..Config::default() });
    let feed = |model: &mut Model, range: std::ops::Range<u64>| {
        for i in range {
            let total = if i == 1_300 { 95.0 } else { 10.0 };
            let cpu = omni_collect::model::CpuSample { total, per_core: vec![total], load: [0.0; 3] };
            let snapshot = Snapshot { timestamp_ms: i * 1_000, cpu, ..Snapshot::default() };
            model.update(Msg::Sample { snapshot: Box::new(snapshot), recording: None });
        }
    };
    feed(&mut model, 0..1_000);
    // Laid down late: what was before the samples kept then is not known, and not called kept.
    model.laws.add(omni_core::Law::parse("cpu < 50").unwrap(), &model.history);
    feed(&mut model, 1_000..2_000);
    (0..5).for_each(|_| drop(model.update(Msg::Key(KeyCode::Char('z').into()))));
    assert!(model.history.first_seq() > 1_300);
    let law = &model.laws.list()[0];
    assert_eq!((law.dot(5, 10, 2_000), law.dot(5, 1_300 / 32, 2_000)), (None, Some(Standing::Broken(45.0 / 95.0))));
    assert!(matches!(law.dot(5, 1_300 / 32 + 1, 2_000), Some(Standing::Kept(_))));

    // Back at the break, the law's row and the chart's numbers are about that time.
    let screen = render(&model, 164, 50, &mut ViewState::default());
    assert!(screen.contains("peak 95.0%"), "{screen}");
    model.update(Msg::Key(KeyCode::Char('1').into()));
    assert_eq!(model.cursor, Some(1_300));
    let then = render(&model, 164, 50, &mut ViewState::default());
    assert!(then.contains("✗ cpu < 50"), "{then}");
    model.update(Msg::Key(KeyCode::Left.into()));
    let before = render(&model, 164, 50, &mut ViewState::default());
    assert!(before.contains("✓ cpu < 50"), "{before}");
    model.update(Msg::Key(KeyCode::End.into()));

    let mut state = ViewState::default();
    let screen = render(&model, 164, 50, &mut state);
    let lane = screen.lines().find(|l| l.contains("cpu < 50")).unwrap();
    assert_eq!(lane.matches('█').count(), 1, "{screen}");
    assert!(screen.contains("32 samples a dot") && screen.contains("2000 samples"), "{screen}");
    assert_eq!(screen.matches('▾').count(), 2, "one over the chart, one in the title:\n{screen}");
    // A mark on every dot would only hide the line below.
    let mut model = demo_model(3_000);
    (0..4).for_each(|_| drop(model.update(Msg::Key(KeyCode::Char('z').into()))));
    assert_eq!(render(&model, 164, 50, &mut ViewState::default()).matches('▾').count(), 1);
}

/// Samples of a machine with one core, a second apart.
fn feed(model: &mut Model, loads: impl Iterator<Item = f32>) {
    let first = model.history.latest_seq().map_or(0, |s| s + 1);
    for (i, total) in (first..).zip(loads) {
        let cpu = omni_collect::model::CpuSample { total, per_core: vec![total], load: [0.0; 3] };
        let snapshot = Snapshot { timestamp_ms: i * 1_000, cpu, ..Snapshot::default() };
        model.update(Msg::Sample { snapshot: Box::new(snapshot), recording: None });
    }
}

#[test]
fn a_paused_zoomed_out_chart_holds_still() {
    let mut model = Model::new(HostInfo::default(), SourceKind::Live, &Config { zoom: 6, ..Config::default() });
    // The last dot begins at sample 2,944, so there is room in it.
    feed(&mut model, (0..3_000).map(|i| (i % 7) as f32));
    model.update(Msg::Key(KeyCode::Char(' ').into()));
    let panels = |model: &Model| {
        let screen = render(model, 164, 50, &mut ViewState::default());
        // What is counted since launch goes on: the anomalies in the title and the row of averages.
        let charts = screen.lines().skip(2).take(25).filter(|l| !l.contains("avg "));
        charts.map(str::to_owned).collect::<Vec<_>>()
    };
    let before = panels(&model);
    feed(&mut model, std::iter::repeat_n(95.0, 7));
    assert_eq!(panels(&model), before);
    // The dot under the cursor is the moment on display, not its busier end.
    let ax = TimeAxis { latest: 2_999, cursor: None, zoom: 6 };
    assert_eq!(model.history.cpu.dot(6, ax.dot_at(9, 10).unwrap(), 3_000).unwrap().max, 6.0);
    model.update(Msg::Seek(2_999));
    assert_eq!(model.cursor, Some(2_999));
}

#[test]
fn far_back_the_charts_say_how_coarse_they_are() {
    let mut model = demo_model(9_000);
    assert_eq!(model.scale(), 0);
    model.update(Msg::Key(KeyCode::Home.into()));
    assert!(model.cursor.unwrap() < 128);
    let screen = render(&model, 164, 50, &mut ViewState::default());
    // 9,000 samples in 512 dots or fewer.
    assert!(model.scale() == 5 && screen.contains("32 samples a dot"), "{}\n{screen}", model.scale());
    assert!(!screen.contains("learning") && !screen.contains("peak 0.0%"), "{screen}");
    assert!(screen.contains("its trend then is no longer known"), "{screen}");
    // However narrow, the scale is said, and no figure is cut off.
    for width in [60, 72, 80, 100, 120] {
        let screen = render(&model, width, 40, &mut ViewState::default());
        let row = screen.lines().find(|l| l.contains("samples a dot")).unwrap();
        let figures = row.split(" samples a dot").next().unwrap();
        assert!(figures.trim_end_matches(|c: char| c.is_ascii_digit()).ends_with("  "), "{width}: {row}");
    }
    model.update(Msg::Key(KeyCode::End.into()));
    assert_eq!(model.scale(), 0);
    // A time between two that are known is worked out, not rounded.
    let at = |seq| model.history.elapsed_ms(seq).unwrap() as i64;
    assert!((0..9_000).all(|seq| (at(seq) - seq as i64 * 1_000).abs() < 1_000));
}

#[test]
fn a_law_that_takes_longer_to_decide_than_history_lasts_leaves_the_right_trace() {
    let mut model = Model::new(HostInfo::default(), SourceKind::Live, &Config { history: 16, ..Config::default() });
    model.laws.add(omni_core::Law::parse("cpu > 50 -> cpu < 40 within 30s").unwrap(), &model.history);
    feed(&mut model, (0..1_000).map(|i| if i < 100 { 10.0 } else { 90.0 }));
    let law = &model.laws.list()[0];
    assert_eq!(law.dot(5, 1, 1_000), Some(Standing::Idle));
    for dot in 4..30 {
        assert!(matches!(law.dot(5, dot, 1_000), Some(Standing::Broken(_))), "{dot}: {:?}", law.dot(5, dot, 1_000));
    }
    assert_eq!(law.standing(999), Some(Standing::Open), "the newest may still be saved");
}

#[test]
fn no_number_is_cut_in_the_middle() {
    let mut model = demo_model(190);
    for text in ["cpu < 80", "cpu < 5", "mem < 99", "rustc < 5 or cpu < 80 or mem < 3"] {
        model.laws.add(omni_core::Law::parse(text).unwrap(), &model.history);
    }
    model.laws.excuse(0, |b| b.seq < 100, |_| true);
    model.without = Some(Without::new(Program::new("rustc".into(), None), &model.history, model.laws.list()));
    model.call_up(Side::Without);
    let whole = render(&model, 220, 70, &mut ViewState::default());
    let words = |screen: &str| -> Vec<String> {
        let panel =
            |l: &&str| l.contains("law ") || l.contains("│cpu ") || l.contains("average") || l.contains("│peak");
        let lines = screen.lines().filter(panel).flat_map(|l| l.split('│'));
        let lines = lines.filter(|l| ["law ", "cpu ", "average", "peak"].iter().any(|n| l.starts_with(n)));
        lines.flat_map(|l| l.split([' ', '–']).map(|w| w.trim_matches([',', '%', '×']).to_owned())).collect()
    };
    let known = words(&whole);
    let rate = |screen: &str| screen.split(" ↑ ").nth(1).map(|t| t.split(['─', '╮']).next().unwrap().trim().to_owned());
    for w in (60..220).step_by(3) {
        let screen = render(&model, w, 50, &mut ViewState::default());
        let title = screen.lines().find(|l| l.contains("NETWORK")).unwrap();
        assert!(rate(title).is_none_or(|r| r.ends_with("/s")), "{title}");
        let odd: Vec<String> = words(&screen).into_iter().filter(|word| !known.contains(word)).collect();
        assert!(odd.is_empty(), "{w}: {odd:?}\n{screen}");
        let lane = screen.lines().find(|l| l.contains("1 ✗ cpu < 80")).unwrap_or_else(|| panic!("{w}\n{screen}"));
        assert!(lane.contains("by pause") || lane.contains("×+"), "{lane}");
    }
}

#[test]
fn the_journal_travels_with_the_cursor() {
    let mut model = demo_model(20);
    for seq in 0..300u64 {
        model.events.push(seq / 15, 1_000 * (seq / 15) + 1, Severity::Info, format!("entry {seq}."), "");
    }
    model.update(Msg::Seek(10));
    let screen = render(&model, 164, 50, &mut ViewState::default());
    // What is of the moment on display is on view, and a little of what came next stands over it.
    assert!(
        screen.contains("entry 164.") && screen.contains("entry 165.") && !screen.contains("entry 299."),
        "{screen}"
    );
    assert!(screen.contains("EVENTS the last 256 of "), "{screen}");
    model.update(Msg::Key(KeyCode::End.into()));
    let screen = render(&model, 164, 50, &mut ViewState::default());
    assert!(screen.contains("entry 299."), "{screen}");
}

#[test]
fn help_is_always_offered_and_small_screens_show_every_key() {
    let mut model = demo_model(20);
    for paused in [false, true] {
        for w in (60..200).step_by(7) {
            let screen = render(&model, w, 24, &mut ViewState::default());
            let footer = screen.lines().last().unwrap();
            assert!(footer.contains("? help") && footer.contains(" samples "), "{w} {paused}\n{footer}");
            assert!(w < 80 || footer.contains("without"), "{w} {paused}\n{footer}");
        }
        model.update(Msg::Key(KeyCode::Char(' ').into()));
    }
    model.mode = Mode::Help;
    for (h, notes) in [(16, false), (21, false), (22, true)] {
        let screen = render(&model, 80, h, &mut ViewState::default());
        assert!(screen.contains("law / last break") && screen.contains("put away / quit"), "{screen}");
        let narrow = render(&model, 60, h, &mut ViewState::default());
        assert!(narrow.contains(" similar moment ") && narrow.contains(" law / last break│"), "{narrow}");
        assert!(screen.contains(":  1…9  y    law / last break / why"), "{screen}");
        assert!(!narrow.contains("(TERM"), "no half words\n{narrow}");
        assert_eq!(screen.contains("Under the hood"), notes, "{h}\n{screen}");
    }
}

/// What the ribbon under the CPU chart says, and where it is.
fn ribbon(screen: &str, state: &ViewState) -> (Vec<char>, Rect) {
    let (chart, _) = state.hit.charts[0];
    let line = screen.lines().nth(usize::from(chart.bottom())).unwrap().trim_start_matches('"');
    (line.chars().collect(), chart)
}

#[test]
fn the_ribbon_names_the_chapters_under_the_chart() {
    let mut model = demo_model(700);
    for (w, h) in [(200, 60), (164, 50), (120, 34)] {
        let mut state = ViewState::default();
        let screen = render(&model, w, h, &mut state);
        let (line, chart) = ribbon(&screen, &state);
        let ax = state.hit.charts[0].1;
        let mut seen = 0;
        for c in model.book.chapters() {
            let Some(px) = ax.px_of(c.start, usize::from(chart.width) * 2) else { continue };
            let x = usize::from(chart.x) + px / 2;
            assert!("▏┊".contains(line[x]), "{w}×{h}: #{} at {x}\n{screen}", c.start);
            assert_eq!(line[x + 1].to_string(), Book::letter(c.activity.unwrap()), "{screen}");
            seen += 1;
        }
        assert!(seen >= 3, "{screen}");
        let text: String = line.iter().collect();
        assert!(text.contains("A quiet 5"), "{text}");
        // The build that the forecast sees coming has a name here.
        assert!(text.contains("B rustc due") || text.contains("B rustc in "), "{text}");
    }
    // Zoomed out so far that a chapter is a cell or two, it still is a ribbon and nothing spills.
    for _ in 0..6 {
        model.update(Msg::Key(KeyCode::Char('z').into()));
        let mut state = ViewState::default();
        let screen = render(&model, 120, 34, &mut state);
        let (line, chart) = ribbon(&screen, &state);
        assert_eq!((line[0], line[usize::from(chart.right())]), ('│', if chart.right() < 73 { ' ' } else { '│' }));
    }
}

#[test]
fn far_back_every_chapter_can_still_be_opened() {
    let mut model = demo_model(3_000);
    let starts: Vec<u64> = model.book.chapters().rev().map(|c| c.start).collect();
    let mut opened = Vec::new();
    for _ in &starts {
        model.update(Msg::Key(KeyCode::Char('[').into()));
        let c = model.book.at(model.shown_seq().unwrap()).unwrap().0;
        let kept = (c.start..c.end).map(|seq| model.history.clamp_seq(seq).unwrap()).filter(|&seq| seq >= c.start);
        assert_eq!(model.shown_seq(), kept.min(), "the first moment there is of {c:?}");
        opened.push(c.start);
    }
    // Far back one moment of many is kept, and a short chapter may have none.
    let missed = |c: &&crate::app::chapters::Chapter| !opened.contains(&c.start);
    let missed: Vec<f64> = model.book.chapters().filter(missed).map(|c| c.secs).collect();
    assert!(opened.windows(2).all(|w| w[1] <= w[0]) && opened[opened.len() - 1] < 60, "{opened:?}");
    assert!(missed.iter().all(|&secs| secs < 64.0), "{missed:?}");
}

#[test]
fn chapters_can_be_paged_through_and_looked_up() {
    let mut model = demo_model(700);
    let key = |model: &mut Model, c: char| drop(model.update(Msg::Key(KeyCode::Char(c).into())));
    let starts: Vec<u64> = model.book.chapters().map(|c| c.start).filter(|&s| s >= model.history.first_seq()).collect();
    let mut back = Vec::new();
    for _ in 0..4 {
        key(&mut model, '[');
        back.push(model.shown_seq().unwrap());
    }
    assert_eq!(back, starts.iter().rev().take(4).copied().collect::<Vec<_>>());
    key(&mut model, ']');
    assert_eq!(model.shown_seq(), Some(back[2]));
    for _ in 0..3 {
        key(&mut model, ']');
    }
    assert!(!model.paused(), "after the last chapter comes the present");
    (0..200).for_each(|_| key(&mut model, '['));
    assert!(model.shown_seq().unwrap() < model.history.first_seq(), "back beyond the samples that are kept whole");
    assert_eq!(model.book.at(model.shown_seq().unwrap()).unwrap().0.start, 0);
    assert!(model.flash.is_some());
    key(&mut model, ' ');

    key(&mut model, 'C');
    for (w, h) in [(200, 60), (164, 50), (120, 34), (100, 30)] {
        let screen = render(&model, w, h, &mut ViewState::default());
        assert!(screen.contains("CHAPTERS") && screen.contains("USUALLY"), "{w}×{h}\n{screen}");
        let row = screen.lines().find(|l| l.contains("rustc") && l.contains('×')).unwrap();
        assert!(row.contains(" B ") && row.contains('%') && row.contains("s "), "{row}");
        assert!(screen.contains("A quiet") && screen.contains("so far "), "{screen}");
    }
    // In the past the panel only knows what had been seen by then.
    let table = |model: &Model| model.book.table(model.shown().map(|s| (model.shown_seq().unwrap(), s.timestamp_ms)));
    let now = table(&model);
    (0..4).for_each(|_| key(&mut model, '['));
    let then = table(&model);
    assert!(then.iter().map(|r| r.times).sum::<usize>() < now.iter().map(|r| r.times).sum::<usize>());
    key(&mut model, 'C');
    assert!(!render(&model, 164, 50, &mut ViewState::default()).contains("CHAPTERS"));
}

#[test]
fn unwritten_laws_are_listed_and_can_be_laid_down() {
    let mut model = demo_model(1_500);
    let key = |model: &mut Model, c: KeyCode| drop(model.update(Msg::Key(c.into())));
    let line = |model: &mut Model, text: &str| {
        key(model, KeyCode::Char(':'));
        text.chars().for_each(|c| key(model, KeyCode::Char(c)));
    };
    // Nothing was looked for yet.
    line(&mut model, "keep 1");
    assert!(matches!(&model.mode, Mode::Law(p) if !p.ready && p.answer.starts_with("u shows")), "{:?}", model.mode);
    key(&mut model, KeyCode::Esc);

    key(&mut model, KeyCode::Char('u'));
    let laws: Vec<String> = model.customs().unwrap().list.iter().map(|c| c.law.text().to_owned()).collect();
    assert!(laws.len() >= 10, "{laws:?}");
    for (w, h) in [(200, 60), (164, 50), (120, 34), (100, 30), (80, 24), (60, 16)] {
        let screen = render(&model, w, h, &mut ViewState::default());
        assert!(screen.contains(&format!("UNWRITTEN LAWS {} kept for", laws.len())), "{w}×{h}\n{screen}");
        // A long one may be cut off at the border, with a sign that it is.
        let begins = |(i, law): &(usize, &String)| {
            screen.contains(&format!("{:>2}  {}", i + 1, law.chars().take(18).collect::<String>()))
        };
        let shown = laws.iter().enumerate().take_while(begins).count();
        assert!(shown >= if h > 16 { 5 } else { 2 }, "{shown} at {w}×{h}\n{screen}");
        assert!(shown == laws.len() || screen.contains(&format!("+{} more", laws.len() - shown)), "{screen}");
        assert!(screen.contains("stood") && screen.contains("20×"), "{w}×{h}\n{screen}");
    }

    // One of them, then all the others, and none twice.
    line(&mut model, "keep 2");
    assert!(matches!(&model.mode, Mode::Law(p) if p.answer == format!("lays down {}", laws[1])), "{:?}", model.mode);
    key(&mut model, KeyCode::Enter);
    line(&mut model, "keep 2");
    assert!(matches!(&model.mode, Mode::Law(p) if !p.ready && p.answer.contains("in force already")));
    key(&mut model, KeyCode::Esc);
    assert_eq!(model.laws.list()[0].law().text(), laws[1]);
    assert!(render(&model, 200, 60, &mut ViewState::default()).contains(&format!(" 2✓ {}", laws[1])));
    line(&mut model, "keep all");
    let rest = format!("lays down the {} that are not in force", laws.len() - 1);
    assert!(matches!(&model.mode, Mode::Law(p) if p.answer == rest), "{:?}", model.mode);
    key(&mut model, KeyCode::Enter);
    assert_eq!(model.laws.list().len(), laws.len());
    assert!(model.laws.list().iter().all(|w| w.times_broken() == 0), "the past has kept them");

    // While they are on display they are looked for again, but never under the hands of somebody who writes.
    let known = model.customs().unwrap().samples;
    let mut source = omni_collect::SyntheticSource::new(1);
    line(&mut model, "keep 3");
    (0..120).for_each(|_| drop(model.update(sample_of(&mut source))));
    assert_eq!(model.customs().unwrap().samples, known);
    key(&mut model, KeyCode::Esc);
    (0..60).for_each(|_| drop(model.update(sample_of(&mut source))));
    assert!(model.customs().unwrap().samples > known + 100);
    // Their limits have moved a little, but they still say the same: only what is new is laid down as well.
    let new = |model: &Model| {
        let in_force = |c: &&crate::app::customs::Custom| model.laws.list().iter().any(|w| w.law().resembles(&c.law));
        model.customs().unwrap().list.iter().filter(|c| !in_force(c)).count()
    };
    let (before, fresh) = (model.laws.list().len(), new(&model));
    assert!(fresh < 5, "{fresh}");
    line(&mut model, "keep all");
    key(&mut model, KeyCode::Enter);
    key(&mut model, KeyCode::Esc);
    assert_eq!((model.laws.list().len(), new(&model)), (before + fresh, 0));

    // Where there is no room for all of them, U goes on to the others, and in the end back to the first.
    let count = model.customs().unwrap().list.len();
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..count {
        let screen = render(&model, 60, 16, &mut ViewState::default());
        assert!(screen.contains("more: U"), "{screen}");
        let number = |l: &str| {
            l.trim_start_matches(['"', '│']).split_whitespace().next()?.trim_end_matches('✓').parse::<usize>().ok()
        };
        seen.extend(screen.lines().skip_while(|l| !l.contains("UNWRITTEN")).skip(2).filter_map(number));
        key(&mut model, KeyCode::Char('U'));
    }
    assert_eq!(seen, (1..=count).collect());
    assert_eq!(model.customs_from(), 0);
    key(&mut model, KeyCode::Char('u'));
    assert!(!render(&model, 164, 50, &mut ViewState::default()).contains("UNWRITTEN"));
}

fn sample_of(source: &mut omni_collect::SyntheticSource) -> Msg {
    Msg::Sample { snapshot: Box::new(omni_collect::Source::sample(source).unwrap()), recording: None }
}

#[test]
fn before_there_is_enough_to_go_by_the_panel_says_what_it_waits_for() {
    let mut model = demo_model(60);
    model.update(Msg::Key(KeyCode::Char('u').into()));
    let screen = render(&model, 164, 50, &mut ViewState::default());
    assert!(screen.contains("0 kept for 59s") && screen.contains("None yet"), "{screen}");
}

#[test]
fn a_question_mark_asks_the_past() {
    let mut model = demo_model(400);
    let mut ask = |text: &str| {
        model.update(Msg::Key(KeyCode::Char(':').into()));
        text.chars().for_each(|c| drop(model.update(Msg::Key(KeyCode::Char(c).into()))));
        let Mode::Law(prompt) = model.mode.clone() else { panic!() };
        model.update(Msg::Key(KeyCode::Enter.into()));
        model.update(Msg::Key(KeyCode::Esc.into()));
        (prompt, model.laws.list().last().map(|w| w.law().text().to_owned()))
    };
    let highest = {
        let mut source = omni_collect::SyntheticSource::new(42);
        let cpu = (0..400).map(|_| omni_collect::Source::sample(&mut source).unwrap().cpu.total);
        f64::from(cpu.fold(0.0, f32::max))
    };
    let (prompt, law) = ask("cpu < ?");
    let limit: f64 = law.as_deref().unwrap().strip_prefix("cpu < ").unwrap().parse().unwrap();
    assert!(prompt.ready && prompt.answer.contains("400 samples") && prompt.reading == law, "{prompt:?}");
    assert!(limit > highest && limit - 0.11 < highest, "{limit} for {highest}");
    // The answer reaches as far as time words do, and knows what it cannot say.
    let (_, law) = ask("cpu > 80 -> cpu < 50 within ?");
    assert_eq!(law.as_deref(), Some("cpu > 80 -> cpu < 50 within 17s"));
    // While somebody reads the answer, it changes. What was not read is not laid down.
    let mut model = demo_model(60);
    ":cpu < ?".chars().for_each(|c| drop(model.update(Msg::Key(KeyCode::Char(c).into()))));
    feed(&mut model, std::iter::once(97.0));
    model.update(Msg::Key(KeyCode::Enter.into()));
    let Mode::Law(prompt) = &model.mode else { panic!("{:?}", model.mode) };
    assert!(prompt.answer.starts_with("just moved: ") && prompt.reading.as_deref() == Some("cpu < 97.1"), "{prompt:?}");
    assert!(model.laws.list().is_empty());
    model.update(Msg::Key(KeyCode::Enter.into()));
    assert_eq!(model.laws.list()[0].law().text(), "cpu < 97.1");
    for (text, why) in [
        ("nobody > 5 -> cpu < ?", "puts this to the test"),
        ("cpu < 0 and mem < ?", "this was broken"),
        ("cpu + ? < 5", "a whole side"),
        ("cpu - mem < -?", "a whole side"),
        ("cpu > 5 -> cpu < 101 within ?", "whatever stands there, this was kept"),
        ("mem < 5GB and cpu < ?", "a percentage against an amount of memory"),
    ] {
        let (prompt, last) = ask(text);
        assert!(!prompt.ready && prompt.answer.contains(why), "{text}: {}", prompt.answer);
        assert_eq!(last, law);
    }
}

/// So many fictional machines, some of them in trouble.
fn many(count: usize, rounds: usize) -> crate::app::constellation::Constellation {
    use crate::app::constellation::{Constellation, Signal};
    use omni_collect::fleet::{Machine, News};
    let targets = (0..count).map(|i| format!("machine-{i}=demo:{i}+{}", i * 7 % 75).parse().unwrap());
    let machines: Vec<Machine> = targets.collect();
    let names: Vec<_> = machines.iter().map(|m| m.name.as_str().into()).collect();
    let law = format!("cpu@machine-0 > 60 -> cpu@machine-{} > 60 within 30s", count - 1);
    let laws = vec![crate::app::laws::read_among(&law, &names).unwrap()];
    let config = Config { theme_count: 4, ..Config::default() };
    let mut sky = Constellation::new(machines.iter().map(|m| m.name.as_str()), config, laws);
    let mut story = crate::headless::Story::of(&machines).unwrap();
    (0..rounds).for_each(|_| story.advance(&mut sky));
    if count > 2 {
        let why = "ssh: connect to host machine-2 port 22: Operation timed out".to_owned();
        sky.update(Signal::News(News::Gone { machine: 2, why, at: u64::MAX / 4, again: u64::MAX }));
    }
    sky
}

fn render_all(sky: &crate::app::constellation::Constellation, w: u16, h: u16, state: &mut ViewState) -> String {
    let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
    terminal.draw(|f| view_all(f, sky, &Theme::nebula(), ColorDepth::TrueColor, state)).unwrap();
    terminal.backend().to_string()
}

#[test]
fn several_machines_fit_on_every_screen_and_share_their_columns() {
    use crate::app::constellation::Signal;
    for count in [1, 2, 3, 5, 16, 40] {
        let mut sky = many(count, 170);
        for (w, h) in [(60, 16), (80, 24), (100, 30), (120, 36), (164, 50), (200, 60), (300, 90)] {
            let mut state = ViewState::default();
            let screen = render_all(&sky, w, h, &mut state);
            assert!(screen.contains("machine-0") && screen.contains("IN ORDER") && screen.contains("LAWS"), "{screen}");
            assert!(screen.contains("help") && screen.contains(&format!("{count} machine")), "{screen}");
            // What stands above each other happened at the same time: that goes for the law, too.
            let columns: Vec<_> = state.hit.charts.iter().map(|(r, ax)| (r.x, r.width, ax.latest)).collect();
            assert!(columns.len() >= 2 && columns.windows(2).all(|two| two[0] == two[1]), "{w}×{h}: {columns:?}");
            // Whoever is gone says why, wherever there is room for a line about it.
            if (3..=5).contains(&count) {
                assert!(screen.contains("✗") && screen.contains("connect to"), "{w}×{h}\n{screen}");
            }
        }
        // The one that is selected is always in sight.
        for _ in 0..count {
            sky.update(Signal::Key(KeyCode::Down.into()));
        }
        let screen = render_all(&sky, 60, 16, &mut ViewState::default());
        assert!(screen.contains(&format!("machine-{}", count - 1)), "{screen}");
    }
}

#[test]
fn a_click_leads_to_a_machine_and_a_click_on_a_chart_to_a_moment() {
    use crate::app::constellation::Signal;
    let mut sky = many(4, 120);
    let mut state = ViewState::default();
    render_all(&sky, 164, 50, &mut state);
    let click = |x, y| MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: x,
        row: y,
        modifiers: KeyModifiers::NONE,
    };
    let (chart, _) = state.hit.charts[1];
    let Some(Signal::Seek(round)) = state.hit_test_all(click(chart.right() - 11, chart.y)) else { panic!() };
    assert_eq!(round, 119 - 20);
    let (card, i) = state.hit.machines[1];
    let chosen = |state: &mut ViewState| state.hit_test_all(click(card.right() - 5, card.y + 1)).unwrap();
    assert!(matches!(chosen(&mut state), Signal::Choose(1)) && i == 1);
    sky.update(chosen(&mut state));
    assert_eq!((sky.selected, sky.focus), (1, None));
    sky.update(chosen(&mut state));
    assert_eq!(sky.focus, Some(1));
    // Seen from close by it still says who it is, and how to get back.
    let screen = render_all(&sky, 120, 36, &mut state);
    assert!(screen.contains("machine-1 (omni-demo)") && screen.contains("M all machines"), "{screen}");
    let narrow = render_all(&sky, 60, 16, &mut state);
    assert!(narrow.contains("M all machines") && narrow.contains("? help"), "{narrow}");
}

#[test]
fn nothing_a_machine_is_called_or_says_is_obeyed_by_the_terminal() {
    use crate::app::constellation::{Constellation, Signal};
    use omni_collect::fleet::{Fiction, News};
    let evil = "\x1b[31mRED\x1b]0;PWNED\x07\u{9b}2J\u{202e}\t";
    let mut fiction = Fiction::new(0, 1, 0);
    let mut host = fiction.host().clone();
    (host.hostname, host.os) = (evil.into(), evil.into());
    let mut sky = Constellation::new(["a"], Config::default(), Vec::new());
    let kind = omni_collect::SourceKind::Remote;
    sky.update(Signal::News(News::Here { machine: 0, at: 1, host: Box::new(host), kind }));
    for round in 0..40 {
        let asked = 1_000_000 + round * 1_000;
        sky.update(Signal::News(News::Round { round, asked, wall: asked }));
        let (_, mut snapshot) = fiction.answer(asked);
        snapshot.processes.iter_mut().for_each(|p| p.name = evil.into());
        snapshot.cpu.total = if round == 35 { 99.0 } else { 5.0 };
        let (between, snapshot) = ((asked, asked + 1), Box::new(snapshot));
        sky.update(Signal::News(News::Answer { machine: 0, round, between, bytes: 1, snapshot }));
    }
    let mut seen = 0;
    for (w, h) in [(60, 16), (120, 36), (200, 60)] {
        for depth in [ColorDepth::TrueColor, ColorDepth::Ansi256, ColorDepth::Monochrome] {
            for below in [false, true] {
                sky.update(Signal::Key(KeyCode::Char(if below { '1' } else { 'M' }).into()));
                assert_eq!(sky.focus.is_some(), below);
                let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
                terminal.draw(|f| view_all(f, &sky, &Theme::nebula(), depth, &mut ViewState::default())).unwrap();
                for cell in &terminal.backend().buffer().content {
                    assert!(!cell.symbol().chars().any(|c| c.is_control() || c == '\u{202e}'), "{cell:?}");
                }
                seen += usize::from(terminal.backend().to_string().contains("PWNED"));
            }
        }
        sky.update(Signal::Key(KeyCode::Char('M').into()));
    }
    assert!(seen > 9, "the letters are still there: {seen}");
}

#[test]
fn machines_can_be_told_apart_on_a_small_screen_and_the_past_is_not_the_present() {
    use crate::app::constellation::{Constellation, Signal};
    use omni_collect::fleet::Machine;
    let machines: Vec<Machine> =
        (1..=4).map(|i| format!("데이터베이스-서버-서울-{i}=demo:{i}").parse().unwrap()).collect();
    let mut sky = Constellation::new(machines.iter().map(|m| m.name.as_str()), Config::default(), Vec::new());
    let mut story = crate::headless::Story::of(&machines).unwrap();
    (0..90).for_each(|_| story.advance(&mut sky));
    for (w, h) in [(60, 16), (80, 24), (120, 36), (160, 50)] {
        let screen = render_all(&sky, w, h, &mut ViewState::default()).replace(' ', "");
        for i in 1..=4 {
            assert!(screen.contains(&format!("-{i}")), "{w}×{h}, {i}\n{screen}");
        }
        // All of what the keys do can be read, however little room there is.
        sky.update(Signal::Key(KeyCode::Char('?').into()));
        let help = render_all(&sky, w, h, &mut ViewState::default());
        assert!(
            help.contains("interval, theme, quit") && help.contains(if w < 72 { "one for each " } else { "repeals " })
        );
        sky.update(Signal::Key(KeyCode::Char('?').into()));
    }
    // One that is lost says so, and that what is known of it is old. But at an earlier moment it was there.
    let why = "Connection reset by peer".to_owned();
    let (at, again) = (sky.time_of(89).unwrap() + 500, u64::MAX);
    sky.update(Signal::News(omni_collect::News::Gone { machine: 0, why, at, again }));
    let screen = render_all(&sky, 160, 50, &mut ViewState::default());
    assert!(screen.contains("reset by peer · again") && screen.contains("last heard of 0s ago"), "{screen}");
    sky.update(Signal::Key(KeyCode::Left.into()));
    let screen = render_all(&sky, 160, 50, &mut ViewState::default());
    assert!(!screen.contains("again in") && !screen.contains("last heard of"), "{screen}");
}

#[test]
fn a_hole_in_a_chart_is_not_bridged() {
    let mut buf = Buffer::empty(Rect::new(0, 0, 20, 4));
    let theme = Theme::nebula();
    let cs = widgets::ChartStyle { lo: 0.0, hi: 100.0, gradient: &theme.cpu, inverted: false, grid: &[] };
    let ax = TimeAxis { latest: 39, cursor: None, zoom: 0 };
    let dot = |i: u64| (!(10..30).contains(&i)).then(|| omni_core::pyramid::Extent::from(100.0));
    let area = buf.area;
    widgets::area_chart(&mut buf, area, dot, cs, ax, std::iter::empty(), &theme, &mut Scratch::default());
    for x in 0..20 {
        let empty = (0..4).all(|y| buf[(x, y)].symbol() == " ");
        assert_eq!(empty, (5..15).contains(&x), "column {x}");
    }
}

/// The demo with the map unfolded, and a build under way `back` samples ago.
fn mapped(back: u64) -> Model {
    let mut model = demo_model(600);
    model.update(Msg::Key(KeyCode::Char('a').into()));
    let last = model.history.latest_seq().unwrap();
    model.update(Msg::Seek(last - back));
    model
}

#[test]
fn the_map_shows_who_works_and_how_high_at_every_size() {
    let model = mapped(36);
    for (w, h) in [(200, 60), (164, 50), (120, 34), (80, 24), (60, 16)] {
        let mut state = ViewState::default();
        let screen = render(&model, w, h, &mut state);
        for name in ["ATLAS 14 programs, 13 ranges", "rustc", "cargo", "rust-analyzer", "a table"] {
            assert!(screen.contains(name), "{name} at {w}×{h}\n{screen}");
        }
        assert!(!screen.contains("PROCESSES") && screen.contains("CPU"), "{screen}");
        assert_eq!(screen.contains("rustc 806%"), h >= 24, "{screen}");
        assert_eq!(screen.contains("MOVE TOGETHER  1 of 91 pairs"), w >= 120, "{screen}");
        // Every program can be clicked, and no name covers another.
        let atlas = model.atlas().unwrap();
        assert!((0..atlas.summits.len()).all(|i| state.hit.summits.iter().any(|(_, s)| *s == i)));
        for (i, (a, _)) in state.hit.summits.iter().enumerate() {
            for (b, _) in &state.hit.summits[..i] {
                assert!(a.width * b.width == 1 || !a.intersects(*b), "{a} and {b} at {w}×{h}\n{screen}");
            }
        }
    }
    let quiet = render(&mapped(20), 164, 50, &mut ViewState::default());
    assert!(!quiet.contains("rustc 806%") && quiet.contains("· rustc"), "{quiet}");
}

#[test]
fn a_click_on_the_map_selects_a_program_and_its_largest_process() {
    let mut model = mapped(36);
    let mut state = ViewState::default();
    let screen = render(&model, 164, 50, &mut state);
    let rustc = model.atlas().unwrap().find("rustc").unwrap();
    for spot in state.hit.summits.iter().filter(|(_, i)| *i == rustc).map(|(r, _)| *r).collect::<Vec<_>>() {
        model.update(Msg::Key(KeyCode::Char('G').into()));
        assert_ne!(model.summit(), Some(rustc));
        let click = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: spot.x,
            row: spot.y,
            modifiers: KeyModifiers::NONE,
        };
        model.update(state.hit_test(click).unwrap());
        assert_eq!(model.summit(), Some(rustc), "{screen}");
    }
    let shown = model.shown().unwrap();
    let selected = shown.processes.iter().find(|p| Some(p.key()) == model.procs.selected()).unwrap();
    let largest = shown.processes.iter().filter(|p| &*p.name == "rustc").map(|p| p.cpu).fold(0.0, f32::max);
    assert_eq!((&*selected.name, selected.cpu), ("rustc", largest));
    let screen = render(&model, 164, 50, &mut ViewState::default());
    assert!(screen.contains("◆") && screen.contains("1.00 cargo  kin") && !screen.contains("no partner"), "{screen}");
    let narrow = render(&model, 80, 24, &mut ViewState::default());
    assert!(narrow.contains("rustc 806%  with 1.00 cargo"), "{narrow}");
    model.update(Msg::SelectSummit(99));
    assert_eq!(model.summit(), Some(rustc), "there is no such program");
}

#[test]
fn the_map_can_be_read_without_colour() {
    let model = mapped(36);
    let mut terminal = Terminal::new(TestBackend::new(164, 50)).unwrap();
    let mut state = ViewState::default();
    terminal.draw(|f| view(f, &model, &Theme::ember(), ColorDepth::Monochrome, &mut state)).unwrap();
    let screen = terminal.backend().to_string();
    // Contour lines crowd where it is steep: rows with the mountain have many more dots than those with a hill.
    let dots = |name: &str| {
        let line = screen.lines().skip(20).find(|l| l.contains(name)).unwrap();
        line.chars().filter(|c| ('\u{2801}'..='\u{28ff}').contains(c)).count()
    };
    assert!(dots("▲ rustc 806%") > 2 * dots("firefox"), "{screen}");
    assert!(screen.contains("▲ firefox") && screen.contains("· python3"), "at work, and not\n{screen}");
}

#[test]
fn contour_lines_run_where_the_ground_has_their_height() {
    let model = mapped(36);
    let mut atlas = model.atlas().unwrap().clone();
    atlas.summits.truncate(1);
    atlas.ties.clear();
    atlas.summits[0].at = (1.3, 0.5);
    let (cols, rows) = (130, 50);
    let land = atlas::Land::new(&atlas, &[3.0], cols, rows);
    let highest = land.corners.iter().copied().fold(0.0, f64::max);
    assert!((highest - 3.0).abs() < 0.02, "a summit is as high as it should be: {highest}");
    let mut canvas = omni_core::BrailleCanvas::new(cols, rows);
    (0..rows).for_each(|row| (0..cols).for_each(|col| land.trace(col, row, &[1.0], &mut canvas)));
    // 3·(1 − ρ²)² = 1 is a circle, which the picture stretches to an ellipse.
    let radius = atlas.apart * atlas::FOOT * (1.0 - (1.0f64 / 3.0).sqrt()).sqrt();
    let dots = (0..rows * 4).flat_map(|y| (0..cols * 2).map(move |x| (x, y))).filter(|(x, y)| canvas.get(*x, *y));
    let mut count = 0;
    for (x, y) in dots {
        let at =
            |v: usize, dots: usize, size: f64| v as f64 / dots as f64 * (size + 2.0 * atlas::MARGIN) - atlas::MARGIN;
        let away = (at(x, cols * 2, 2.6) - 1.3).hypot(at(y, rows * 4, 1.0) - 0.5);
        assert!((away - radius).abs() < 0.012, "{x}, {y}: {away}, not {radius}");
        count += 1;
    }
    assert!(count > 60, "all around: {count}");
}

#[test]
fn only_those_that_move_together_have_a_colour_of_their_own() {
    let model = mapped(36);
    let atlas = model.atlas().unwrap();
    let theme = Theme::nebula();
    let mut terminal = Terminal::new(TestBackend::new(200, 60)).unwrap();
    let mut state = ViewState::default();
    terminal.draw(|f| view(f, &model, &theme, ColorDepth::TrueColor, &mut state)).unwrap();
    // Bare ground is as blue as the border; a range has a hue that is further away from grey.
    let hue = |i: usize| {
        let (spot, _) = state.hit.summits.iter().find(|(_, s)| *s == i).unwrap();
        match terminal.backend().buffer()[(spot.x - 1, spot.y)].bg {
            Color::Rgb(r, g, b) => i32::from(r.max(g).max(b)) - i32::from(r.min(g).min(b)),
            _ => 0,
        }
    };
    let [rustc, cargo, analyzer] = ["rustc", "cargo", "rust-analyzer"].map(|name| hue(atlas.find(name).unwrap()));
    assert!(rustc.min(cargo) > analyzer + 20, "{rustc} {cargo} {analyzer}");
}

/// A machine of which only these programs are known: how much each of them uses at every sample.
fn busy_with(samples: usize, programs: usize, cpu: impl Fn(usize, usize) -> f32) -> Model {
    let mut source = SyntheticSource::new(1);
    let mut model = Model::new(source.host().clone(), source.kind(), &Config::default());
    for t in 0..samples {
        let mut s = source.sample().unwrap();
        let one = s.processes[0].clone();
        let program = |i: usize| omni_collect::ProcessSample {
            pid: 100 + i as u32,
            name: format!("p{i}").into(),
            cpu: cpu(i, t),
            ..one.clone()
        };
        s.processes = (0..programs).map(program).collect();
        model.update(Msg::Sample { snapshot: Box::new(s), recording: None });
    }
    model
}

#[test]
fn what_is_drawn_beside_the_map_ends_with_the_moment_on_display() {
    // Two that work together for two thirds of the time, and then never again.
    let work = |t: usize| if t < 400 { (omni_core::rng::fbm(9, t as f64 / 3.0, 2) * 100.0) as f32 } else { 0.0 };
    let mut model = busy_with(600, 3, |i, t| if i < 2 { work(t) } else { (t * 7 % 31) as f32 });
    model.update(Msg::Key(KeyCode::Char('a').into()));
    let p0 = model.atlas().unwrap().find("p0").unwrap();
    model.update(Msg::SelectSummit(p0));
    let bars = |model: &Model| {
        let screen = render(model, 164, 50, &mut ViewState::default());
        let at = screen.lines().position(|l| l.contains("at work, at most")).unwrap();
        let line: String = screen.lines().nth(at + 1).unwrap().chars().skip(125).collect();
        line.chars().filter(|c| ('▂'..='█').contains(c)).count()
    };
    assert_eq!(bars(&model), 0, "nothing has happened for a long time");
    model.update(Msg::Seek(390));
    assert!(bars(&model) > 20, "{}", render(&model, 164, 50, &mut ViewState::default()));
}

#[test]
fn whoever_is_selected_on_the_map_is_marked_even_in_a_crowd() {
    // Four groups of six that do the same: in a small window some of them share a cell.
    let work = |i: usize, t: usize| (omni_core::rng::fbm(i as u64 % 4, t as f64 / 3.0, 2) * 100.0) as f32;
    let mut model = busy_with(300, 24, work);
    model.update(Msg::Key(KeyCode::Char('a').into()));
    let count = model.atlas().unwrap().summits.len();
    assert_eq!(count, 24);
    for i in 0..count {
        model.update(Msg::SelectSummit(i));
        let mut state = ViewState::default();
        let screen = render(&model, 60, 16, &mut state);
        assert_eq!(screen.lines().skip(5).filter(|l| l.contains('◆')).count(), 1, "{screen}");
        // Whoever clicks on the mark means the one it stands for.
        let (spot, _) = state.hit.summits.iter().find(|(_, s)| *s == i).unwrap();
        let click = MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: spot.x,
            row: spot.y,
            modifiers: KeyModifiers::NONE,
        };
        assert!(matches!(state.hit_test(click), Some(Msg::SelectSummit(s)) if s == i));
        let wheel = MouseEvent { kind: MouseEventKind::ScrollDown, ..click };
        assert!(matches!(state.hit_test(wheel), Some(Msg::Scroll(1))));
    }
}

#[test]
fn whoever_waits_for_the_map_is_told_how_long() {
    let mut model = demo_model(100);
    model.update(Msg::Key(KeyCode::Char('a').into()));
    let screen = render(&model, 60, 16, &mut ViewState::default());
    assert!(screen.contains("The land is still rising.") && screen.contains("100 of the 120 samples a map takes."));
}

#[test]
fn a_saddle_is_open_the_way_its_middle_lies() {
    // High in the upper left and the lower right, and half as high in the middle.
    let land = atlas::Land { cols: 1, corners: vec![3.0, 0.0, 0.0, 3.0], whose: vec![0; 4] };
    let dots = |level: f64| {
        let mut canvas = omni_core::BrailleCanvas::new(1, 1);
        land.trace(0, 0, &[level], &mut canvas);
        (0..4).flat_map(|y| (0..2).map(move |x| (x, y))).filter(|(x, y)| canvas.get(*x, *y)).collect::<Vec<_>>()
    };
    assert_eq!(dots(1.0), [(1, 0), (0, 3)], "the low corners are cut off, the high ones joined");
    assert_eq!(dots(2.0), [(1, 0), (0, 1)], "a high corner is cut off by itself");
}

#[test]
fn the_light_comes_from_the_upper_left() {
    let model = mapped(36);
    let rustc = model.atlas().unwrap().find("rustc").unwrap();
    for theme in Theme::all() {
        let mut terminal = Terminal::new(TestBackend::new(164, 50)).unwrap();
        let mut state = ViewState::default();
        terminal.draw(|f| view(f, &model, &theme, ColorDepth::TrueColor, &mut state)).unwrap();
        let (spot, _) = state.hit.summits.iter().find(|(_, i)| *i == rustc).unwrap();
        let light = |x: u16, y: u16| match terminal.backend().buffer()[(x, y)].bg {
            Color::Rgb(r, g, b) => u32::from(r) + u32::from(g) + u32::from(b),
            other => panic!("{other:?}"),
        };
        let (lit, dark) = (light(spot.x - 6, spot.y - 2), light(spot.x + 6, spot.y + 2));
        assert!(lit > dark, "{}: {lit} and {dark}", theme.name);
    }
}

#[test]
fn a_ridge_joins_those_that_move_together() {
    let model = mapped(36);
    let atlas = model.atlas().unwrap();
    let [a, b] = ["rustc", "cargo"].map(|name| atlas.find(name).unwrap());
    let mut far = atlas.clone();
    far.summits.iter_mut().for_each(|s| s.at = (0.0, 1.0));
    (far.summits[a].at, far.summits[b].at) = ((0.6, 0.5), (2.0, 0.5));
    let heights: Vec<f64> = (0..far.summits.len()).map(|i| if i == a || i == b { 4.0 } else { 0.0 }).collect();
    let middle = |atlas: &crate::app::atlas::Atlas| {
        let land = atlas::Land::new(atlas, &heights, 100, 40);
        land.cell(50, 20).iter().copied().fold(0.0, f64::max)
    };
    assert!(middle(&far) > 3.0, "{}", middle(&far));
    far.ties.clear();
    assert_eq!(middle(&far), 0.0);
}

#[test]
fn the_ground_never_swallows_what_is_written_on_it() {
    // As the Web Content Accessibility Guidelines measure it; 4.5 is what they ask for text.
    // What a terminal with 256 colours makes of a colour.
    let coarse = |colour: Rgb| {
        let i = super::theme::to_ansi256(colour);
        let step = |v: u8| if v == 0 { 0 } else { 55 + 40 * v };
        match i {
            232.. => Rgb(8 + 10 * (i - 232), 8 + 10 * (i - 232), 8 + 10 * (i - 232)),
            _ => Rgb(step((i - 16) / 36), step((i - 16) / 6 % 6), step((i - 16) % 6)),
        }
    };
    let light = |Rgb(r, g, b): Rgb| {
        let part = |v: u8| {
            let v = f64::from(v) / 255.0;
            if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
        };
        0.2126 * part(r) + 0.7152 * part(g) + 0.0722 * part(b) + 0.05
    };
    for theme in Theme::all() {
        for range in std::iter::once(None).chain((0..24).map(Some)) {
            for height in [0.1, 0.3, 0.5, 0.7, 0.9, 1.0] {
                for slope in [-1.0, 0.0, 1.0] {
                    let ground = atlas::ground(&theme, range, height, slope);
                    for (text, ground) in [(theme.text, ground), (coarse(theme.text), coarse(ground))] {
                        let ratio = light(text).max(light(ground)) / light(text).min(light(ground));
                        assert!(ratio >= 4.5, "{} {range:?} {height} {slope}: {ratio:.2}", theme.name);
                    }
                }
            }
        }
    }
}

/// The demo with a job of eight minutes that has twenty-five for it.
fn with_errand(samples: usize) -> Model {
    let errand = Errand { takes_ms: 480_000, within_ms: 1_500_000, whole: false };
    let lull = Lull::new(errand, Habits::new(&errand), None);
    let config = Config { theme_count: 4, lull: Some(lull), ..Config::default() };
    let mut source = SyntheticSource::new(42);
    let mut model = Model::new(source.host().clone(), source.kind(), &config);
    for _ in 0..samples {
        model.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
    }
    model
}

#[test]
fn the_sea_rises_until_the_deadline() {
    let model = with_errand(320);
    let screen = render(&model, 164, 50, &mut ViewState::default());
    // Without the quotation mark that the backend puts before every line.
    let rows: Vec<Vec<char>> = screen.lines().map(|l| l.chars().skip(1).collect()).collect();
    let top = screen.lines().position(|l| l.contains("LULL")).unwrap() + 3;
    let left = rows[top - 3].iter().position(|c| *c == 'L').unwrap() + 3;
    let bottom = screen.lines().position(|l| l.contains("09:25:00")).unwrap();
    let depth = |x: usize| (top..bottom).filter(|y| rows[*y][x] == '░').count();
    let sea: Vec<usize> = (left..162).map(depth).skip_while(|deep| *deep == 0).collect();
    let end = sea.iter().rposition(|deep| *deep > 0).unwrap();
    // It begins low, never falls much on the way, and covers everything at the end.
    assert!(end > 25 && sea[0] <= (bottom - top) / 2 && sea[end] == bottom - top, "{sea:?}\n{screen}");
    assert!(sea[..=end].windows(2).all(|w| w[1] + 2 >= w[0]), "{sea:?}");
    // What was: columns where it ran, and hatching where it rested.
    let past: String = rows[bottom - 1][left..].iter().collect();
    assert!(past.contains('█') && past.contains('┊'), "{screen}");
    assert!(screen.contains("while it ran") && screen.contains("to spare"));
}

#[test]
fn a_job_has_its_panel_at_every_size_and_r_puts_it_away() {
    let mut model = with_errand(200);
    for (width, height) in [(60, 16), (80, 24), (120, 36), (164, 50), (200, 60)] {
        let screen = render(&model, width, height, &mut ViewState::default());
        assert!(screen.contains("LULL") && screen.contains("of 8m 00s"), "{width}x{height}\n{screen}");
    }
    model.update(Msg::Key(KeyCode::Char('r').into()));
    assert!(!render(&model, 164, 50, &mut ViewState::default()).contains("LULL"));
    model.update(Msg::Key(KeyCode::Char('a').into()));
    model.update(Msg::Key(KeyCode::Char('r').into()));
    assert!(model.atlas().is_none() && render(&model, 164, 50, &mut ViewState::default()).contains("LULL"));
    // Without a job the key says how to give omni one.
    let mut model = demo_model(3);
    model.update(Msg::Key(KeyCode::Char('r').into()));
    assert!(model.flash.is_some_and(|f| f.text.contains("--lull")));
}

#[test]
fn what_becomes_of_a_job_is_told_on_the_screen() {
    let errand = Errand { takes_ms: 60_000, within_ms: 60_000, whole: false };
    let lull = Lull::new(errand, Habits::new(&errand), Some("backup --all".into()));
    let config = Config { theme_count: 4, lull: Some(lull), ..Config::default() };
    let mut source = SyntheticSource::new(42);
    let mut model = Model::new(source.host().clone(), source.kind(), &config);
    let mut step = |news: Option<News>| {
        model.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
        if let Some(news) = news {
            model.update(Msg::Job(news, 0));
        }
        render(&model, 164, 50, &mut ViewState::default())
    };
    assert!(step(None).contains("begins"));
    assert!(step(Some(News::Began(ProcessKey { pid: 9, start_time: 9 }))).contains("Job begun"));
    let screen = step(Some(News::Said("41 of 99 files".into())));
    assert!(screen.contains("41 of 99 files") && screen.contains("no time to spare"), "{screen}");
    assert!(screen.contains("backup --all"));
    let screen = step(Some(News::Ended(2)));
    assert!(screen.contains("✗ done after") && screen.contains("Job ended with status 2"), "{screen}");
}

#[test]
fn a_law_in_the_making_shows_what_would_break_it() {
    let mut model = demo_model(60);
    let key = |model: &mut Model, c: char| drop(model.update(Msg::Key(KeyCode::Char(c).into())));
    ":cpu > 80 for 10s -> cpu < 50 within 1m".chars().for_each(|c| key(&mut model, c));
    for (w, h) in [(60, 16), (80, 24), (164, 50)] {
        let screen = render(&model, w, h, &mut ViewState::default());
        for words in [
            "it would be broken by this",
            "cpu  90% for 1m 11s",
            "80%",
            "50%",
            " for 10s ",
            " within 1m ",
            "▲ broken here",
        ] {
            assert!(screen.contains(words), "{words} at {w}×{h}:\n{screen}");
        }
        // The moment that counts is where one stretch ends and the other begins.
        let below = screen.lines().find(|l| l.contains("▲ broken here")).unwrap();
        let here = below[..below.find("▲ broken here").unwrap()].chars().count();
        let bracket = screen.lines().find(|l| l.contains(" within 1m ")).unwrap();
        let ends: Vec<usize> =
            bracket.chars().enumerate().filter(|(_, c)| "╰┴╯".contains(*c)).map(|(i, _)| i).collect();
        assert!(ends.contains(&here), "{ends:?}\n{screen}");
    }
    // Nothing is above a hundred.
    model.update(Msg::Key(ratatui::crossterm::event::KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL)));
    "cpu <= 100".chars().for_each(|c| key(&mut model, c));
    let screen = render(&model, 80, 24, &mut ViewState::default());
    assert!(
        screen.contains("nothing can break it, looked at every 1s") && screen.contains("avg(cpu, 30s)"),
        "{screen}"
    );
}

#[test]
fn a_break_is_explained_by_the_fewest_samples() {
    let mut model = Model::new(HostInfo::default(), SourceKind::Live, &Config::default());
    let key = |model: &mut Model, code: KeyCode| drop(model.update(Msg::Key(code.into())));
    key(&mut model, KeyCode::Char('y'));
    assert!(model.flash.as_ref().unwrap().text.starts_with("no laws yet"));
    model.laws.add(omni_core::Law::parse("cpu > 80 -> cpu < 50 within 3s").unwrap(), &model.history);
    let feed = |model: &mut Model, range: std::ops::Range<u64>| {
        for t in range {
            // From 20 to 30, and from 50 to 60, it is busy; the second time a little more.
            let total = if (20..30).contains(&t) {
                90.0
            } else if (50..60).contains(&t) {
                99.0
            } else {
                5.0
            };
            let snapshot = Snapshot {
                timestamp_ms: 1_000_000 + t * 1_000,
                cpu: omni_collect::model::CpuSample { total, ..Default::default() },
                ..Snapshot::default()
            };
            model.update(Msg::Sample { snapshot: Box::new(snapshot), recording: None });
        }
    };
    feed(&mut model, 0..10);
    key(&mut model, KeyCode::Char('y'));
    assert_eq!(model.flash.as_ref().unwrap().text, "no law was broken");
    feed(&mut model, 10..70);
    key(&mut model, KeyCode::Char('y'));
    let proof = model.proof.clone().unwrap();
    // Three seconds, and the sample that shows they are over.
    assert_eq!((proof.samples.end - proof.samples.start, proof.scene.lanes[0].values[0]), (5, 99.0));
    for (w, h) in [(60, 24), (80, 24), (164, 50)] {
        let screen = render(&model, w, h, &mut ViewState::default());
        assert!(screen.contains("WHY law 1 was broken") && screen.contains("5 samples show it"), "{screen}");
        assert!(screen.contains("cpu  99% for 4s") && screen.contains("broken here"), "{screen}");
    }
    // Without room for a picture it is said in words.
    let screen = render(&model, 60, 16, &mut ViewState::default());
    assert!(screen.contains("cpu > 80 ->") && screen.contains("5 samples show it"), "{screen}");
    // Asked about the time before, it is the break before.
    key(&mut model, KeyCode::Char('y'));
    assert_eq!(model.side(), Side::Inspector);
    model.update(Msg::Seek(40));
    key(&mut model, KeyCode::Char('y'));
    let proof = model.proof.clone().unwrap();
    assert_eq!(proof.scene.lanes[0].values[0], 90.0);
    assert!(proof.samples.start >= 20 && proof.samples.end <= 31);
    model.update(Msg::Seek(3));
    key(&mut model, KeyCode::Char('y'));
    key(&mut model, KeyCode::Char('y'));
    assert_eq!(model.flash.as_ref().unwrap().text, "no law was broken up to here");
}

#[test]
fn a_story_in_plain_text_keeps_its_arrow_and_its_letters() {
    use crate::app::story::{Breaking, imagine};
    let told = |text: &str| {
        let law = crate::app::laws::read(text).unwrap();
        let Breaking::So(scene) = imagine(&law, 8, 1_000) else { panic!("{text}") };
        story::plain(&scene, 74)
    };
    let text = told("avg(cpu, 1m) < 50");
    assert!(text.contains("broken here ▲\n") || text.contains("broken here ▲  1m 00s"), "{text}");
    assert!(told("한글 < 5").contains("한글  "));
}

/// The demo, far enough on for its rhythm to show, with its past as land.
fn landscape() -> Model {
    let mut model = demo_model(1_500);
    model.update(Msg::Key(KeyCode::Char('o').into()));
    model
}

/// The light of a colour on the screen, if it is one that no terminal changes.
fn light(colour: Color) -> Option<Light> {
    match colour {
        Color::Rgb(r, g, b) => Some(from_srgb([r, g, b])),
        Color::Indexed(i) => super::theme::from_ansi256(i).map(|c| from_srgb([c.0, c.1, c.2])),
        _ => None,
    }
}

/// How a part of the screen looks from a distance, where only its mean light is left, in OKLab.
fn from_afar(buf: &Buffer, family: Family, r: Rect) -> Light {
    let (wide, high) = family.grid();
    let mean = |cell: &ratatui::buffer::Cell| {
        let dots = family.pattern(cell.symbol().chars().next().unwrap_or(' ')).unwrap_or(0).count_ones();
        let part = f64::from(dots) / (wide * high) as f64;
        light(cell.bg).unwrap_or(Light::ZERO).towards(light(cell.fg).unwrap_or(Light::ZERO), part)
    };
    let cells = r.positions().map(|at| mean(&buf[at]));
    oklab(cells.fold(Light::ZERO, |sum, light| sum + light) / f64::from(r.area()))
}

/// Asserts that every letter and digit stands out against what is behind it.
fn assert_legible(buf: &Buffer, theme: &Theme) {
    let bright = |c: Color| Some(light(c)?.dot(omni_maths::space::vec3(0.2126, 0.7152, 0.0722)) + 0.05);
    let faint = [theme.muted.color(), Color::Indexed(super::theme::to_ansi256(theme.muted))];
    let written = |c: &&ratatui::buffer::Cell| c.symbol().chars().all(|c| c.is_ascii_alphanumeric());
    for cell in buf.content.iter().filter(written).filter(|cell| !faint.contains(&cell.fg)) {
        let Some((ink, paper)) = bright(cell.fg).zip(bright(cell.bg)) else { continue };
        assert!(ink.max(paper) / ink.min(paper) > 3.0, "{} {cell:?}", theme.name);
    }
}

#[test]
fn the_past_is_land_in_every_theme_size_and_depth_and_what_is_written_on_it_can_be_read() {
    let mut model = landscape();
    let themes = Theme::all();
    for (i, (w, h)) in [(200, 60), (120, 36), (80, 24), (60, 16)].into_iter().enumerate() {
        for theme in &themes {
            let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
            let mut state = ViewState::default();
            terminal.draw(|f| view(f, &model, theme, ColorDepth::TrueColor, &mut state)).unwrap();
            let screen = terminal.backend().to_string();
            assert!(screen.contains("CPU · each row 1m 15s, its own rhythm"), "{w}×{h}\n{screen}");
            assert!(screen.contains("now "), "{w}×{h}\n{screen}");
            let shades: std::collections::HashSet<Color> =
                terminal.backend().buffer().content.iter().map(|c| c.bg).collect();
            assert!(shades.len() > 100, "{} {w}×{h}: a picture has more than {} shades", theme.name, shades.len());
            assert_legible(terminal.backend().buffer(), theme);
        }
        // With 256 colours, without any, and with letters alone it is still a picture, and only where there is land.
        for (family, depth) in [
            (Family::Letters, ColorDepth::Monochrome),
            (Family::Quadrant, ColorDepth::Monochrome),
            (Family::Braille, ColorDepth::Ansi256),
            (Family::Quadrant, ColorDepth::Ansi256),
        ] {
            let theme = &themes[i];
            let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
            let mut state = ViewState::with(family);
            terminal.draw(|f| view(f, &model, theme, depth, &mut state)).unwrap();
            let buf = terminal.backend().buffer();
            assert_legible(buf, theme);
            let on_land = |x: u16, y: u16| state.easel.pick(x, y).is_some();
            let outside =
                |x: u16, y: u16| (x.saturating_sub(2)..=x + 2).all(|x| (y - 2..=y + 2).all(|y| !on_land(x, y)));
            let body: Vec<(u16, u16)> = (3..h - 2).flat_map(|y| (1..w - 1).map(move |x| (x, y))).collect();
            let drawn = |(x, y): (u16, u16)| !buf[(x, y)].symbol().trim().is_empty();
            if depth == ColorDepth::Monochrome {
                let lines = body.iter().filter(|(x, y)| on_land(*x, *y) && drawn((*x, *y))).count();
                assert!(lines > usize::from(w), "{family:?} {w}×{h}: {lines} cells of lines\n{}", terminal.backend());
                let written = |y: u16| (0..w).any(|x| buf[(x, y)].symbol().chars().all(|c| c.is_ascii_alphanumeric()));
                for (x, y) in body.iter().filter(|(x, y)| outside(*x, *y) && !written(*y)) {
                    assert!(!drawn((*x, *y)), "ink in the sky at {x}, {y}\n{}", terminal.backend());
                }
            } else {
                // From a distance it is the picture that a better terminal shows, only brighter: what is light there is light
                // here, and what is dark is dark.
                let mut best = Terminal::new(TestBackend::new(w, h)).unwrap();
                best.draw(|f| view(f, &model, theme, ColorDepth::TrueColor, &mut ViewState::with(family))).unwrap();
                let blocks = (3..h - 6).step_by(4).flat_map(|y| (1..w - 9).step_by(8).map(move |x| (x, y)));
                let pairs: Vec<(f64, f64)> = blocks
                    .map(|(x, y)| Rect::new(x, y, 8, 4))
                    .map(|r| (from_afar(buf, family, r).x, from_afar(best.backend().buffer(), family, r).x))
                    .collect();
                let mean = |of: fn(&(f64, f64)) -> f64| pairs.iter().map(of).sum::<f64>() / pairs.len() as f64;
                let (here, there) = (mean(|p| p.0), mean(|p| p.1));
                let sum = |of: &dyn Fn(f64, f64) -> f64| pairs.iter().map(|p| of(p.0 - here, p.1 - there)).sum::<f64>();
                let alike = sum(&|a, b| a * b) / (sum(&|a, _| a * a) * sum(&|_, b| b * b)).sqrt();
                assert!(alike > 0.95, "{} {family:?} {w}×{h}: {alike}", theme.name);
            }
        }
    }
    // Before there is a past there is no land, and that is said.
    for (samples, land) in [(1, false), (5, false), (6, true), (9, true), (40, true)] {
        model = demo_model(samples);
        model.update(Msg::Key(KeyCode::Char('o').into()));
        let mut state = ViewState::default();
        let screen = render(&model, 80, 24, &mut state);
        assert_eq!(screen.contains(&format!("the land rises with sample 6 · {samples} so far")), !land, "{screen}");
        let picked =
            (0..80).flat_map(|x| (2..23).map(move |y| (x, y))).filter(|(x, y)| state.easel.pick(*x, *y).is_some());
        assert_eq!(picked.count() > 0, land, "{samples} samples");
        let rows = model.overlook().unwrap().field().map_or(0, |field| field.size.1);
        // As many rows as there is something in, and no fewer than make land.
        assert_eq!(rows, if land { samples.div_ceil(model.overlook().unwrap().field().unwrap().fold) } else { 0 });
        assert_eq!(rows >= 2, land, "{rows} rows are no land");
        assert_eq!(screen.contains(&format!("{rows} rows, {samples}s ")), land, "{screen}");
    }
}

#[test]
fn a_summit_bears_the_name_of_the_program_that_did_the_most_there() {
    // Regression: a compiler of twelve processes lost against one busy editor.
    let used = |p: &omni_collect::ProcessSample, memory: bool| if memory { p.memory as f64 } else { f64::from(p.cpu) };
    let mut told = std::collections::HashSet::new();
    for (samples, memory) in [(100, false), (1_500, false), (1_200, true)] {
        let mut model = demo_model(samples);
        model.update(Msg::Key(KeyCode::Char('o').into()));
        if memory {
            model.update(Msg::Key(KeyCode::Char('m').into()));
        }
        let screen = render(&model, 120, 36, &mut ViewState::default());
        let words: Vec<&str> = screen.lines().skip(1).flat_map(str::split_whitespace).collect();
        for pair in words.windows(2).filter(|pair| pair[1].len() == 8 && pair[1].matches(':').count() == 2) {
            let history = (0..samples as u64).filter_map(|seq| model.history.snapshot(seq));
            let shot = history.into_iter().find(|s| Clock(s.timestamp_ms / 1_000).to_string() == pair[1]).unwrap();
            let sum = |name: &str| -> f64 {
                shot.processes.iter().filter(|p| &*p.name == name).map(|p| used(p, memory)).sum()
            };
            let most = shot.processes.iter().map(|p| sum(&p.name)).fold(0.0, f64::max);
            assert!(sum(pair[0]) >= most, "{} at {}, with {} of {most}\n{screen}", pair[0], pair[1], sum(pair[0]));
            told.insert(pair[0].to_owned());
        }
    }
    assert!(told.contains("rustc"), "{told:?}");
}

#[test]
fn a_spike_between_two_heights_is_not_missed_by_its_name() {
    // Regression: of three samples that are one height, only two were looked at for who did it.
    const SPIKE: u64 = 1_100;
    let mut model = demo_model(0);
    for seq in 0..1_400_u64 {
        let (name, load) = if seq == SPIKE { ("culprit", 100.0) } else { ("bystander", 20.0) };
        let process = omni_collect::ProcessSample {
            pid: 7,
            parent: None,
            name: name.into(),
            cpu: load,
            memory: 0,
            start_time: 0,
            state: omni_collect::ProcState::Running,
        };
        let mut snapshot = Snapshot { timestamp_ms: seq * 1_000, processes: vec![process], ..Snapshot::default() };
        snapshot.cpu.total = load;
        model.update(Msg::Sample { snapshot: Box::new(snapshot), recording: None });
    }
    model.update(Msg::Key(KeyCode::Char('o').into()));
    let mut steps = std::collections::HashSet::new();
    for _ in 0..30 {
        let screen = render(&model, 120, 36, &mut ViewState::default());
        let land = model.overlook().unwrap().field().unwrap();
        // Now and then there is no room for its name, but it never bears another one.
        let near = |seq: u64| screen.contains(&format!("bystander {}", Clock(seq)));
        assert!(!(SPIKE - 5..=SPIKE + 5).any(near), "{}\n{screen}", land.fold);
        if screen.contains(&format!("culprit {}", Clock(SPIKE))) {
            steps.insert(land.step);
        }
        "......".chars().for_each(|key| {
            model.update(Msg::Key(KeyCode::Char(key).into()));
        });
    }
    assert!(steps.contains(&3) && steps.contains(&5), "{steps:?}");
}

#[test]
fn the_present_keeps_its_name_while_time_goes_on_and_the_eye_turns() {
    // Regression: samples that are younger than the land had no place on it, and their label was gone until the next one.
    let mut source = SyntheticSource::new(42);
    let mut model = demo_model(0);
    let mut next = |model: &mut Model| {
        model.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
    };
    (0..1_500).for_each(|_| next(&mut model));
    model.update(Msg::Key(KeyCode::Char('o').into()));
    for turning in [false, true] {
        let keys = if turning { "0>" } else { "zzz" };
        keys.chars().for_each(|key| {
            model.update(Msg::Key(KeyCode::Char(key).into()));
        });
        let overlook = model.overlook().unwrap();
        assert!(overlook.moves() == turning && (turning || overlook.field().unwrap().step > 3));
        for i in 0..8 {
            next(&mut model);
            let screen = render(&model, 120, 36, &mut ViewState::default());
            assert!(screen.contains("now ") && !screen.contains("out of sight"), "{i}\n{screen}");
        }
    }
}

#[test]
fn it_is_said_where_the_newest_row_lies() {
    let mut model = landscape();
    for (keys, told) in
        [("", "in front"), (">>>>>", "at the left"), (">>>>", "at the back"), (">>>>>>", "at the right")]
    {
        for key in keys.chars() {
            model.update(Msg::Key(KeyCode::Char(key).into()));
        }
        model.update(Msg::Frame(9.0));
        let mut state = ViewState::default();
        let screen = render(&model, 120, 36, &mut state);
        assert!(screen.contains(&format!("newest {told}")), "{told}\n{screen}");
        // Regression: the end of that row lay behind a hill, and all of it was said to be out of sight.
        let hidden = screen.contains("out of sight");
        assert!(screen.contains("now ") && (!hidden || told == "at the back"), "{told}\n{screen}");
    }
}

#[test]
fn the_land_has_shades_with_few_colours_and_with_letters_alone() {
    for theme in Theme::all() {
        for turns in ["", ">>>", ">>>>>>", "<<<<"] {
            let mut model = landscape();
            turns.chars().for_each(|key| {
                model.update(Msg::Key(KeyCode::Char(key).into()));
            });
            model.update(Msg::Frame(9.0));
            let draw = |depth, family| {
                let mut state = ViewState::with(family);
                let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
                terminal.draw(|f| view(f, &model, &theme, depth, &mut state)).unwrap();
                terminal.backend().buffer().clone()
            };
            // Regression: in the light theme nine of ten letters were the same.
            let letters = draw(ColorDepth::Monochrome, Family::Letters);
            let mut counts = std::collections::HashMap::new();
            let inked = letters.content.iter().skip(3 * 120).filter(|cell| cell.symbol() != " ");
            inked.for_each(|cell| *counts.entry(cell.symbol()).or_insert(0) += 1);
            let (all, most) = (counts.values().sum::<usize>(), counts.values().copied().max().unwrap());
            assert!(most * 2 < all && counts.len() > 20, "{} {turns}: {most} of {all}", theme.name);
        }
    }
}

#[test]
fn the_keys_of_the_land_are_shown_where_they_work() {
    let mut model = landscape();
    model.update(Msg::Key(KeyCode::Char('?').into()));
    for (w, h) in [(120, 36), (60, 16)] {
        let screen = render(&model, w, h, &mut ViewState::default());
        for text in ["THE EYE", "TIME IN A ROW", "one turn", "pgup/dn", "the panels"] {
            assert!(screen.to_lowercase().contains(&text.to_lowercase()), "{text} is not on {w}×{h}\n{screen}");
        }
    }
    model.update(Msg::Key(KeyCode::Esc.into()));
    model.update(Msg::Key(KeyCode::Char('o').into()));
    model.update(Msg::Key(KeyCode::Char('?').into()));
    assert!(render(&model, 60, 16, &mut ViewState::default()).contains("land"));
}

/// Presses these keys; a line ends with the enter key.
fn press(model: &mut Model, keys: &str) {
    for c in keys.chars() {
        model.update(Msg::Key(if c == '\n' { KeyCode::Enter } else { KeyCode::Char(c) }.into()));
    }
    model.update(Msg::Frame(9.0));
}

#[test]
fn the_sea_is_a_law_and_says_what_rises_out_of_it() {
    let mut model = landscape();
    let dry = render(&model, 120, 36, &mut ViewState::default());
    press(&mut model, ":cpu < 60");
    let screen = render(&model, 120, 36, &mut ViewState::default());
    assert!(!dry.contains("sea at 60"));
    assert!(screen.contains("sea at 60 % · the law you write, over the last 10m 00s · one island "), "{screen}");
    assert!(screen.contains(": cpu < 60▏") && screen.contains("held at"), "and the law is still read:\n{screen}");
    press(&mut model, "\n");
    for theme in &Theme::all() {
        for (w, h) in [(60, 16), (80, 24), (120, 36), (164, 50)] {
            for depth in [ColorDepth::TrueColor, ColorDepth::Ansi256] {
                let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
                terminal.draw(|f| view(f, &model, theme, depth, &mut ViewState::default())).unwrap();
                assert_legible(terminal.backend().buffer(), theme);
            }
            let screen = render(&model, w, h, &mut ViewState::default());
            let (broken, times) = (model.laws.list()[0].score().1, model.laws.list()[0].times_broken());
            // However narrow it is, no number goes without the time that it is about.
            let told = if w < 80 {
                format!("sea at 60 % · law 1, broken {times}× in the last 10m 00s ")
            } else {
                let part = 100.0 * broken as f64 / 600.0;
                format!("sea at 60 % · law 1, broken {times}×, {part:.1} % of the last 10m 00s · one island ")
            };
            assert!(screen.contains(&told), "{told}\n{screen}");
        }
    }
    // Without colours only what is above the water is drawn.
    let ink = |model: &Model| {
        let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
        let mut state = ViewState::with(Family::Braille);
        terminal.draw(|f| view(f, model, &Theme::nebula(), ColorDepth::Monochrome, &mut state)).unwrap();
        let dots = |cell: &ratatui::buffer::Cell| cell.symbol().chars().all(|c| ('\u{2801}'..='\u{28ff}').contains(&c));
        terminal.backend().buffer().content.iter().filter(|cell| dots(cell)).count()
    };
    let wet = ink(&model);
    press(&mut model, "s");
    assert!(model.overlook().unwrap().tide.is_none() && wet > 50 && wet * 2 < ink(&model), "{wet} characters");
}

#[test]
fn each_law_has_its_own_breaks_under_its_own_name() {
    let mut model = demo_model(0);
    for law in ["cpu < 60", "mem < 47 or cpu < 1000", "cpu < 0/0", "cpu < 1/0", "cpu < 1", "cpu < 33.333333"] {
        model.laws.add(omni_core::Law::parse(law).unwrap(), &model.history);
    }
    let mut source = SyntheticSource::new(42);
    for _ in 0..1_500 {
        model.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
    }
    press(&mut model, "o");
    let told = |model: &Model| {
        let screen = render(model, 120, 36, &mut ViewState::default());
        screen
            .lines()
            .find_map(|line| Some(line[line.find("sea at ")?..].to_owned()))
            .filter(|line| line.contains(" % · "))
    };
    for (number, level) in [(1, "60"), (2, "1000"), (5, "1"), (6, "33.33")] {
        press(&mut model, "s");
        let law = &model.laws.list()[number - 1];
        let ((tested, broken), times) = (law.score(), law.times_broken());
        let part = 100.0 * broken as f64 / tested as f64;
        let score =
            if broken == 0 { "not broken".to_owned() } else { format!("broken {times}×, {part:.1} % of the time") };
        let name = format!("sea at {level} % · law {number}, {score} · ");
        assert!(told(&model).unwrap().starts_with(&name), "{name}: {:?}", told(&model));
        // Whoever begins to write another one still sees whose breaks these are.
        let glowing = model.broken();
        press(&mut model, ":");
        assert_eq!((model.broken(), told(&model).unwrap().starts_with(&name)), (glowing, true));
        model.update(Msg::Key(KeyCode::Esc.into()));
    }
    press(&mut model, "s");
    assert_eq!(told(&model), None, "after the last law the sea is gone");
}

/// How red the pictures of two models are in every cell of the screen, in truecolour.
fn warmth(models: [&Model; 2]) -> [Vec<f64>; 2] {
    models.map(|model| {
        let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
        terminal
            .draw(|f| view(f, model, &Theme::nebula(), ColorDepth::TrueColor, &mut ViewState::with(Family::Half)))
            .unwrap();
        let warm = |colour: Color| light(colour).map_or(0.0, |light| light.x - light.z);
        terminal.backend().buffer().content.iter().map(|cell| warm(cell.fg) + warm(cell.bg)).collect()
    })
}

#[test]
fn a_law_that_says_nothing_most_of_the_time_is_not_broken_all_of_it() {
    let told = |law: &str| {
        let mut model = demo_model(0);
        model.laws.add(omni_core::Law::parse(law).unwrap(), &model.history);
        let mut source = SyntheticSource::new(42);
        for _ in 0..1_500 {
            model.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
        }
        press(&mut model, "os");
        let screen = render(&model, 120, 36, &mut ViewState::default());
        let line = screen.lines().find_map(|line| Some(line[line.find("sea at ")?..].to_owned())).unwrap();
        (line, model.laws.list()[0].score())
    };
    let (line, (tested, broken)) = told("cpu > 80 -> cpu < 50");
    assert!(tested == broken && tested < 700, "whenever it says something it is broken");
    assert!(line.contains(&format!("×, {:.1} % of the time · ", 100.0 * broken as f64 / 1_500.0)), "{line}");
    let (line, _) = told("cpu > 200 -> cpu < 50");
    assert!(line.starts_with("sea at 200 % · law 1, never tested · no island"), "{line}");
}

/// What is written at the bottom of the land about the sea.
fn sea_label(model: &Model, w: u16, h: u16) -> Option<String> {
    let screen = render(model, w, h, &mut ViewState::default());
    let label = |line: &str| Some(line[line.find("sea at ")?..].trim_end_matches(['"', ' ']).to_owned());
    screen.lines().filter_map(label).find(|line| line.contains(" % · "))
}

/// The land of the demo with laws that were there from the first sample.
fn land_under(laws: &[&str]) -> Model {
    let mut model = demo_model(0);
    for law in laws {
        model.laws.add(omni_core::Law::parse(law).unwrap(), &model.history);
    }
    let mut source = SyntheticSource::new(42);
    for _ in 0..1_500 {
        model.update(Msg::Sample { snapshot: Box::new(source.sample().unwrap()), recording: None });
    }
    press(&mut model, "o");
    model
}

#[test]
fn however_narrow_it_is_the_label_says_what_its_number_is_about() {
    let mut old = land_under(&["cpu < 60"]);
    let mut new = landscape();
    press(&mut old, "s");
    press(&mut new, ":cpu < 60\n");
    for w in 60..=130 {
        let (old, new) = (sea_label(&old, w, 20).unwrap(), sea_label(&new, w, 20).unwrap());
        if old.contains('×') {
            assert!(old.contains("× in all") || old.contains(" % of the time"), "{w}: {old}");
        }
        if new.contains('×') {
            assert!(new.contains("× in the last 10m 00s") || new.contains(" % of the last 10m 00s"), "{w}: {new}");
        }
    }
    assert!(sea_label(&old, 60, 16).unwrap().contains("× in all"));
}

#[test]
fn a_law_with_two_numbers_has_two_levels_and_then_none() {
    let mut model = land_under(&["cpu > 80 -> cpu < 50"]);
    let levels: Vec<Option<String>> = (0..3)
        .map(|_| {
            press(&mut model, "s");
            sea_label(&model, 120, 36).map(|label| label.split(" % ").next().unwrap().to_owned())
        })
        .collect();
    assert_eq!(levels, [Some("sea at 80".to_owned()), Some("sea at 50".to_owned()), None]);
}

#[test]
fn a_law_with_a_gap_is_about_the_samples_kept_and_nothing_glows_for_it() {
    let mut model = landscape();
    press(&mut model, ":cpu < 60\n");
    let in_force = model.broken();
    assert!(!in_force.is_empty());
    press(&mut model, ":cpu < ?");
    let label = sea_label(&model, 120, 36).unwrap();
    assert!(label.contains(" · the law you write, over the last 10m 00s · "), "{label}");
    assert!(model.broken().is_empty(), "the tightest law that was kept was never broken");
    // Without a text what glows is again what is in force, also where no law holds the water.
    model.update(Msg::Key(KeyCode::Esc.into()));
    press(&mut model, "s:cpu < 1000");
    assert!(model.broken().is_empty());
    (0.."cpu < 1000".len()).for_each(|_| drop(model.update(Msg::Key(KeyCode::Backspace.into()))));
    assert_eq!(model.broken(), in_force);
}

#[test]
fn the_label_names_the_time_without_breaks_and_writes_every_number_so_that_it_can_be_read() {
    let told = |law: &str| {
        let mut model = landscape();
        press(&mut model, &format!(":{law}\n"));
        sea_label(&model, 120, 36).unwrap()
    };
    let label = told("cpu < 1000");
    assert!(label.starts_with("sea at 1000 % · law 1, not broken in the last 10m 00s · no island"), "{label}");
    assert!(told("cpu < 1234567").starts_with("sea at 1.2e6 % · "), "{}", told("cpu < 1234567"));
    assert!(told("cpu > 0-0.001").starts_with("sea at 0 % · "), "{}", told("cpu > 0-0.001"));
}

#[test]
fn what_the_help_says_at_the_end_is_whole_or_not_there() {
    for keys in ["?", "o?", "b?"] {
        let mut model = demo_model(600);
        press(&mut model, keys);
        let mut seen = 0;
        for (w, h) in (60..=100).flat_map(|w| [16, 22, 24, 30].map(|h| (w, h))) {
            let screen = render(&model, w, h, &mut ViewState::default());
            if !screen.contains("Under the hood") {
                continue;
            }
            seen += 1;
            let words = match keys {
                "?" => ["quantiles", "proven", "context-mixing", "gradients."],
                "o?" => ["character", "Fresnel's", "itself", "file."],
                _ => ["Kalman's", "inequality", "counted", "100."],
            };
            for word in words {
                assert!(screen.contains(word), "{w}×{h}: {word}\n{screen}");
            }
        }
        assert!(seen > 20, "{keys}: {seen}");
    }
}

#[test]
fn glass_has_a_colour_that_nothing_else_there_has() {
    use omni_lumen::land::trace::Spot;
    use omni_maths::space::Vec3;
    let hue = |light: Light| {
        let lab = oklab(light);
        lab.z.atan2(lab.y).to_degrees()
    };
    let mut model = landscape();
    model.update(Msg::Key(KeyCode::Right.into()));
    let field = model.overlook().unwrap().field().unwrap();
    let (row, column) = field.place(model.history.latest_seq().unwrap() + 5).unwrap();
    let spot = Spot { grid: [column, row as f64], height: 1.0, normal: Vec3::UP, wall: false, pixel: [0.3; 3] };
    for theme in &Theme::all() {
        let glass = hue(overlook::matter(field, &[], theme)(&spot).glow);
        for other in [theme.crit, theme.warn] {
            let apart = (glass - hue(from_srgb([other.0, other.1, other.2]))).rem_euclid(360.0);
            assert!(apart.min(360.0 - apart) > 60.0, "{}: {apart} degrees from {other:?}", theme.name);
        }
    }
}

#[test]
fn the_keys_of_the_clocks_can_be_found_there() {
    let mut model = clockwork(1_500);
    press(&mut model, "?");
    for (w, h) in [(60, 16), (80, 24), (120, 36)] {
        let screen = render(&model, w, h, &mut ViewState::default());
        for (key, deed) in super::overlay::ON_CLOCKS.keys.into_iter().flatten() {
            let least = deed.split('|').next().unwrap();
            let line = screen.lines().find(|line| line.contains(&format!(" {key} ")) && line.contains(least));
            assert!(deed.is_empty() || line.is_some(), "{key}: {least} is not whole at {w}×{h}\n{screen}");
        }
    }
}

#[test]
fn the_keys_of_the_land_can_be_found_there() {
    let mut model = landscape();
    for (w, h) in [(60, 16), (80, 24), (120, 36), (200, 60)] {
        press(&mut model, "?");
        let screen = render(&model, w, h, &mut ViewState::default());
        for (key, deed) in super::overlay::ON_LAND.keys.into_iter().flatten() {
            let least = deed.split('|').next().unwrap();
            let line = screen.lines().find(|line| line.contains(&format!(" {key} ")) && line.contains(least));
            assert!(deed.is_empty() || line.is_some(), "{key}: {least} is not whole at {w}×{h}\n{screen}");
        }
        assert!(["the forecast", "sea at a law", "write a law"].iter().all(|deed| screen.contains(deed)), "{screen}");
        press(&mut model, "?");
    }
    let last = |model: &Model, w: u16| {
        let screen = render(model, w, 36, &mut ViewState::default());
        screen.lines().last().unwrap().to_owned()
    };
    for ahead in [false, true] {
        if ahead {
            model.update(Msg::Key(KeyCode::Right.into()));
            let screen = render(&model, 120, 36, &mut ViewState::default());
            assert!(screen.contains(" · expected in front") && !screen.contains("newest"), "{screen}");
        } else {
            assert!(render(&model, 120, 36, &mut ViewState::default()).contains(" · newest in front"));
        }
        for w in [80, 100, 120] {
            let line = last(&model, w);
            assert!(["o panels", "s sea level", "? help"].iter().all(|hint| line.contains(hint)), "{line}");
            assert!(line.contains(": law") || (ahead && w < 100), "{line}");
            assert!(line.contains(if ahead { "←→ step" } else { "←→ past/future" }), "{line}");
        }
    }
}

#[test]
fn what_broke_a_law_is_seen_to_glow_and_nothing_else_is() {
    let plain = landscape();
    let mut hot = landscape();
    hot.laws.add(omni_core::Law::parse("cpu < 60").unwrap(), &hot.history);
    let mut state = ViewState::default();
    render(&plain, 120, 36, &mut state);
    let [cold, warm] = warmth([&plain, &hot]);
    let broken = hot.broken();
    let (mut glowing, mut others) = (0, 0);
    for (x, y) in (2..118u16).flat_map(|x| (4..34u16).map(move |y| (x, y))) {
        // Where all of a cell and of those around it is of one kind.
        let around = (0..9u16).map(|i| state.easel.pick(x + i % 3 - 1, y + i / 3 - 1));
        let Some(around) = around.collect::<Option<Vec<u64>>>() else { continue };
        let hits = around.iter().filter(|seq| broken.iter().any(|some| some.contains(seq))).count();
        let i = usize::from(y) * 120 + usize::from(x);
        if hits == 9 {
            assert!(warm[i] > cold[i], "{x}, {y} is not warm");
            glowing += 1;
        } else if hits == 0
            && around.iter().all(|seq| broken.iter().all(|some| seq + 3 < some.start || *seq > some.end + 2))
        {
            assert!((warm[i] - cold[i]).abs() < 1e-3, "{x}, {y} is warm: {} and {}", warm[i], cold[i]);
            others += 1;
        }
    }
    assert!(glowing > 50 && others > 200, "{glowing} glow, {others} do not");
}

#[test]
fn glass_is_as_bright_as_the_forecast_is_sure_and_no_earth() {
    use omni_lumen::land::trace::Spot;
    use omni_maths::space::Vec3;
    let mut model = landscape();
    model.update(Msg::Key(KeyCode::Right.into()));
    let field = model.overlook().unwrap().field().unwrap();
    let theme = Theme::nebula();
    let made = overlook::matter(field, &[], &theme);
    // Seen from the side no line runs from front to back, and all places are alike.
    let side = Vec3 { x: 1.0, y: 0.0, z: 0.0 };
    let at = |seq: u64| {
        let (row, column) = field.place(seq).unwrap();
        let spot = |high| Spot { grid: [column, row as f64], height: high, normal: side, wall: false, pixel: [0.3; 3] };
        made(&spot(1.0))
    };
    let latest = model.history.latest_seq().unwrap();
    assert!(at(latest).glow == Light::ZERO && at(latest).part.length() > 0.05, "what has been is earth");
    let mut brightness: Vec<(u16, f64)> = (1..=60)
        .map(|ahead| {
            let band = model.foretold(Reading::Cpu, ahead).unwrap().outer;
            let glass = at(latest + ahead as u64);
            assert!(glass.part.length() < 0.05 && glass.glow.length() > 0.0, "{glass:?}");
            (band.1 - band.0, glass.glow.length())
        })
        .collect();
    brightness.sort_by_key(|(wide, _)| *wide);
    assert!(brightness[0].0 < brightness[59].0, "they are not all as sure");
    assert!(brightness.windows(2).all(|two| two[0].1 >= two[1].1 - 1e-12), "{brightness:?}");
    assert!(brightness[0].1 > 1.05 * brightness[59].1, "{brightness:?}");
}

#[test]
fn without_colour_glass_is_dotted_and_the_moment_has_a_mark() {
    let mut model = landscape();
    let draw = |model: &Model, family: Family| {
        let mut terminal = Terminal::new(TestBackend::new(120, 36)).unwrap();
        let mut state = ViewState::with(family);
        terminal.draw(|f| view(f, model, &Theme::nebula(), ColorDepth::Monochrome, &mut state)).unwrap();
        (terminal.backend().buffer().clone(), state)
    };
    let latest = model.history.latest_seq().unwrap();
    for family in [Family::Braille, Family::Letters, Family::Half] {
        model.update(Msg::Seek(latest + 40));
        let (buf, state) = draw(&model, family);
        // The mark is where its moment is, on glass as on earth, and dry or under water.
        let marks = |buf: &Buffer| -> Vec<(u16, u16)> {
            let all = buf.area.positions().filter(|at| at.y > 0 && buf[*at].symbol() == "◆");
            all.map(|at| (at.x, at.y)).collect()
        };
        assert_eq!(marks(&buf).len(), 1, "{family:?}");
        // Glass has ink in it, and less than earth.
        let (mut glass, mut earth) = ((0, 0), (0, 0));
        for at in buf.area.positions().filter(|at| at.y > 2) {
            let Some(seq) = state.easel.pick(at.x, at.y) else { continue };
            let ink = buf[at].symbol() != " ";
            let kind = if seq > latest { &mut glass } else { &mut earth };
            *kind = (kind.0 + usize::from(ink), kind.1 + 1);
        }
        let part = |(ink, all): (usize, usize)| ink as f64 / all as f64;
        assert!(glass.0 > 3 && glass.1 > 30, "{family:?}: {glass:?}");
        if family == Family::Braille {
            // The dots of what is expected are on every third slanting line, but for cells that show earth as well.
            let on_line = |future: bool| {
                let (mut on, mut all) = (0, 0);
                for at in buf.area.positions().filter(|at| at.y > 2) {
                    let dots =
                        (buf[at].symbol().chars().next().unwrap() as u32).checked_sub(0x2800).filter(|d| *d < 256);
                    let (Some(dots), Some(seq)) = (dots, state.easel.pick(at.x, at.y)) else { continue };
                    if (seq > latest) == future {
                        let places = [(0, 0), (0, 1), (0, 2), (1, 0), (1, 1), (1, 2), (0, 3), (1, 3)];
                        let set = (0..8).filter(|bit| dots >> bit & 1 == 1).map(|bit| places[bit]);
                        for (x, y) in set {
                            on += usize::from((at.x * 2 + x + (at.y - 1) * 4 + y) % 3 == 0);
                            all += 1;
                        }
                    }
                }
                on as f64 / f64::from(all)
            };
            assert!(on_line(true) > 0.6 && on_line(false) < 0.45, "{} and {}", on_line(true), on_line(false));
        }
        if family == Family::Letters {
            assert!(part(glass) < 0.6 * part(earth), "{family:?}: {glass:?} and {earth:?}");
        }
    }
    // Under water a click finds its way as the light does: the mark then stands where the click was.
    model.update(Msg::Key(KeyCode::Char(' ').into()));
    press(&mut model, ":cpu < 40\n");
    let (mut looked, mut exact, field) = (0, 0, model.overlook().unwrap().field().unwrap().clone());
    for (x, y) in (8..112u16).step_by(9).flat_map(|x| (8..32u16).step_by(4).map(move |y| (x, y))) {
        model.update(Msg::Seek(latest));
        let (_, state) = draw(&model, Family::Braille);
        let Some(seq) = state.easel.pick(x, y) else { continue };
        let (row, column) = field.place(seq).unwrap();
        // Level ground: on a steep side a cell of the screen is much of the land.
        let near = |c: usize| field.heights.get(row * field.size.0 + c).copied().unwrap_or(0.0);
        let level = (0..5).map(|i| near((column as usize + i).saturating_sub(2))).all(|h| h < 0.2);
        model.update(Msg::Seek(seq));
        if !level || model.shown_seq() != Some(seq) {
            continue;
        }
        let (buf, _) = draw(&model, Family::Braille);
        let found = buf.area.positions().filter(|at| at.y > 0 && buf[*at].symbol() == "◆").map(|at| (at.x, at.y));
        for (mark, line) in found {
            assert!(mark.abs_diff(x) <= 2 && line.abs_diff(y) <= 1, "{x}, {y} leads to {mark}, {line}");
            looked += 1;
            exact += usize::from(line == y);
        }
    }
    assert!(looked > 8 && exact * 4 > looked * 3, "{exact} of {looked} moments are where they were clicked");
}

#[test]
fn a_height_glows_exactly_if_one_of_its_samples_broke_the_law() {
    let mut model = demo_model(1_500);
    for law in ["cpu < 60 for 5s", "mem < 47"] {
        model.laws.add(omni_core::Law::parse(law).unwrap(), &model.history);
    }
    press(&mut model, "o");
    let field = model.overlook().unwrap().field().unwrap().clone();
    // By the way every other part of the screen asks: sample by sample.
    let asked = |laws: &[usize]| -> Vec<bool> {
        let broken = |seq| {
            let mut standings = laws.iter().filter_map(|i| model.laws.list()[*i].standing(seq));
            standings.any(|standing| matches!(standing, Standing::Broken(_)))
        };
        let cells = (0..field.size.1).flat_map(|row| (0..field.size.0).map(move |column| (row, column)));
        cells
            .map(|(row, column)| field.seq(row, column).is_some_and(|seq| (seq..seq + field.step as u64).any(broken)))
            .collect()
    };
    let (both, first) = (asked(&[0, 1]), asked(&[0]));
    assert!(both != first && first.contains(&true) && first.contains(&false));
    assert_eq!(overlook::embers(&field, &model.broken()), both, "all laws, as long as the sea stands for none");
    press(&mut model, "s");
    assert_eq!(overlook::embers(&field, &model.broken()), first);
}

#[test]
fn the_land_beyond_the_present_is_where_the_forecast_says_and_leads_there() {
    let mut model = landscape();
    let mut state = ViewState::default();
    let event = |kind, column, row| MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE };
    model.update(Msg::Key(KeyCode::Right.into()));
    model.update(Msg::Frame(9.0));
    let screen = render(&model, 120, 36, &mut state);
    let band = *model.foretold(Reading::Cpu, 1).unwrap();
    let percent = |hundredths: u16| f64::from(hundredths) / 100.0;
    let (low, high) = (percent(band.outer.0), percent(band.outer.1));
    let told = format!("in 1s {:.0} % expected, {low:.0} to {high:.0}", percent(band.median));
    assert!(screen.contains(&told), "{told}\n{screen}");
    let latest = model.history.latest_seq().unwrap();
    let mut beyond = std::collections::BTreeSet::new();
    for (x, y) in (0..120).flat_map(|x| (2..35).map(move |y| (x, y))) {
        assert!(state.hit_test(event(MouseEventKind::Down(MouseButton::Left), x, y)).is_none());
        let clicked = state.hit_test(event(MouseEventKind::Up(MouseButton::Left), x, y));
        beyond.extend(match clicked {
            Some(Msg::Seek(seq)) if seq > latest => Some(seq - latest),
            _ => None,
        });
    }
    assert!(beyond.len() > 30 && *beyond.last().unwrap() <= 60, "{beyond:?}");
    for ahead in beyond {
        model.update(Msg::Seek(latest + ahead));
        assert_eq!(model.ahead() as u64, ahead);
        let screen = render(&model, 120, 36, &mut state);
        assert!(screen.contains(&format!("in {} ", Uptime(ahead))), "{ahead}\n{screen}");
        assert!(!screen.contains("out of sight"), "{ahead}\n{screen}");
    }
    // Nothing is said about what nobody foretells.
    press(&mut model, "n");
    let screen = render(&model, 120, 36, &mut state);
    assert!(screen.contains("nobody knows"), "{screen}");
}

#[test]
fn a_click_on_the_land_leads_to_the_moment_that_lies_there_and_a_drag_turns_it() {
    let mut model = landscape();
    let mut state = ViewState::default();
    render(&model, 120, 36, &mut state);
    let event = |kind, column, row| MouseEvent { kind, column, row, modifiers: KeyModifiers::NONE };
    let (down, up) = (MouseEventKind::Down(MouseButton::Left), MouseEventKind::Up(MouseButton::Left));
    let field = model.overlook().unwrap().field().unwrap().clone();
    let label = |there: &Model| {
        let screen = render(there, 120, 36, &mut ViewState::default());
        let time = Clock(there.shown().unwrap().timestamp_ms / 1_000).to_string();
        // The summits have times as well, but only here the value comes after it.
        let found = screen.lines().skip(1).enumerate().find_map(|(row, line)| {
            let (before, after) = line.split_once(&format!("{time} "))?;
            let valued = after.chars().take(5).any(|c| c == '%');
            valued.then(|| (before.chars().count(), row + 1, after.contains("out of sight")))
        });
        found.unwrap_or_else(|| panic!("{time} is not on\n{screen}"))
    };
    let (mut hits, mut looked, mut there) = (0, 0, landscape());
    for (x, y) in (2..118).step_by(9).flat_map(|x| (3..34).step_by(3).map(move |y| (x, y))) {
        assert!(state.hit_test(event(down, x, y)).is_none(), "nothing happens until the button is let go");
        let Some(Msg::Seek(seq)) = state.hit_test(event(up, x, y)) else { continue };
        hits += 1;
        assert!(field.place(seq).is_some());
        // Where the moment is drawn is where it was clicked, give or take the size of a sample.
        there.update(Msg::Seek(seq));
        // Far back only one moment of a few is kept whole, and that is the one that is shown.
        let shown = there.shown_seq().unwrap();
        assert!(shown.abs_diff(seq) < 32, "{shown} for {seq}");
        // Regression: it could lie behind a hill, and whoever had clicked was told that there was nothing to see.
        let (column, row, hidden) = label(&there);
        assert!(!hidden, "{x}, {y}: {shown} for {seq}");
        if shown == seq {
            // Of a steep side the sample is at the upper edge, and the label is a little above the sample.
            let (beside, above) = (column.abs_diff(usize::from(x)), i32::from(y) - row as i32);
            assert!(beside < 14 && (-3..12).contains(&above), "{x}, {y}: {beside}, {above}");
            looked += 1;
        }
    }
    assert!(looked > 10, "only {looked} moments were looked at");
    assert!(hits > 25, "only {hits} of the places are land");
    for corner in [(2, 33), (60, 33), (60, 4)] {
        assert!(state.hit_test(event(down, corner.0, corner.1)).is_none());
        assert!(state.hit_test(event(up, corner.0, corner.1)).is_none(), "neither water nor sky are a moment");
    }

    // From the side more of the land lies behind something.
    for key in "<<".chars() {
        there.update(Msg::Key(KeyCode::Char(key).into()));
    }
    there.update(Msg::Frame(9.0));
    render(&there, 120, 36, &mut state);
    for (x, y) in (3..118).step_by(7).flat_map(|x| (4..34).step_by(3).map(move |y| (x, y))) {
        assert!(state.hit_test(event(down, x, y)).is_none());
        let Some(Msg::Seek(seq)) = state.hit_test(event(up, x, y)) else { continue };
        there.update(Msg::Seek(seq));
        assert!(!label(&there).2, "{x}, {y}: {seq}");
    }

    let before = model.overlook().unwrap().eye;
    render(&model, 120, 36, &mut state);
    assert!(state.hit_test(event(down, 60, 20)).is_none());
    let Some(turn @ Msg::Orbit(..)) = state.hit_test(event(MouseEventKind::Drag(MouseButton::Left), 80, 18)) else {
        panic!()
    };
    model.update(turn);
    assert!(state.hit_test(event(up, 80, 18)).is_none(), "whoever turns the land does not mean a moment");
    let overlook = model.overlook().unwrap();
    assert!(overlook.moves() && overlook.eye.turn.at.to_bits() == before.turn.at.to_bits());
    model.update(Msg::Frame(0.1));
    let on_the_way = model.overlook().unwrap().eye;
    assert!(on_the_way.turn.at < before.turn.at && on_the_way.turn.at > on_the_way.turn.to);
    model.update(Msg::Frame(9.0));
    assert!(!model.overlook().unwrap().moves());
}

#[test]
fn keys_fold_the_past_anew_and_whoever_wants_no_motion_gets_none() {
    let config = Config { theme_count: 4, overlook: true, still: true, ..Config::default() };
    let mut source = SyntheticSource::new(42);
    let mut model = Model::new(source.host().clone(), source.kind(), &config);
    (0..1_500).for_each(|_| assert!(crate::headless::advance(&mut model, &mut source)));
    let mut press = |key: KeyCode| {
        model.update(Msg::Key(key.into()));
        (model.overlook().cloned(), model.shown_seq().unwrap())
    };
    let fold = |overlook: &Option<Overlook>| overlook.as_ref().unwrap().field().unwrap().fold;
    let (own, _) = press(KeyCode::Char('0'));
    assert_eq!(fold(&own), 75);
    assert_eq!(fold(&press(KeyCode::Char('z')).0), 150);
    assert_eq!(fold(&press(KeyCode::Char('Z')).0), 75);
    let (longer, _) = press(KeyCode::Char('.'));
    let likeness = |overlook: &Option<Overlook>| overlook.as_ref().unwrap().field().unwrap().likeness().unwrap();
    assert!(fold(&longer) == 76 && likeness(&longer) < likeness(&own), "the range leans, and it shows");
    assert_eq!(fold(&press(KeyCode::Char('0')).0), 75);
    let (memory, _) = press(KeyCode::Char('m'));
    assert_eq!(memory.as_ref().unwrap().reading, Reading::Memory);
    assert_eq!(press(KeyCode::Up).1, 1_499 - fold(&memory) as u64, "a row ago");
    assert_eq!(press(KeyCode::Down).1, 1_499);
    let (turned, _) = press(KeyCode::Char('>'));
    assert!(!turned.unwrap().moves(), "it is there at once");
    // What belongs to the panels leads back to them.
    assert!(press(KeyCode::Char('/')).0.is_none());
}

/// The demo with its hidden clocks on display.
fn clockwork(frames: usize) -> Model {
    let mut model = model_of(SyntheticSource::new(42).with_chores(), frames);
    press(&mut model, "b");
    model
}

#[test]
fn the_clocks_are_shown_in_every_theme_size_and_depth_and_no_word_is_cut() {
    let mut model = clockwork(1_500);
    let names: Vec<String> = model.clockwork().unwrap().beats.clocks.iter().map(|c| c.who.to_string()).collect();
    assert!(names.len() >= 5, "{names:?}");
    for theme in &Theme::all() {
        for (w, h) in [(60, 16), (80, 24), (100, 34), (120, 36), (164, 50), (240, 70)] {
            for depth in [ColorDepth::TrueColor, ColorDepth::Ansi256, ColorDepth::Monochrome] {
                let mut terminal = Terminal::new(TestBackend::new(w, h)).unwrap();
                terminal.draw(|f| view(f, &model, theme, depth, &mut ViewState::default())).unwrap();
                let screen = terminal.backend().to_string();
                if depth != ColorDepth::Monochrome {
                    assert_legible(terminal.backend().buffer(), theme);
                }
                assert!(screen.contains("HIDDEN CLOCKS"), "{screen}");
                // Whoever is asked about is named in full, and what is said of it is whole.
                assert!(screen.contains(&names[0]), "{w}×{h}\n{screen}");
                let lines: Vec<&str> = screen.lines().collect();
                // The list has everybody, and the smallest screen alone may leave out the middle of a name.
                for (i, name) in names.iter().enumerate() {
                    let row = lines.iter().find(|line| match name.char_indices().nth(8) {
                        Some((cut, _)) if h < 24 => line.contains(&format!("│ {} {}", beats::letter(i), &name[..cut])),
                        _ => line.contains(name) && (line.contains(" in ") || line.contains("any moment")),
                    });
                    assert!(row.is_some(), "{name} is not listed on {w}×{h}\n{screen}");
                }
                let odds =
                    lines.iter().find(|l| l.contains("chance 1 in ")).unwrap_or_else(|| panic!("{w}×{h}\n{screen}"));
                assert!(odds.trim_end_matches(['"', ' ', '│']).ends_with(|c: char| c.is_ascii_digit()), "{odds}");
                let whole = beats::odds(model.clockwork().unwrap().asked().unwrap().pulse.evidence);
                assert!(odds.contains(&whole), "{whole} is not in {odds}");
            }
        }
    }
    // Every one of them can be asked about on every size, and none of the sentences is cut.
    for _ in 0..names.len() {
        press(&mut model, "j");
        let clock = model.clockwork().unwrap().asked().unwrap();
        let sentence = beats::sentence(clock);
        for (w, h) in [(60, 16), (80, 24), (120, 36)] {
            let screen = render(&model, w, h, &mut ViewState::default());
            assert!(screen.contains(&sentence), "{sentence} is not on {w}×{h}\n{screen}");
        }
    }
}

/// Where the light of a planet is brightest is not asked, only where its name and its row lead.
#[test]
fn a_click_asks_about_a_clock_and_leads_to_a_moment() {
    let mut model = clockwork(1_500);
    let mut state = ViewState::default();
    render(&model, 160, 48, &mut state);
    let click = |state: &mut ViewState, x: u16, y: u16| {
        let event = |kind| MouseEvent { kind, column: x, row: y, modifiers: KeyModifiers::NONE };
        assert!(state.hit_test(event(MouseEventKind::Down(MouseButton::Left))).is_none());
        state.hit_test(event(MouseEventKind::Up(MouseButton::Left)))
    };
    let count = model.clockwork().unwrap().beats.clocks.len();
    let places = state.hit.clocks.clone();
    assert!(places.len() > 2 * count, "planets, names and rows: {places:?}");
    for (at, i) in places {
        let Some(Msg::SelectClock(which)) = click(&mut state, at.x, at.y) else { panic!("{at:?} leads nowhere") };
        model.update(Msg::SelectClock(which));
        assert_eq!(model.clockwork().unwrap().picked, which);
        assert!(
            which == i || state.hit.clocks.iter().filter(|(other, _)| other.contains((at.x, at.y).into())).count() > 1
        );
    }
    let (score, from, cell) = state.hit.score.unwrap();
    let now = model.clockwork().unwrap().now();
    // As far to the left of the middle as to the right of it.
    for x in [score.width / 2 - 2, score.width / 2 + 1] {
        let clicked = click(&mut state, score.x + x, score.y).unwrap();
        model.update(clicked);
        let there = from + cell * (f64::from(x) + 0.5);
        let works = model.clockwork().unwrap();
        assert!((works.now() - there).abs() <= 0.5 * works.beats.step + 1e-9, "{} is not {there}", works.now());
        assert_eq!(works.now() < now, x < score.width / 2);
        model.update(Msg::Key(KeyCode::End.into()));
    }
    // No land is behind it any more.
    press(&mut model, "bo");
    render(&model, 160, 48, &mut state);
    let ground = (1..47).find(|y| matches!(click(&mut state, 40, *y), Some(Msg::Seek(_)))).unwrap();
    press(&mut model, "ob");
    render(&model, 160, 48, &mut state);
    assert!(!matches!(click(&mut state, 40, ground), Some(Msg::Seek(_))));
}

#[test]
fn a_planet_is_in_front_when_its_clock_is_due() {
    let mut model = clockwork(1_500);
    let mut state = ViewState::default();
    let height = |model: &Model, state: &mut ViewState| {
        render(model, 160, 60, state);
        let works = model.clockwork().unwrap();
        let (at, _) = state.hit.clocks.iter().find(|(at, i)| *i == works.picked && at.height > 1).unwrap();
        (works.asked().unwrap().turn(works.now()), at.y + at.height / 2)
    };
    // The slowest one, a step of ten samples at a time through more than one turn.
    press(&mut model, "k");
    let mut seen = Vec::new();
    for _ in 0..60 {
        seen.push(height(&model, &mut state));
        model.update(Msg::Step(-5));
        model.update(Msg::Frame(1.0));
    }
    let of = |from: f64, to: f64| {
        let some: Vec<u16> = seen.iter().filter(|(turn, _)| (from..to).contains(turn)).map(|(_, y)| *y).collect();
        assert!(!some.is_empty(), "{from}..{to}: {seen:?}");
        some
    };
    let (due, half) = (of(0.95, 1.05), of(0.45, 0.55));
    assert!(due.iter().min() > half.iter().max(), "{due:?} in front, {half:?} behind the sun");
}

#[test]
fn a_clock_leads_to_its_law_and_to_its_land() {
    let mut model = clockwork(1_500);
    press(&mut model, "j\n");
    let clock = model.clockwork().unwrap().asked().unwrap();
    let (law, samples) = (clock.law().unwrap(), clock.pulse.period.round() as usize);
    let screen = render(&model, 120, 36, &mut ViewState::default());
    assert!(screen.contains(&format!(": {law}")) && screen.contains("held at all"), "{law}\n{screen}");
    press(&mut model, "\n");
    assert_eq!(model.laws.list().len(), 1);
    press(&mut model, "o");
    assert!(model.clockwork().is_none());
    assert_eq!(model.overlook().unwrap().field().unwrap().fold, samples);
    press(&mut model, "b");
    assert!(model.clockwork().is_some(), "and back again");
    // After a rest comes work of any length, so its beats lie further apart than the rest is long.
    while *model.clockwork().unwrap().asked().unwrap().who != *"restic" {
        press(&mut model, "j");
    }
    let clock = model.clockwork().unwrap().asked().unwrap();
    let (rest, pace) = (clock.pulse.period, clock.pace());
    assert!(pace > rest + 5.0, "{rest} {pace}");
    press(&mut model, "o");
    assert_eq!(model.overlook().unwrap().field().unwrap().fold, pace.round() as usize);
    press(&mut model, "b");
    model.update(Msg::Key(KeyCode::Esc.into()));
    assert!(model.clockwork().is_none());
}

#[test]
fn a_beat_that_failed_to_come_is_told_and_one_to_come_is_not_missed() {
    let mut source = SyntheticSource::new(42).with_chores();
    let mut model = Model::new(source.host().clone(), source.kind(), &Config { beats: true, ..Config::default() });
    for i in 0..1_700 {
        let mut s = source.sample().unwrap();
        // It struck at the full minute, 1320, for the last time.
        if i > 1_325 {
            s.processes.retain(|p| &*p.name != "systemd");
        }
        model.update(Msg::Sample { snapshot: Box::new(s), recording: None });
        if i == 1_330 {
            // Far ahead of the present nothing is late yet.
            (0..12).for_each(|_| drop(model.update(Msg::Step(10))));
            assert_eq!(model.ahead(), 60);
            let screen = render(&model, 120, 36, &mut ViewState::default());
            assert!(!screen.contains("missed") && !screen.contains("silent"), "{screen}");
            press(&mut model, " ");
        }
    }
    let screen = render(&model, 120, 36, &mut ViewState::default());
    assert!(screen.contains("silent since "), "{screen}");
}

/// Whoever is at work now may be done in ten seconds, or not.
#[test]
fn of_what_is_to_come_it_is_not_said_who_is_at_work() {
    // At this moment one of them is.
    let mut model = clockwork(1_800);
    let list = |model: &Model| {
        let screen = render(model, 120, 36, &mut ViewState::default());
        screen.lines().find(|l| l.contains("restic  ")).unwrap_or_else(|| panic!("{screen}")).to_owned()
    };
    assert!(list(&model).contains('◉') && list(&model).contains("at work"), "{}", list(&model));
    press(&mut model, "l");
    assert!(!list(&model).contains('◉') && !list(&model).contains("at work"), "{}", list(&model));
    assert!(list(&model).contains("unknown"), "{}", list(&model));
}

#[test]
fn before_there_is_a_clock_it_is_said_what_is_waited_for() {
    for (w, h) in [(60, 16), (120, 36)] {
        let screen = render(&clockwork(20), w, h, &mut ViewState::default());
        let told = "Nothing that comes back at regular times yet.";
        assert!(told.split(' ').all(|word| screen.contains(word)) && screen.contains("hour."), "{screen}");
        assert!(screen.contains("0 in "), "{screen}");
    }
}
