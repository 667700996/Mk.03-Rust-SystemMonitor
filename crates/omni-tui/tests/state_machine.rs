//! The reducer as a state machine under random abuse.
//!
//! Proptest generates long interleavings of keystrokes, mouse events (routed
//! through the real hit map of the real last frame), samples, ticks and
//! source exhaustion, at random terminal sizes. After every step the view is
//! rendered and a set of invariants is checked. On failure proptest shrinks
//! the sequence to a minimal reproduction.
//!
//! `OMNI_MONKEY_CASES=1000 cargo test --profile deep --test state_machine` for a
//! deeper run; the default keeps `cargo test` quick.

use omni_collect::recording::encode_all;
use omni_collect::{Snapshot, Source, SourceKind, SyntheticSource};
use omni_core::Law;
use omni_tui::app::laws::Standing;
use omni_tui::app::reference::Reference;
use omni_tui::app::{Config, Effect, Mode, Model, Msg};
use omni_tui::ui::theme::{ColorDepth, Theme};
use omni_tui::ui::{ViewState, view};
use proptest::prelude::*;
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use ratatui::crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind};
use std::sync::{Arc, LazyLock};

#[derive(Clone, Debug)]
enum Action {
    Key(KeyCode, KeyModifiers),
    Click(u16, u16),
    Scroll(u16, u16, bool),
    Sample,
    Tick,
    Finish,
    Resize(u16, u16),
}

fn key_code() -> impl Strategy<Value = KeyCode> {
    prop_oneof![
        4 => prop::sample::select(vec![
            'j', 'k', 'g', 'G', '/', 's', 'c', 'm', 'p', 'n', 't', 'x', 'y', 'Y', 'h', 'l', 'H', 'L', ' ', '?',
            '+', '-', 'T', 'a', 'r', 'u', 'q', 'f', 'd', 'v', ':', '1', '2', '3', '<', '>', 'z', 'z', 'Z', '0',
        ])
        .prop_map(KeyCode::Char),
        2 => prop::sample::select(vec![
            KeyCode::Up, KeyCode::Down, KeyCode::Left, KeyCode::Right, KeyCode::PageUp, KeyCode::PageDown,
            KeyCode::Home, KeyCode::End, KeyCode::Enter, KeyCode::Esc, KeyCode::Backspace, KeyCode::Tab,
        ]),
    ]
}

fn action() -> impl Strategy<Value = Action> {
    let modifiers = prop::sample::select(vec![KeyModifiers::NONE, KeyModifiers::NONE, KeyModifiers::SHIFT]);
    prop_oneof![
        10 => (key_code(), modifiers).prop_map(|(c, m)| Action::Key(c, m)),
        3 => (0u16..220, 0u16..70).prop_map(|(x, y)| Action::Click(x, y)),
        2 => (0u16..220, 0u16..70, any::<bool>()).prop_map(|(x, y, d)| Action::Scroll(x, y, d)),
        6 => Just(Action::Sample),
        1 => Just(Action::Tick),
        1 => Just(Action::Finish),
        1 => (40u16..220, 10u16..70).prop_map(|(w, h)| Action::Resize(w, h)),
    ]
}

fn mouse(kind: MouseEventKind, x: u16, y: u16) -> MouseEvent {
    MouseEvent { kind, column: x, row: y, modifiers: KeyModifiers::NONE }
}

fn check_invariants(m: &Model, effect: Option<&Effect>, quitting: bool) -> Result<(), TestCaseError> {
    // The cursor, if any, points into the retained history.
    if let Some(seq) = m.cursor {
        prop_assert!(m.history.snapshot(seq).is_some(), "dangling cursor {seq}");
    }
    // A paused chart shows the cursor, and nothing that has not arrived.
    for span in [1, 40, 200] {
        let (edge, latest) = (m.edge(span), m.history.latest_seq().unwrap_or(0));
        prop_assert!(edge <= latest && (m.cursor.is_some() || edge == latest));
        prop_assert!(m.cursor.is_none_or(|c| c <= edge && edge - c < span as u64));
    }
    // However far charts are zoomed out, there is something on them.
    prop_assert!(m.zoom == 0 || m.history.latest_seq().unwrap_or(0) >> m.zoom >= 24);
    // The future is only entered from the newest sample, with a forecast in hand.
    prop_assert!(m.ahead() <= omni_core::forecast::HORIZON);
    if m.ahead() > 0 {
        let latest = m.history.latest_seq();
        prop_assert_eq!(m.shown_seq(), latest);
        let issued = m.outlook.as_ref().and_then(|o| o.at(latest?));
        prop_assert!(issued.is_some_and(|i| i.cpu.is_some() && i.mem.is_some()));
    }
    // Selection is a real row, and the row is the selected process.
    let rows = m.procs.rows();
    match (m.procs.selected_index(), m.procs.selected()) {
        (Some(i), Some(key)) => {
            prop_assert!(i < rows.len(), "selected index {i} of {}", rows.len());
            let shown: &Snapshot = m.shown().expect("rows imply a snapshot");
            prop_assert_eq!(shown.processes[rows[i].index as usize].key(), key);
        }
        (None, None) => prop_assert!(rows.is_empty() || m.shown().is_none()),
        other => prop_assert!(false, "index and key disagree: {other:?}"),
    }
    // Every retained sample has a standing before every law, and only the last ones are open.
    for law in m.laws.list() {
        let retained = m.history.first_seq()..m.history.latest_seq().map_or(0, |s| s + 1);
        let (mut open, mut all) = (0, 0);
        for seq in retained {
            let standing = law.at(seq);
            prop_assert!(standing.is_some(), "sample {seq} was not judged");
            open += u64::from(standing == Some(Standing::Open));
            all += 1;
        }
        prop_assert!(open == 0 || law.due().is_some(), "{open} of {all} open, but none is due");
        prop_assert!(law.score().1 <= law.score().0 && law.times_broken() <= law.score().1);
    }
    prop_assert!(m.theme < 4);
    prop_assert!(m.history.len() <= m.history.capacity());
    // Synthetic machines must never be signalled, and nothing but `q` quits.
    match effect {
        Some(Effect::Signal(..)) => prop_assert!(false, "signal emitted for a synthetic source"),
        Some(Effect::Quit) => prop_assert!(quitting, "quit without q"),
        _ => {}
    }
    if let Mode::Confirm(_) = m.mode {
        prop_assert!(false, "confirm prompt opened for a synthetic source");
    }
    Ok(())
}

