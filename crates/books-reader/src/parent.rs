//! The program's side of the reading helper: starting it, giving it files, and stopping it when
//! it takes too long, holds too much memory or fails. One helper reads a batch of files, then
//! goes, so that its memory goes back to the system.
//!
//! A file that makes the helper fail is answered as unreadable, with a code, and the next file
//! is read by a new helper. On Windows the helper runs in a job object that ends it if this
//! program ends first; on every system it ends when its input does.

use std::io::{self, BufReader};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

use books_docs::helper::{self, Answer, ReadFiles, Refusal, Request};
use books_docs::reading::{Reading, codes};

/// What the helper may take before it is stopped.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// How long a file may take to give its first page, starting the engines included.
    pub first_page: Duration,
    /// How long each later page may take.
    pub each_page: Duration,
    /// The most memory the helper may hold, in bytes. Where the system cannot say how much a
    /// process holds, only the time limits apply.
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

/// How often the helper's memory is looked at while it reads.
const WATCH: Duration = Duration::from_millis(50);

struct Running {
    child: Child,
    input: ChildStdin,
    frames: Receiver<io::Result<Option<Vec<u8>>>>,
    #[cfg(windows)]
    _job: Option<win32job::Job>,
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

    fn start(&self) -> io::Result<Running> {
        let mut command = Command::new(&self.program);
        command
            .args(&self.arguments)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        #[cfg(windows)]
        {
            // The helper talks through its pipes, so it never needs a console window.
            use std::os::windows::process::CommandExt;
            const CREATE_NO_WINDOW: u32 = 0x0800_0000;
            command.creation_flags(CREATE_NO_WINDOW);
        }
        let mut child = command.spawn()?;
        #[cfg(windows)]
        let job = {
            use std::os::windows::io::AsRawHandle;
            let mut info = win32job::ExtendedLimitInfo::new();
            info.limit_kill_on_job_close();
            // Without the job, the helper still ends when its input does.
            win32job::Job::create_with_limit_info(&info)
                .ok()
                .filter(|job| job.assign_process(child.as_raw_handle() as isize).is_ok())
        };
        let output = child
            .stdout
            .take()
            .ok_or_else(|| io::Error::other("no output"))?;
        let input = child
            .stdin
            .take()
            .ok_or_else(|| io::Error::other("no input"))?;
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
        Ok(Running {
            child,
            input,
            frames,
            #[cfg(windows)]
            _job: job,
        })
    }

    /// Ends the helper at once.
    fn stop(&mut self) {
        if let Some(mut running) = self.running.take() {
            let _ = running.child.kill();
            let _ = running.child.wait();
        }
    }

    /// Why the helper went: it crashed, or was stopped from outside.
    fn gone(&mut self) -> Refusal {
        let status = self
            .running
            .as_mut()
            .and_then(|running| running.child.try_wait().ok().flatten());
        Refusal::new(
            codes::HELPER_FAILED,
            Some(match status {
                Some(status) => format!("the reading helper stopped: {status}"),
                None => "the reading helper stopped answering".to_owned(),
            }),
        )
    }

    /// The helper's next frame, watching the clock and the helper's memory while it comes.
    fn next_frame(&mut self, deadline: Instant) -> Result<Vec<u8>, Refusal> {
        loop {
            let running = self
                .running
                .as_mut()
                .ok_or_else(|| Refusal::new(codes::HELPER_FAILED, None))?;
            let now = Instant::now();
            if now >= deadline {
                return Err(Refusal::new(codes::TIMED_OUT, None));
            }
            match running.frames.recv_timeout((deadline - now).min(WATCH)) {
                Ok(Ok(Some(frame))) => return Ok(frame),
                Ok(Ok(None) | Err(_)) | Err(RecvTimeoutError::Disconnected) => {
                    // Let the process finish going, so that its exit is known.
                    std::thread::sleep(Duration::from_millis(20));
                    return Err(self.gone());
                }
                Err(RecvTimeoutError::Timeout) => {
                    if let Some(held) = memory_of(&running.child)
                        && held > self.limits.memory
                    {
                        return Err(Refusal::new(
                            codes::TOO_DEMANDING,
                            Some(format!("the reading helper held {} MB", held >> 20)),
                        ));
                    }
                }
            }
        }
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
            let frame = self.next_frame(deadline)?;
            let answer: Answer = serde_json::from_slice(&frame).map_err(|error| {
                Refusal::new(
                    codes::HELPER_FAILED,
                    Some(format!("the reading helper said: {error}")),
                )
            })?;
            match answer {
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
    fn read(
        &mut self,
        request: &Request,
        bytes: &[u8],
    ) -> Result<(Reading, Vec<Vec<u8>>), Refusal> {
        if self.running.is_none() {
            let started = self.start().map_err(|error| {
                Refusal::new(
                    codes::HELPER_FAILED,
                    Some(format!("the reading helper could not start: {error}")),
                )
            })?;
            self.running = Some(started);
        }
        let outcome = self.exchange(request, bytes);
        if let Err(refusal) = &outcome
            && [codes::TIMED_OUT, codes::TOO_DEMANDING, codes::HELPER_FAILED]
                .contains(&refusal.code.as_str())
        {
            // A helper that failed one file is not trusted with the next.
            self.stop();
        }
        outcome
    }

    fn rest(&mut self) {
        if let Some(mut running) = self.running.take() {
            // The end of its input tells the helper to go; it is made to if it does not.
            drop(running.input);
            let waited = Instant::now();
            while waited.elapsed() < Duration::from_secs(2) {
                if let Ok(Some(_)) = running.child.try_wait() {
                    return;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let _ = running.child.kill();
            let _ = running.child.wait();
        }
    }
}

impl Drop for HelperReader {
    fn drop(&mut self) {
        self.stop();
    }
}

/// How much memory a process holds, in bytes, where the system says.
#[cfg(windows)]
fn memory_of(child: &Child) -> Option<u64> {
    use std::os::windows::io::AsRawHandle;
    win32job::utils::get_process_memory_info(child.as_raw_handle() as isize)
        .ok()
        .map(|counters| counters.private_usage as u64)
}

#[cfg(target_os = "linux")]
fn memory_of(child: &Child) -> Option<u64> {
    let pages = std::fs::read_to_string(format!("/proc/{}/statm", child.id())).ok()?;
    let resident: u64 = pages.split_whitespace().nth(1)?.parse().ok()?;
    Some(resident * 4096)
}

#[cfg(not(any(windows, target_os = "linux")))]
fn memory_of(_child: &Child) -> Option<u64> {
    None
}
