//! A replayed session must be indistinguishable from the session it records.
//!
//! This drives the real sampler thread with a real recorder writing a real
//! file, replays that file through the real replay source and sampler, feeds
//! both streams through the reducer, and demands that every derived
//! statistic, every detected anomaly and every rendered process row agree.

use omni_collect::recording::{RecordingReader, Tail};
use omni_collect::{RecordingWriter, ReplaySource, Sampler, SamplerEvent, Source, SyntheticSource};
use omni_tui::app::{Config, Model, Msg};
use omni_tui::ui::theme::{ColorDepth, Theme};
use omni_tui::ui::{ViewState, view};
use ratatui::Terminal;
use ratatui::backend::TestBackend;
use std::fs::File;
use std::io::BufWriter;
use std::time::Duration;

const FRAMES: usize = 180;

#[allow(clippy::vec_box)] // the sampler hands snapshots over boxed; keep them that way
fn collect(sampler: &Sampler, n: usize) -> Vec<Box<omni_collect::Snapshot>> {
    let mut out = Vec::with_capacity(n);
    while out.len() < n {
        match sampler.events().recv_timeout(Duration::from_secs(20)).expect("sampler stalled") {
            SamplerEvent::Snapshot { snapshot, .. } => out.push(snapshot),
            SamplerEvent::Finished => break,
            SamplerEvent::Held(_) => {}
            SamplerEvent::RecorderFailed(e) => panic!("recorder failed: {e}"),
        }
    }
    out
}

#[allow(clippy::vec_box)]
fn model_from(
    host: omni_collect::HostInfo,
    kind: omni_collect::SourceKind,
    frames: Vec<Box<omni_collect::Snapshot>>,
) -> Model {
    let mut model = Model::new(host, kind, &Config { theme_count: 4, ..Config::default() });
    for snapshot in frames {
        model.update(Msg::Sample { snapshot, recording: None });
    }
    model
}

fn processes_panel(model: &Model) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(170, 50)).unwrap();
    terminal.draw(|f| view(f, model, &Theme::nebula(), ColorDepth::TrueColor, &mut ViewState::default())).unwrap();
    let buf = terminal.backend().buffer();
    // Everything below the header row, which legitimately differs (DEMO vs REPLAY).
    (1..buf.area.height).map(|y| (0..buf.area.width).map(|x| buf[(x, y)].symbol().to_owned()).collect()).collect()
}

#[test]
fn replay_is_indistinguishable_from_the_original() {
    let dir = std::env::temp_dir().join(format!("omni-equivalence-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("session.omni");

    // 1. Record a live-paced synthetic session through the real sampler thread.
    let source = SyntheticSource::new(2026);
    let host = source.host().clone();
    let writer = RecordingWriter::new(BufWriter::new(File::create(&path).unwrap()), &host).unwrap();
    let sampler = Sampler::spawn(Box::new(source), Duration::from_millis(1), Some(writer));
    let original = collect(&sampler, FRAMES);
    drop(sampler); // joins the thread, flushing the file

    // 2. Replay it, as fast as the format allows.
    let replay = ReplaySource::open(&path, 1000.0).unwrap();
    assert_eq!(replay.host(), &host, "host header must survive");
    let sampler = Sampler::spawn::<File>(Box::new(replay), Duration::from_millis(1), None);
    let replayed = collect(&sampler, FRAMES);
    drop(sampler);
    assert!(replayed.len() >= FRAMES - 1, "recorded {} frames, replayed {}", original.len(), replayed.len());
    let n = replayed.len();
    assert_eq!(&original[..n], &replayed[..], "decoded snapshots must be bit-identical");

    // 3. The derived state of both models must agree exactly.
    let a = model_from(host.clone(), omni_collect::SourceKind::Synthetic, original[..n].to_vec());
    let b = model_from(host, omni_collect::SourceKind::Replay, replayed);
    for (sa, sb) in [(&a.history.cpu, &b.history.cpu), (&a.history.mem, &b.history.mem), (&a.history.rx, &b.history.rx)]
    {
        assert_eq!(sa.mean(), sb.mean());
        assert_eq!(sa.p95(), sb.p95());
        assert_eq!(sa.peak(), sb.peak());
    }
    let titles = |m: &Model| m.events.events().iter().map(|e| e.title.clone()).collect::<Vec<_>>();
    assert_eq!(titles(&a), titles(&b), "anomaly detection must be reproducible");
    assert!(!titles(&a).is_empty(), "the demo session should contain anomalies");
    assert_eq!(processes_panel(&a), processes_panel(&b), "rendered frames must match");

    // Forecasts are functions of the samples, down to the last bit.
    for seq in a.history.first_seq()..n as u64 {
        let (x, y) = (a.outlook.as_ref().unwrap().at(seq).unwrap(), b.outlook.as_ref().unwrap().at(seq).unwrap());
        assert!(x.cpu == y.cpu && x.mem == y.mem && x.twins == y.twins, "forecast of sample {seq}");
        assert_eq!(x.cpu.is_some(), seq >= 29);
    }

    // 4. The file is compact and clean.
    let bytes = std::fs::read(&path).unwrap();
    let per_frame = bytes.len() / FRAMES;
    assert!(per_frame < 400, "{per_frame} B/frame");
    let mut reader = RecordingReader::new(bytes).unwrap();
    let recorded: Vec<_> = reader.by_ref().map(Box::new).collect();
    // The sampler may be a sample or three ahead of whoever takes them when it is told to stop.
    assert!((0..=3).contains(&(recorded.len() - original.len())), "{} recorded", recorded.len());
    assert!(recorded[..original.len()] == original[..] && reader.tail() == Some(Tail::Clean));
    std::fs::remove_dir_all(&dir).unwrap();
}
