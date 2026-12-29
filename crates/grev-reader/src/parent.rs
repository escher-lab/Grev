//! The program's side of the reading helper: starting it inside its lock, giving it files, and
//! stopping it when it takes too long, holds too much memory or fails. One helper reads a batch
//! of files, then goes, so that its memory goes back to the system.
//!
//! A file that makes the helper fail is answered as unreadable, with a code, and the next file
//! is read by a new helper. If the helper cannot be locked in, there is none, and nothing is
//! read: the answer is then [`codes::NOT_LOCKED`], with what stood in the way. The helper ends
//! when its input does, and with this program however that ends.

use std::io::{self, BufReader, PipeWriter};
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use grev_docs::helper::{self, Answer, ReadFiles, Refusal, Request};
use grev_docs::reading::{Reading, codes};
use grev_sandbox::{Locked, Start};

/// The name Windows knows the helper's container by. Windows keeps a list of these, so whatever
/// takes the program off a computer has to take this one off the list: see
/// [`grev_sandbox::forget`].
const CONTAINER: &str = "io.github.escher-lab.grev.reader";

/// What the helper may take before it is stopped.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// How long a file may take to give its first page, starting the engines included.
    pub first_page: Duration,
    /// How long each later page may take.
    pub each_page: Duration,
    /// The most memory the helper may hold, in bytes.
    pub memory: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            first_page: Duration::from_secs(60),
            each_page: Duration::from_secs(30),
            memory: 1024 * 1024 * 1024,
        }
    }
}

/// How long the helper may take to say that it is there. It loads nothing before it does.
const TO_START: Duration = Duration::from_secs(60);

/// How often the helper's memory is looked at while it reads.
const WATCH: Duration = Duration::from_millis(50);

/// A helper at work. It ends when this is dropped.
struct Running {
    locked: Locked,
    input: PipeWriter,
    frames: Receiver<io::Result<Option<Vec<u8>>>>,
}

/// Reads files through a helper process: `program` started with `arguments`.
pub struct HelperReader {
    program: PathBuf,
    arguments: Vec<String>,
    limits: Limits,
    running: Option<Running>,
}

impl HelperReader {
    pub fn new(program: PathBuf, arguments: Vec<String>) -> Self {
        Self {
            program,
            arguments,
            limits: Limits::default(),
            running: None,
        }
    }

