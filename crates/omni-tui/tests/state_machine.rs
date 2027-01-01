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

use omni_collect::fleet::{Fiction, News};
use omni_collect::recording::encode_all;
use omni_collect::{Snapshot, Source, SourceKind, SyntheticSource};
use omni_core::Law;
use omni_tui::app::constellation::{Constellation, Signal};
use omni_tui::app::laws::{Standing, read_among};
use omni_tui::app::lull::{Errand, Habits, Lull};
use omni_tui::app::reference::Reference;
use omni_tui::app::{Config, Effect, Mode, Model, Msg};
use omni_tui::ui::theme::{ColorDepth, Theme};
use omni_tui::ui::{ViewState, view, view_all};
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
    Drag(u16, u16),
    Release(u16, u16),
    Frame,
    Sample,
    Tick,
    Finish,
    Resize(u16, u16),
}

fn key_code() -> impl Strategy<Value = KeyCode> {
    prop_oneof![
        4 => prop::sample::select(vec![
            'j', 'k', 'g', 'G', '/', 's', 'c', 'm', 'p', 'n', 't', 'x', 'y', 'Y', 'h', 'l', 'H', 'L', ' ', '?',
            '+', '-', 'T', 'a', 'r', 'y', 'u', 'U', 'q', 'f', 'd', 'v', ':', '1', '2', '3', '<', '>', 'z', 'z', 'Z', '0', 'e', 'e', 'E', 'w', 'w', 'C', 'C', '[', '[', ']', 'o', 'o', 'b', 'b', ',', '.',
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
        2 => (0u16..220, 0u16..70).prop_map(|(x, y)| Action::Drag(x, y)),
        1 => (0u16..220, 0u16..70).prop_map(|(x, y)| Action::Release(x, y)),
        1 => Just(Action::Frame),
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
    if let Some(lull) = &m.lull {
        let pilot = &lull.pilot;
        prop_assert!(pilot.worked_ms <= pilot.passed_ms && !(lull.ended() && pilot.running));
        prop_assert!(lull.ended() || pilot.passed_ms <= pilot.errand.within_ms + 2_000, "it is late");
    }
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
    // Somebody is selected on the map as long as there is anybody, and all lie on it.
    if let Some(atlas) = m.atlas() {
        prop_assert!(m.summit().map_or(atlas.summits.is_empty(), |i| i < atlas.summits.len()));
        prop_assert!(atlas.summits.iter().all(|s| (0.0..=2.6).contains(&s.at.0) && (0.0..=1.0).contains(&s.at.1)));
        prop_assert!(atlas.ties.iter().all(|t| t.ends.0 != t.ends.1));
    }
    // The land is as large as it says, the present lies on it, and the eye stays where it can see it.
    if let Some(overlook) = m.overlook() {
        let eye = &overlook.eye;
        prop_assert!((0.0..1.6).contains(&eye.lift.to) && (0.3..2.5).contains(&eye.away.to));
        if let Some(field) = overlook.field() {
            prop_assert_eq!(field.heights.len(), field.size.0 * field.size.1);
            prop_assert!(field.place(m.history.latest_seq().unwrap()).is_none_or(|(row, _)| row < field.size.1));
        }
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
    // Every other one has a job to do.
    let takes_ms = 1_000 + seed % 50_000;
    let errand = Errand { takes_ms, within_ms: takes_ms + seed / 7 % 300_000, whole: seed % 3 == 0 };
    let lull = (seed % 2 == 0).then(|| Lull::new(errand, Habits::new(&errand), None));
    let config = Config { history, theme_count: 4, reference, laws, lull, ..Config::default() };
    let mut model = Model::new(source.host().clone(), SourceKind::Synthetic, &config);
    let themes = Theme::all();
    let mut terminal = Terminal::new(TestBackend::new(164, 50)).unwrap();
    let mut state = ViewState::default();
    for _ in 0..primed {
        model.update(Msg::Sample { snapshot: Box::new(source.sample().expect("endless")), recording: None });
    }

    let mut held = 0;
    for action in actions {
        let quitting = matches!(action, Action::Key(KeyCode::Char('q'), _));
        let msg = match action {
            Action::Key(code, mods) => Some(Msg::Key(KeyEvent::new(code, mods))),
            Action::Click(x, y) => state.hit_test(mouse(MouseEventKind::Down(MouseButton::Left), x, y)),
            Action::Scroll(x, y, down) => {
                let kind = if down { MouseEventKind::ScrollDown } else { MouseEventKind::ScrollUp };
                state.hit_test(mouse(kind, x, y))
            }
            Action::Drag(x, y) => state.hit_test(mouse(MouseEventKind::Drag(MouseButton::Left), x, y)),
            Action::Release(x, y) => state.hit_test(mouse(MouseEventKind::Up(MouseButton::Left), x, y)),
            Action::Frame => Some(Msg::Frame(0.05)),
            Action::Sample => source.sample().map(|s| Msg::Sample { snapshot: Box::new(s), recording: None }),
            Action::Tick => Some(Msg::Tick),
            Action::Finish => Some(Msg::SourceFinished),
            Action::Resize(w, h) => {
                terminal.backend_mut().resize(w, h);
                terminal.autoresize().unwrap();
                None
            }
        };
        let mut effect = msg.and_then(|msg| model.update(msg));
        if let Some(Effect::Hold(hold)) = &effect {
            held = hold.keys.len();
            let answer = source.hold(&hold.keys, hold.limit);
            effect = model.update(Msg::Held(answer));
        }
        // Whoever is paused is so for an experiment, and only as long as that says.
        prop_assert!(effect.is_none() || !matches!(effect, Some(Effect::Hold(_))));
        let paused = model.experiment.as_ref().is_some_and(|e| e.progress().1);
        prop_assert_eq!(held > 0, paused);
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

    /// Long enough for a map, which is there from the start.
    #[test]
    fn random_sessions_on_the_map_preserve_them_as_well(
        seed in any::<u64>(),
        primed in 110usize..260,
        actions in prop::collection::vec(action(), 1..50),
    ) {
        let unfold = Action::Key(KeyCode::Char('a'), KeyModifiers::NONE);
        session(seed, 200, primed, false, std::iter::once(unfold).chain(actions).collect())?;
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        // Every step of these is a picture that rays are sent for.
        cases: std::env::var("OMNI_MONKEY_CASES").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(24).div_ceil(4),
        ..ProptestConfig::default()
    })]

    #[test]
    fn random_sessions_on_the_land_preserve_them_too(
        seed in any::<u64>(),
        history in 4usize..400,
        primed in 0usize..400,
        actions in prop::collection::vec(action(), 1..30),
    ) {
        let open = Action::Key(KeyCode::Char('o'), KeyModifiers::NONE);
        session(seed, history, primed, false, std::iter::once(open).chain(actions).collect())?;
    }
}

/// What can happen to several machines.
#[derive(Clone, Debug)]
enum Fate {
    Act(Action),
    /// A round, and who answers it at once.
    Round([bool; 3]),
    /// A late answer.
    Late(usize),
    Gone(usize),
    Back(usize),
}

fn fate() -> impl Strategy<Value = Fate> {
    prop_oneof![
        12 => action().prop_map(Fate::Act),
        2 => prop::sample::select(vec!['M', '1', '2', '3', ' ']).prop_map(|c| Fate::Act(Action::Key(KeyCode::Char(c), KeyModifiers::NONE))),
        8 => any::<[bool; 3]>().prop_map(Fate::Round),
        2 => (0usize..3).prop_map(Fate::Late),
        1 => (0usize..3).prop_map(Fate::Gone),
        2 => (0usize..3).prop_map(Fate::Back),
    ]
}

/// The same abuse for several machines that come and go.
fn session_of_all(seed: u64, history: usize, fates: Vec<Fate>) -> Result<(), TestCaseError> {
    let names: [Arc<str>; 3] = ["a", "b", "c"].map(Into::into);
    let laws = ["cpu@a > 40 -> cpu@b > 40 within 9s", "cpu@c < 50"].map(|l| read_among(l, &names).unwrap());
    let config = Config { history, theme_count: 4, ..Config::default() };
    let mut sky = Constellation::new(names.iter().map(|n| &**n), config, laws.into());
    let mut stories = [0, 1, 2].map(|i| Fiction::new(i, seed.wrapping_add(i), i as u32 * 3));
    let (mut here, mut owes, mut round) = ([false; 3], [None; 3], 0);
    let themes = Theme::all();
    let mut terminal = Terminal::new(TestBackend::new(164, 50)).unwrap();
    let mut state = ViewState::default();
    let asked = |round: u64| 1_000_000 + round * 1_000;
    for fate in fates {
        let mut answers = Vec::new();
        let (mut signal, mut quitting) = (None, false);
        match fate {
            Fate::Act(Action::Key(code, mods)) => {
                quitting = code == KeyCode::Char('q');
                signal = Some(Signal::Key(KeyEvent::new(code, mods)));
            }
            Fate::Act(Action::Click(x, y)) => {
                let click = mouse(MouseEventKind::Down(MouseButton::Left), x, y);
                let below = sky.focus.is_some();
                signal = if below { state.hit_test(click).map(Signal::Model) } else { state.hit_test_all(click) };
            }
            Fate::Act(Action::Scroll(x, y, down)) => {
                let kind = if down { MouseEventKind::ScrollDown } else { MouseEventKind::ScrollUp };
                let below = sky.focus.is_some();
                let turn = mouse(kind, x, y);
                signal = if below { state.hit_test(turn).map(Signal::Model) } else { state.hit_test_all(turn) };
            }
            Fate::Act(Action::Resize(w, h)) => {
                terminal.backend_mut().resize(w, h);
                terminal.autoresize().unwrap();
            }
            Fate::Act(_) => signal = Some(Signal::Tick),
            Fate::Round(quick) => {
                sky.update(Signal::News(News::Round { round, asked: asked(round), wall: asked(round) }));
                for machine in 0..3 {
                    if here[machine] && owes[machine].is_none() {
                        owes[machine] = Some(round);
                        answers.extend(quick[machine].then_some(machine));
                    }
                }
                round += 1;
            }
            Fate::Late(machine) => answers.push(machine),
            Fate::Gone(machine) => {
                (here[machine], owes[machine]) = (false, None);
                signal = Some(Signal::News(News::Gone {
                    machine,
                    why: "it hung up".into(),
                    at: asked(round),
                    again: asked(round),
                }));
            }
            Fate::Back(machine) if !here[machine] => {
                here[machine] = true;
                let host = Box::new(stories[machine].host().clone());
                signal =
                    Some(Signal::News(News::Here { machine, at: asked(round), host, kind: SourceKind::Synthetic }));
            }
            Fate::Back(_) => {}
        }
        for machine in answers {
            let Some(round) = owes[machine].take() else { continue };
            let (way, snapshot) = stories[machine].answer(asked(round));
            let (between, snapshot) = ((asked(round), asked(round) + way), Box::new(snapshot));
            sky.update(Signal::News(News::Answer { machine, round, between, bytes: 9, snapshot }));
        }
        let effect = signal.and_then(|signal| sky.update(signal));
        // Whatever is asked for, nothing is done to a machine that is only watched.
        prop_assert!(matches!(effect, None | Some(Effect::Quit | Effect::SetInterval(_))), "{effect:?}");
        prop_assert!(quitting || !matches!(effect, Some(Effect::Quit)));
        if quitting && effect.is_some() {
            break;
        }
        // The moment on display is one there was, and the machine that is looked at shows the same.
        prop_assert!(sky.cursor.is_none_or(|c| sky.time_of(c).is_some()));
        prop_assert!(sky.selected < 3 && sky.theme < 4 && sky.judged() <= round);
        if let Some(i) = sky.focus {
            let model = sky.members[i].model.as_ref().expect("nobody can be visited who was never there");
            check_invariants(model, None, false)?;
        }
        for pair in sky.journal().iter().zip(sky.journal().iter().skip(1)) {
            prop_assert!(!pair.1.when.before(&pair.0.when), "the later one stands later");
        }
        for law in sky.laws.list() {
            prop_assert!(sky.judged() == 0 || law.at(sky.judged() - 1).is_some());
        }
        let theme = &themes[sky.theme % themes.len()];
        terminal.draw(|f| view_all(f, &sky, theme, ColorDepth::Ansi256, &mut state)).unwrap();
    }
    Ok(())
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: std::env::var("OMNI_MONKEY_CASES").ok().and_then(|v| v.parse().ok()).unwrap_or(24),
        ..ProptestConfig::default()
    })]

    #[test]
    fn several_machines_that_come_and_go_preserve_theirs(
        seed in 0u64..1_000_000,
        history in 4usize..60,
        fates in prop::collection::vec(fate(), 1..150),
    ) {
        session_of_all(seed, history, fates)?;
    }
}