/// Another machine's recording, lined up with one that ends before the longest session does.
static REFERENCE: LazyLock<Arc<Reference>> = LazyLock::new(|| {
    let record = |seed: u64, n: usize| {
        let mut source = SyntheticSource::new(seed);
        let frames: Vec<Snapshot> = (0..n).map(|_| source.sample().expect("endless")).collect();
        encode_all(source.host(), &frames)
    };
    Arc::new(Reference::from_bytes("other.omni".into(), record(1, 90), record(2, 110)).unwrap())
});

/// Runs one session: `primed` samples, then `actions`, checking after every step.
fn session(seed: u64, history: usize, primed: usize, against: bool, actions: Vec<Action>) -> Result<(), TestCaseError> {
    let mut source = SyntheticSource::new(seed);
    let reference = against.then(|| Arc::clone(&REFERENCE));
    // Whoever compares is under the law, too: one is broken often, one looks far ahead.
    let laws = if against { vec!["cpu < 50", "cpu > 40 -> temp < 60 within 30s"] } else { Vec::new() };
    let laws = laws.into_iter().map(|text| Law::parse(text).unwrap()).collect();
    let config = Config { history, theme_count: 4, reference, laws, ..Config::default() };
    let mut model = Model::new(source.host().clone(), SourceKind::Synthetic, &config);
    let themes = Theme::all();
    let mut terminal = Terminal::new(TestBackend::new(164, 50)).unwrap();
    let mut state = ViewState::default();
    for _ in 0..primed {
        model.update(Msg::Sample { snapshot: Box::new(source.sample().expect("endless")), recording: None });
    }

    for action in actions {
        let quitting = matches!(action, Action::Key(KeyCode::Char('q'), _));
        let msg = match action {
            Action::Key(code, mods) => Some(Msg::Key(KeyEvent::new(code, mods))),
            Action::Click(x, y) => state.hit_test(mouse(MouseEventKind::Down(MouseButton::Left), x, y)),
            Action::Scroll(x, y, down) => {
                let kind = if down { MouseEventKind::ScrollDown } else { MouseEventKind::ScrollUp };
                state.hit_test(mouse(kind, x, y))
            }
            Action::Sample => source.sample().map(|s| Msg::Sample { snapshot: Box::new(s), recording: None }),
            Action::Tick => Some(Msg::Tick),
            Action::Finish => Some(Msg::SourceFinished),
            Action::Resize(w, h) => {
                terminal.backend_mut().resize(w, h);
                terminal.autoresize().unwrap();
                None
            }
        };
        let effect = msg.and_then(|msg| model.update(msg));
        check_invariants(&model, effect.as_ref(), quitting)?;
        if matches!(effect, Some(Effect::Quit)) {
            break;
        }
        let theme = &themes[model.theme % themes.len()];
        terminal.draw(|f| view(f, &model, theme, ColorDepth::Ansi256, &mut state)).unwrap();
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: std::env::var("OMNI_MONKEY_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(24),
        ..ProptestConfig::default()
    })]

    #[test]
    fn random_sessions_preserve_every_invariant(
        seed in any::<u64>(),
        history in 4usize..40,
        actions in prop::collection::vec(action(), 1..120),
    ) {
        session(seed, history, 0, false, actions)?;
    }

    #[test]
    fn random_sessions_with_a_forecast_preserve_them_too(
        seed in any::<u64>(),
        history in 4usize..200,
        primed in 30usize..130,
        against in any::<bool>(),
        actions in prop::collection::vec(action(), 1..80),
    ) {
        session(seed, history, primed, against, actions)?;
    }
}