    pub fn with_limits(mut self, limits: Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Starts a helper inside the lock, and waits for it to say that it is. If it does not, the
    /// answer is what went wrong.
    fn start(&mut self) -> Result<(), String> {
        let variables: Vec<_> = crate::named_folder()
            .map(|folder| (crate::NATIVE_DIR, folder.into_os_string()))
            .into_iter()
            .collect();
        let (locked, input, output) = grev_sandbox::start(&Start {
            container: CONTAINER,
            program: &self.program,
            arguments: &self.arguments,
            variables: &variables,
            may_read: &crate::native_files(&crate::folders_of(Some(&self.program))),
            // A helper that holds too much is stopped at the next look. This is for one that
            // takes far more than that before anybody has looked.
            most_memory: self.limits.memory.saturating_mul(2),
        })
        .map_err(|error| error.to_string())?;

        let (sender, frames) = mpsc::sync_channel(8);
        std::thread::spawn(move || {
            let mut output = BufReader::new(output);
            loop {
                let frame = helper::read_frame(&mut output);
                let more = matches!(frame, Ok(Some(_)));
                if sender.send(frame).is_err() || !more {
                    break;
                }
            }
        });
        self.running = Some(Running {
            locked,
            input,
            frames,
        });

        match self.next_answer(Instant::now() + TO_START) {
            Ok(Answer::Ready) => Ok(()),
            Ok(Answer::Refused { detail, .. }) | Err(Refusal { detail, .. }) => {
                Err(detail.unwrap_or_else(|| "the reading helper did not answer".to_owned()))
            }
            Ok(_) => Err("the reading helper did not say that it is locked in".to_owned()),
        }
    }

    /// That the helper has held more memory than it may, if it has.
    fn too_much(&self) -> Option<Refusal> {
        let held = self.running.as_ref()?.locked.most_held();
        (held > self.limits.memory).then(|| {
            Refusal::new(
                codes::TOO_DEMANDING,
                Some(format!("the reading helper held {} MB", held >> 20)),
            )
        })
    }

    /// Why the helper went: it was refused more memory, it crashed, or it was stopped from
    /// outside.
    fn gone(&self) -> Refusal {
        self.too_much().unwrap_or_else(|| {
            // Its output ends a moment before it does itself.
            let ended = self
                .running
                .as_ref()
                .and_then(|running| running.locked.ended_within(Duration::from_secs(1)));
            Refusal::new(
                codes::HELPER_FAILED,
                Some(match ended {
                    Some(status) => format!("the reading helper stopped: {status}"),
                    None => "the reading helper stopped answering".to_owned(),
                }),
            )
        })
    }

    /// The helper's next frame, watching the clock and the helper's memory while it comes.
    fn next_frame(&self, deadline: Instant) -> Result<Vec<u8>, Refusal> {
        let running = self
            .running
            .as_ref()
            .ok_or_else(|| Refusal::new(codes::HELPER_FAILED, None))?;
        loop {
            let now = Instant::now();
            if now >= deadline {
                return Err(Refusal::new(codes::TIMED_OUT, None));
            }
            match running.frames.recv_timeout((deadline - now).min(WATCH)) {
                Ok(Ok(Some(frame))) => return Ok(frame),
                Ok(Ok(None) | Err(_)) | Err(RecvTimeoutError::Disconnected) => {
                    return Err(self.gone());
                }
                Err(RecvTimeoutError::Timeout) => {
                    if let Some(refusal) = self.too_much() {
                        return Err(refusal);
                    }
                }
            }
        }
    }

    fn next_answer(&self, deadline: Instant) -> Result<Answer, Refusal> {
        serde_json::from_slice(&self.next_frame(deadline)?).map_err(|error| {
            Refusal::new(
                codes::HELPER_FAILED,
                Some(format!("the reading helper said: {error}")),
            )
        })
    }

    fn exchange(
        &mut self,
        request: &Request,
        bytes: &[u8],
    ) -> Result<(Reading, Vec<Vec<u8>>), Refusal> {
        let running = self
            .running
            .as_mut()
            .ok_or_else(|| Refusal::new(codes::HELPER_FAILED, None))?;
        let sent = helper::write_message(&mut running.input, request)
            .and_then(|()| helper::write_frame(&mut running.input, bytes));
        if sent.is_err() {
            return Err(self.gone());
        }
        let mut deadline = Instant::now() + self.limits.first_page;
        loop {
            match self.next_answer(deadline)? {
                // It says this once, before it is given anything.
                Answer::Ready => {}
                Answer::Progress { .. } => deadline = Instant::now() + self.limits.each_page,
                Answer::Refused { code, detail } => return Err(Refusal { code, detail }),
                Answer::Read { reading } => {
                    let mut pictures = Vec::with_capacity(reading.pictures.len());
                    for _ in &reading.pictures {
                        pictures.push(self.next_frame(deadline)?);
                    }
                    return Ok((*reading, pictures));
                }
            }
        }
    }
}

impl ReadFiles for HelperReader {
    fn check(&mut self) -> Result<(), Refusal> {
        if self.running.is_some() {
            return Ok(());
        }
        self.start().map_err(|why| {
            self.running = None;
            Refusal::new(codes::NOT_LOCKED, Some(why))
        })
    }

    fn read(
        &mut self,
        request: &Request,
        bytes: &[u8],
    ) -> Result<(Reading, Vec<Vec<u8>>), Refusal> {
        self.check()?;
        let outcome = self.exchange(request, bytes);
        let failed = matches!(&outcome, Err(refusal)
            if [codes::TIMED_OUT, codes::TOO_DEMANDING, codes::HELPER_FAILED]
                .contains(&refusal.code.as_str()));
        // A helper that failed one file is not trusted with the next. Nor does the next one pay
        // for what this one took: the most a helper has held is counted from its start.
        if failed || self.too_much().is_some() {
            self.running = None;
        }
        outcome
    }

    fn rest(&mut self) {
        if let Some(Running { locked, input, .. }) = self.running.take() {
            // The end of its input tells the helper to go; it is made to if it does not.
            drop(input);
            let _ = locked.ended_within(Duration::from_secs(2));
        }
    }
}
