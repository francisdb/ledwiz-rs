//! A second process that switches everything off when the program can't: an
//! LED-Wiz has no time limit of its own, and a solenoid that stays on burns
//! out.
//!
//! It listens to the program through a pipe, which closes however the
//! program ends. The guard process is usually the program itself, started
//! with a hidden command:
//!
//! ```no_run
//! use std::time::Duration;
//! use ledwiz::{Level, LedWiz, guard};
//!
//! fn main() -> Result<(), Box<dyn std::error::Error>> {
//!     let args: Vec<String> = std::env::args().collect();
//!     if let [_, command, path] = args.as_slice() {
//!         if command == "guard" {
//!             let input = std::io::BufReader::new(std::io::stdin());
//!             guard::serve(path, input, || LedWiz::open_path(path))?;
//!             return Ok(());
//!         }
//!     }
//!     let device = ledwiz::find()?.into_iter().next().ok_or("no LED-Wiz")?;
//!     let mut board = device.open()?;
//!     let mut command = std::process::Command::new(std::env::current_exe()?);
//!     command.args(["guard", &device.path]);
//!     let mut guard = guard::Guard::start(command)?;
//!
//!     let time = Duration::from_millis(100);
//!     guard.arm(time)?;
//!     board.set(21, Level::FULL)?;
//!     std::thread::sleep(time);
//!     board.all_off()?;
//!     guard.disarm()?;
//!     Ok(())
//! }
//! ```

use std::io::{BufRead, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use crate::{Error, LedWiz, Result, Transport};

/// How much longer than announced an output may be on.
const GRACE: Duration = Duration::from_millis(1000);
/// How long to keep trying to switch off.
const PERSIST: Duration = Duration::from_secs(10);

/// The program's side.
///
/// Dropping it ends the guard process, which first switches everything off
/// unless [`disarm`](Self::disarm) was the last word. Drop the board
/// first, so that the guard still watches while it switches off.
pub struct Guard {
    child: Child,
    pipe: Option<ChildStdin>,
}

impl Guard {
    /// Starts the guard process, which has to call [`serve`] with its
    /// standard input.
    pub fn start(mut command: Command) -> Result<Self> {
        command.stdin(Stdio::piped()).stdout(Stdio::null());
        // Ctrl+C in the terminal is for the program, not for its guard.
        #[cfg(unix)]
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, 0x0800_0200);
        let mut child = command.spawn().map_err(Error::GuardStart)?;
        let pipe = child.stdin.take();
        Ok(Self { child, pipe })
    }

    fn say(&mut self, words: &str) -> Result<()> {
        let pipe = self.pipe.as_mut().ok_or(Error::GuardGone)?;
        writeln!(pipe, "{words}").map_err(|_| Error::GuardGone)
    }

    /// Something is about to be on for this long. The guard switches
    /// everything off when it takes a second longer. When this fails,
    /// nothing should go on.
    pub fn arm(&mut self, time: Duration) -> Result<()> {
        self.say(&format!("on {}", time.as_millis()))
    }

    /// Everything is off again.
    pub fn disarm(&mut self) -> Result<()> {
        self.say("off")
    }
}

impl Drop for Guard {
    fn drop(&mut self) {
        // Without a word it switches everything off, which is right when
        // the program could not say it is off.
        self.pipe = None;
        let _ = self.child.wait();
    }
}

/// What a guard process had to do.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// The program switched everything off itself.
    NothingToDo,
    /// The program left something on.
    SwitchedOff,
}

/// The guard process itself: returns when the program at the other end of
/// `input` has ended.
///
/// `name` is what the log calls the board. `open` opens it, only when the
/// guard has to act, and again when that fails; the program may still have
/// it open too.
pub fn serve<T: Transport>(
    name: &str,
    input: impl BufRead + Send + 'static,
    mut open: impl FnMut() -> Result<LedWiz<T>>,
) -> Result<Outcome> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for line in input.lines().map_while(std::result::Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    let mut deadline: Option<Instant> = None;
    let mut outcome = Outcome::NothingToDo;
    loop {
        let wait = deadline.map_or(Duration::MAX, |d| {
            d.saturating_duration_since(Instant::now())
        });
        match rx.recv_timeout(wait) {
            Ok(line) => {
                deadline = line
                    .strip_prefix("on ")
                    .map(|ms| ms.parse().unwrap_or(0))
                    .map(|ms| Instant::now() + Duration::from_millis(ms) + GRACE);
            }
            Err(RecvTimeoutError::Timeout) => {
                log::warn!("the program left an output of {name} on: switching everything off");
                switch_off(&mut open)?;
                outcome = Outcome::SwitchedOff;
                deadline = None;
            }
            Err(RecvTimeoutError::Disconnected) => {
                if deadline.is_some() {
                    log::warn!(
                        "the program ended with an output of {name} on: switching everything off"
                    );
                    switch_off(&mut open)?;
                    outcome = Outcome::SwitchedOff;
                }
                return Ok(outcome);
            }
        }
    }
}

fn switch_off<T: Transport>(open: &mut impl FnMut() -> Result<LedWiz<T>>) -> Result<()> {
    let start = Instant::now();
    loop {
        // Opening it is what switches everything off.
        match open() {
            Err(_) if start.elapsed() < PERSIST => {
                std::thread::sleep(Duration::from_millis(50));
            }
            result => return result.map(|_| ()),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::io::{self, BufReader, Cursor};
    use std::sync::{Arc, Mutex};

    use super::*;
    use crate::Packet;

    #[derive(Clone, Default)]
    struct Paper(Arc<Mutex<Vec<Packet>>>);
    impl Transport for Paper {
        fn write(&mut self, packet: &Packet) -> io::Result<()> {
            self.0.lock().unwrap().push(*packet);
            Ok(())
        }
    }

    fn served(words: &'static str) -> (Outcome, usize) {
        let paper = Paper::default();
        let open = || LedWiz::new(paper.clone());
        let outcome = serve("a test", Cursor::new(words), open).unwrap();
        let packets = paper.0.lock().unwrap().len();
        (outcome, packets)
    }

    #[test]
    fn it_acts_only_when_something_is_left_on() {
        assert_eq!(served(""), (Outcome::NothingToDo, 0));
        assert_eq!(served("on 100\noff\n"), (Outcome::NothingToDo, 0));
        assert_eq!(served("on 100\n"), (Outcome::SwitchedOff, 2));
        assert_eq!(served("on 100\noff\non 100\n"), (Outcome::SwitchedOff, 2));
    }

    #[test]
    fn it_acts_when_the_program_hangs() {
        let (reader, mut writer) = io::pipe().unwrap();
        let paper = Paper::default();
        let seen = paper.clone();
        let guard = std::thread::spawn(move || {
            serve("a test", BufReader::new(reader), || {
                LedWiz::new(paper.clone())
            })
        });
        writer.write_all(b"on 10\n").unwrap();
        let start = Instant::now();
        while seen.0.lock().unwrap().len() < 2 {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(start.elapsed() >= GRACE);
        drop(writer);
        assert_eq!(guard.join().unwrap().unwrap(), Outcome::SwitchedOff);
    }

    #[test]
    fn it_tries_again_when_the_board_does_not_open() {
        let mut attempts = 0;
        let open = || {
            attempts += 1;
            if attempts < 3 {
                return Err(Error::NotLedWiz("nowhere".into()));
            }
            LedWiz::new(Paper::default())
        };
        let outcome = serve("a test", Cursor::new("on 100\n"), open).unwrap();
        assert_eq!((outcome, attempts), (Outcome::SwitchedOff, 3));
    }
}
