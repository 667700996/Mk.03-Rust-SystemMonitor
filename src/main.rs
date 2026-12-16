mod app;
mod monitor;
mod ui;

use app::App;

use anyhow::{Result, bail};
use crossbeam_channel::TryRecvError;
use ratatui::{
    DefaultTerminal,
    crossterm::{
        event::{self, DisableMouseCapture, EnableMouseCapture, Event},
        execute,
    },
};
use std::{io, panic, time::Duration};

/// 입력이 없을 때 새 통계를 확인하는 주기. 키 입력은 기다리지 않고 바로 처리된다.
const POLL_INTERVAL: Duration = Duration::from_millis(50);
const HISTORY_POINTS: usize = 100;

fn main() -> Result<()> {
    let mut terminal = ratatui::try_init()?;
    // ratatui의 패닉 훅은 마우스 캡처를 해제하지 않으므로 직접 추가한다.
    let hook = panic::take_hook();
    panic::set_hook(Box::new(move |info| {
        let _ = execute!(io::stdout(), DisableMouseCapture);
        hook(info);
    }));

    let app = App::new(HISTORY_POINTS);
    let result = run_app(&mut terminal, app);

    // 실행 중 오류가 났더라도 터미널은 항상 복구한다.
    let _ = execute!(io::stdout(), DisableMouseCapture);
    ratatui::restore();
    result
}

fn run_app(terminal: &mut DefaultTerminal, mut app: App) -> Result<()> {
    execute!(io::stdout(), EnableMouseCapture)?;
    let (stats_rx, interval_tx) = monitor::spawn(Duration::from_millis(app.tick_ms));
    let mut needs_redraw = true;

    loop {
        if needs_redraw {
            terminal.draw(|f| ui::draw(f, &mut app))?;
            needs_redraw = false;
        }

        if event::poll(POLL_INTERVAL)? {
            match event::read()? {
                Event::Key(key) => {
                    let tick_ms = app.tick_ms;
                    app.on_key_event(key);
                    if app.tick_ms != tick_ms {
                        // 수집 스레드가 죽었다면 아래 try_recv에서 오류로 처리된다.
                        let _ = interval_tx.send(Duration::from_millis(app.tick_ms));
                    }
                    needs_redraw = true;
                }
                Event::Mouse(mouse) => needs_redraw |= app.on_mouse_event(mouse),
                Event::Resize(..) => needs_redraw = true,
                _ => {}
            }
        }

        if app.should_quit {
            return Ok(());
        }

        match stats_rx.try_recv() {
            Ok(stats) => {
                app.on_tick(stats);
                needs_redraw = true;
            }
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => bail!("시스템 정보 수집 스레드가 중단되었습니다"),
        }
    }
}
