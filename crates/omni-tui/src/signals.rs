//! Termination signals, delivered to the event loop as messages.
//!
//! By default SIGTERM, SIGHUP and SIGINT end the process on the spot, so the
//! terminal would stay in raw mode on the alternate screen. Here they arrive on
//! a channel instead: the loop returns, the terminal is restored, the recording
//! is flushed, and only then does [`terminate`] end the process the way the signal
//! would have. (Typing Ctrl-C in raw mode is a key press, not a SIGINT.)

use crossbeam_channel::Receiver;
use std::io;

/// Receives termination signals from the moment it is installed.
pub struct ExitSignals {
    received: Receiver<i32>,
}

impl ExitSignals {
    /// Takes over SIGTERM, SIGHUP and SIGINT for the rest of the process.
    #[cfg(unix)]
    pub fn install() -> io::Result<Self> {
        use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};

        let mut signals = signal_hook::iterator::Signals::new([SIGTERM, SIGHUP, SIGINT])?;
        let (tx, received) = crossbeam_channel::bounded(1);
        std::thread::Builder::new().name("omni-signals".into()).spawn(move || {
            for signal in signals.forever() {
                if tx.send(signal).is_err() {
                    break;
                }
            }
        })?;
        Ok(Self { received })
    }

    /// There are no such signals here: the channel stays silent.
    #[cfg(not(unix))]
    pub fn install() -> io::Result<Self> {
        Ok(Self { received: crossbeam_channel::never() })
    }

    /// The channel the signal numbers arrive on.
    pub fn received(&self) -> &Receiver<i32> {
        &self.received
    }
}

/// Makes this process outlive the signals that would end it, for as long as it has
/// somebody to let go of.
#[cfg(unix)]
pub fn withstand() -> io::Result<()> {
    use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
    for signal in [SIGTERM, SIGHUP, SIGINT] {
        signal_hook::flag::register(signal, std::sync::Arc::default())?;
    }
    Ok(())
}

/// There are no such signals here.
#[cfg(not(unix))]
pub fn withstand() -> io::Result<()> {
    Ok(())
}

/// Ends the process as `signal` does by default, so that a parent process sees
/// the signal and not an ordinary exit.
#[cfg(unix)]
pub fn terminate(signal: i32) -> io::Result<()> {
    signal_hook::low_level::emulate_default_handler(signal)
}

/// Never called: no signal arrives here.
#[cfg(not(unix))]
pub fn terminate(_signal: i32) -> io::Result<()> {
    Ok(())
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use signal_hook::consts::{SIGHUP, SIGTERM};
    use std::time::Duration;

    #[test]
    fn signals_become_messages_instead_of_killing_the_process() {
        let signals = ExitSignals::install().unwrap();
        for signal in [SIGTERM, SIGHUP] {
            signal_hook::low_level::raise(signal).unwrap();
            assert_eq!(signals.received().recv_timeout(Duration::from_secs(10)), Ok(signal));
        }
    }
}
