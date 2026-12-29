//! RAII terminal lifecycle.
//!
//! Raw mode, the alternate screen and mouse capture are process-global
//! state that *must* be undone, or the user's shell is left unusable. The
//! guard restores them on every exit path: normal return, `?` error
//! propagation (via `Drop`), termination signals (which
//! [`signals`](crate::signals) turns into a normal return), and panics (via a
//! chained panic hook, since ratatui's own hook does not know about mouse
//! capture).

use ratatui::DefaultTerminal;
use ratatui::crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use ratatui::crossterm::execute;
use std::io;
use std::mem::ManuallyDrop;
use std::panic;

/// Owns the terminal for the lifetime of the UI.
pub struct TerminalGuard {
    /// Never dropped: ratatui's own `Drop` prints to stderr when it cannot show
    /// the cursor, and after a hang-up that print panics.
    terminal: ManuallyDrop<DefaultTerminal>,
}

impl TerminalGuard {
    /// Enters raw mode and the alternate screen, and enables the mouse.
    pub fn enter() -> io::Result<Self> {
        let terminal = ratatui::try_init()?;
        let previous = panic::take_hook();
        panic::set_hook(Box::new(move |info| {
            let _ = execute!(io::stdout(), DisableMouseCapture);
            previous(info);
        }));
        execute!(io::stdout(), EnableMouseCapture)?;
        Ok(Self { terminal: ManuallyDrop::new(terminal) })
    }

    /// The terminal to draw on.
    pub fn terminal(&mut self) -> &mut DefaultTerminal {
        &mut self.terminal
    }
}

impl Drop for TerminalGuard {
    fn drop(&mut self) {
        // Failures are ignored, not printed (as `ratatui::restore` would): once
        // the terminal has hung up there is nowhere to print to, and a panic
        // here would lose the end of a recording.
        let _ = execute!(io::stdout(), DisableMouseCapture);
        let _ = ratatui::try_restore();
        let _ = self.terminal.show_cursor();
    }
}
