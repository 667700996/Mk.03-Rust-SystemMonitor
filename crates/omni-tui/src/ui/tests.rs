use super::charts::window_ms;
use super::experiment::draw_pauses;
use super::*;
use crate::app::LawPrompt;
use crate::app::chapters::Book;
use crate::app::laws::Standing;
use crate::app::lull::{Errand, Habits, Lull, News};
use crate::app::reference::Reference;
use crate::app::reference::tests::two_runs;
use crate::app::without::{Program, Without};
use crate::app::{Config, KillTarget};
use omni_collect::{HostInfo, ProcessKey, Snapshot, Source, SyntheticSource};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyModifiers};
use ratatui::style::Color;

fn demo_model(frames: usize) -> Model {
    let mut source = SyntheticSource::new(42);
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
        breaking: None,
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
    let chosen = |state: &ViewState| state.hit_test_all(click(card.right() - 5, card.y + 1)).unwrap();
    assert!(matches!(chosen(&state), Signal::Choose(1)) && i == 1);
    sky.update(chosen(&state));
    assert_eq!((sky.selected, sky.focus), (1, None));
    sky.update(chosen(&state));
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
