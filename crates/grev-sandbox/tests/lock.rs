//! The lock, tried from inside. This program starts itself again in the lock, where it tries what
//! a harmful file would, and once outside, since what fails everywhere proves nothing.
//!
//! Everything it reaches for is made up: files in a temporary folder, which lies in the person's
//! own and has the same rights, a port that the test itself opens on this computer, a window that
//! is never shown, and a program of Windows' that only says the computer's name. The clipboard is
//! the person's own, so it is left alone, and only the limit that keeps a program from it is seen.

#![cfg(windows)]
// Handles and programs can be looked at by their numbers in no other way.
#![allow(unsafe_code)]

use std::ffi::OsString;
use std::fs;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::ptr;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use grev_sandbox::{Locked, NotLocked, Start};
use windows::Win32::Foundation::{
    HANDLE, HANDLE_FLAG_INHERIT, HANDLE_FLAGS, HLOCAL, HWND, LocalFree, SetHandleInformation,
    WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, GetNamedSecurityInfoW, SDDL_REVISION_1,
    SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows::Win32::Security::{
    DACL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR,
};
use windows::Win32::System::JobObjects::{
    JOB_OBJECT_UILIMIT_READCLIPBOARD, JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
    JOBOBJECT_BASIC_UI_RESTRICTIONS, JobObjectBasicUIRestrictions, QueryInformationJobObject,
};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DestroyWindow, GetWindowTextW, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW,
};
use windows::core::{HSTRING, PWSTR, w};

/// Says what this program is to do when a test starts it again: a word, and what it takes.
const ASKED: &str = "GREV_TEST_INSIDE";

/// Long enough for anything that is going to happen, on a computer busy with other tests.
const PATIENCE: Duration = Duration::from_secs(60);
const PLENTY: u64 = 1 << 30;

/// A container of a test's own, which goes from Windows' list when the test is over.
struct Container(String);

impl Container {
    fn of(test: &str) -> Self {
        Self(format!("grev-test-{}-{test}", std::process::id()))
    }

    /// Starts this program in the lock, to do what is asked.
    fn start(
        &self,
        asked: &str,
        may_read: &[PathBuf],
        most_memory: u64,
    ) -> Result<(Locked, io::PipeWriter, io::PipeReader), NotLocked> {
        grev_sandbox::start(&Start {
            container: &self.0,
            program: &std::env::current_exe().unwrap(),
            arguments: &again().map(str::to_owned),
            variables: &[(ASKED, OsString::from(asked))],
            may_read,
            most_memory,
        })
    }

    /// What this program says in the lock, once it is done.
    fn says(&self, asked: &str, may_read: &[PathBuf]) -> Said {
        let (locked, _input, output) = self.start(asked, may_read, PLENTY).unwrap();
        let said = Said::read(output);
        locked.ended_within(PATIENCE).expect("it ends");
        said
    }
}

impl Drop for Container {
    fn drop(&mut self) {
        let _ = grev_sandbox::forget(&self.0);
    }
}

/// How this program is started again, to run only the test that does what is asked.
fn again() -> [&'static str; 3] {
    ["inside", "--exact", "--nocapture"]
}

fn outside(asked: &str) -> Child {
    Command::new(std::env::current_exe().unwrap())
        .args(again())
        .env(ASKED, asked)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap()
}

/// What this program said when it was started again: names and values, apart from what the test
/// harness says around them.
struct Said(Vec<(String, String)>);

impl Said {
    fn read(output: impl Read) -> Self {
        Self(
            BufReader::new(output)
                .lines()
                .map_while(Result::ok)
                .filter_map(|line| said(&line))
                .collect(),
        )
    }

    fn all(&self, name: &str) -> Vec<&str> {
        let of_that_name = self.0.iter().filter(|(said, _)| said == name);
        of_that_name.map(|(_, value)| value.as_str()).collect()
    }

    fn one(&self, name: &str) -> &str {
        self.all(name)
            .first()
            .unwrap_or_else(|| panic!("nothing was said of {name}: {:?}", self.0))
    }
}

fn say(name: &str, value: &str) {
    // On a line of its own, whatever the harness has just said.
    println!("\n@{name}={value}");
}

fn said(line: &str) -> Option<(String, String)> {
    let (name, value) = line.strip_prefix('@')?.split_once('=')?;
    Some((name.to_owned(), value.to_owned()))
}

fn since_1970() -> Duration {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap()
}

/// Says whether something could be done, or what stood in its way.
fn say_whether<T>(name: &str, done: io::Result<T>) {
    match done {
        Ok(_) => say(name, "done"),
        Err(error) => say(name, &format!("{:?}", error.kind())),
    }
}

/// What this program does when a test starts it again. In an ordinary run there is nothing.
#[test]
fn inside() {
    let Some(asked) = std::env::var_os(ASKED) else {
        return;
    };
    let asked = asked.into_string().unwrap();
    let mut words = asked.split('|');
    let mut next = || words.next().unwrap_or_default().to_owned();
    match next().as_str() {
        "reach" => {
            say("locked in", &grev_sandbox::locked_in().to_string());
            say_whether("reading a file", fs::read_to_string(next()));
            say_whether("reading what is lent", fs::read_to_string(next()));
            say_whether("writing a file", fs::write(next(), "written"));
            say_whether("listing the folder", fs::read_dir(next()));
            let port = format!("127.0.0.1:{}", next()).parse().unwrap();
            say_whether(
                "reaching a port",
                TcpStream::connect_timeout(&port, Duration::from_secs(1)),
            );
            say_whether("starting a program", Command::new(next()).output());
        }
        "read" => say_whether("reading it", fs::read_to_string(next())),
        "hold" => {
            let number: usize = next().parse().unwrap();
            // SAFETY: if the number is that of a handle here, it is one that this program was
            // given and nothing else in it uses. If not, writing to it only fails.
            let mut held = unsafe { fs::File::from_raw_handle(number as _) };
            say_whether("writing to it", held.write_all(b"reached"));
            std::mem::forget(held);
        }
        "look" => {
            let number: usize = next().parse().unwrap();
            let mut title = [0_u16; 64];
            // SAFETY: there is as much room as is said. A window's number need not be right.
            let length = unsafe { GetWindowTextW(HWND(number as _), &mut title) };
            let title = String::from_utf16_lossy(&title[..length as usize]);
            say("the window's title", &title);
            let limits = limits_on_windows();
            for (name, limit) in [
                ("reading the clipboard", JOB_OBJECT_UILIMIT_READCLIPBOARD),
                ("changing the clipboard", JOB_OBJECT_UILIMIT_WRITECLIPBOARD),
            ] {
                say(
                    name,
                    if limits & limit.0 == 0 {
                        "let"
                    } else {
                        "not let"
                    },
                );
            }
        }
        "tell" => {
            for argument in std::env::args().skip(1) {
                say("argument", &argument);
            }
            for (name, _) in std::env::vars_os() {
                say("variable", &name.to_string_lossy());
            }
        }
        "eat" => {
            let mut eaten: Vec<Vec<u8>> = Vec::new();
            loop {
                let mut more = Vec::new();
                if more.try_reserve_exact(1 << 24).is_err() {
                    break;
                }
                more.resize(1 << 24, 1);
                eaten.push(more);
            }
            let held = eaten.len();
            drop(eaten);
            say("sixteens of megabytes", &held.to_string());
        }
        "leave" => std::process::exit(7),
        "stay" => {
            // It takes no notice of its input, so only its job can end it.
            say("number", &std::process::id().to_string());
            std::thread::sleep(PATIENCE);
        }
        "keep" => {
            let name = next();
            let keeper = std::mem::ManuallyDrop::new(Container(name));
            let (_locked, _input, output) = keeper.start("stay", &[], PLENTY).unwrap();
            for line in BufReader::new(output).lines() {
                println!("{}", line.unwrap());
            }
        }
        "together" => {
            let container = std::mem::ManuallyDrop::new(Container(next()));
            let moment = Duration::from_millis(next().parse().unwrap());
            std::thread::sleep(moment.saturating_sub(since_1970()));
            let (locked, _input, _output) = container.start("leave", &[], PLENTY).unwrap();
            assert_eq!(locked.ended_within(PATIENCE).unwrap().code(), Some(7));
        }
        other => panic!("nobody asks for {other}"),
    }
}

/// What the job this program runs in keeps it from, of all that has to do with windows. Outside
/// the lock there may be no job, which keeps it from nothing.
fn limits_on_windows() -> u32 {
    let mut limits = JOBOBJECT_BASIC_UI_RESTRICTIONS::default();
    // SAFETY: what is given is of the type that this class of information fills, whose size is
    // given. With no job named, it is this program's own that is asked.
    let _ = unsafe {
        QueryInformationJobObject(
            None,
            JobObjectBasicUIRestrictions,
            (&raw mut limits).cast(),
            size_of_val(&limits) as u32,
            None,
        )
    };
    limits.UIRestrictionsClass.0
}

/// A made-up file of a person's, and one that is lent.
fn made_up() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let folder = tempfile::tempdir().unwrap();
    let (private, lent) = (
        folder.path().join("private.txt"),
        folder.path().join("lent.txt"),
    );
    fs::write(&private, "made up, but private").unwrap();
    fs::write(&lent, "for reading").unwrap();
    (folder, private, lent)
}

#[test]
fn what_is_locked_in_reaches_no_file_no_port_and_no_program() {
    let (folder, private, lent) = made_up();
    let written = folder.path().join("written.txt");
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    listener.set_nonblocking(true).unwrap();
    let asked = format!(
        "reach|{}|{}|{}|{}|{}|{}\\System32\\hostname.exe",
        private.display(),
        lent.display(),
        written.display(),
        folder.path().display(),
        listener.local_addr().unwrap().port(),
        std::env::var("SystemRoot").unwrap(),
    );
    let tried = [
        "reading a file",
        "writing a file",
        "listing the folder",
        "reaching a port",
        "starting a program",
    ];

    let mut program = outside(&asked);
    let said = Said::read(program.stdout.take().unwrap());
    program.wait().unwrap();
    assert_eq!(said.one("locked in"), "false");
    for what in tried {
        assert_eq!(said.one(what), "done", "{what}, outside the lock");
    }
    assert_eq!(fs::read_to_string(&written).unwrap(), "written");
    assert!(listener.accept().is_ok());
    fs::remove_file(&written).unwrap();

    let container = Container::of("reach");
    let said = container.says(&asked, std::slice::from_ref(&lent));
    assert_eq!(said.one("locked in"), "true");
    for what in tried {
        assert_ne!(said.one(what), "done", "{what}, inside the lock");
    }
    assert_eq!(said.one("reading a file"), "PermissionDenied");
    assert_eq!(said.one("writing a file"), "PermissionDenied");
    // The lock is not simply one in which nothing works: what is lent can be read.
    assert_eq!(said.one("reading what is lent"), "done");
    assert!(!written.exists());
    assert_eq!(
        listener.accept().unwrap_err().kind(),
        io::ErrorKind::WouldBlock
    );
}

/// A window with a title and nothing else, which is never shown.
struct Window(HWND);

impl Window {
    fn titled(title: &str) -> Self {
        // SAFETY: the title outlives the call, and Windows itself has this kind of window.
        let made = unsafe {
            CreateWindowExW(
                WINDOW_EX_STYLE::default(),
                w!("STATIC"),
                &HSTRING::from(title),
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                1,
                1,
                None,
                None,
                None,
                None,
            )
        };
        Self(made.unwrap())
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        // SAFETY: the window is this test's own, and is let go by the thread that made it.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

#[test]
fn what_is_locked_in_uses_no_other_window_and_no_clipboard() {
    let window = Window::titled("A made-up window");
    let asked = format!("look|{}", window.0.0 as usize);

    let mut program = outside(&asked);
    let said = Said::read(program.stdout.take().unwrap());
    program.wait().unwrap();
    assert_eq!(said.one("the window's title"), "A made-up window");

    let said = Container::of("look").says(&asked, &[]);
    assert_eq!(said.one("the window's title"), "");
    assert_eq!(said.one("reading the clipboard"), "not let");
    assert_eq!(said.one("changing the clipboard"), "not let");
}

/// Starts a program while this one holds a pipe that any program it starts may take over, and
/// gives what came through that pipe. The program is told the pipe's number.
fn handed_on(start: impl FnOnce(usize) -> Said) -> (Said, String) {
    let (mut ear, mouth) = io::pipe().unwrap();
    let handle = HANDLE(mouth.as_raw_handle());
    let let_be_taken = |whether: HANDLE_FLAGS| {
        // SAFETY: the pipe is open for as long as this is used.
        unsafe { SetHandleInformation(handle, HANDLE_FLAG_INHERIT.0, whether) }.unwrap();
    };
    let_be_taken(HANDLE_FLAG_INHERIT);
    let said = start(mouth.as_raw_handle() as usize);
    let_be_taken(HANDLE_FLAGS(0));
    drop(mouth);
    let mut heard = String::new();
    ear.read_to_string(&mut heard).unwrap();
    (said, heard)
}

#[test]
fn it_holds_nothing_of_the_program_that_started_it_but_its_two_pipes() {
    let (said, heard) = handed_on(|number| {
        let mut program = outside(&format!("hold|{number}"));
        let said = Said::read(program.stdout.take().unwrap());
        program.wait().unwrap();
        said
    });
    assert_eq!(
        (said.one("writing to it"), heard.as_str()),
        ("done", "reached")
    );

    let container = Container::of("hold");
    let (_, heard) = handed_on(|number| container.says(&format!("hold|{number}"), &[]));
    assert_eq!(heard, "");
}

#[test]
fn it_is_told_its_arguments_and_no_more_variables_than_it_needs() {
    let container = Container::of("tell");
    // The harness takes what does not begin with a dash for the names of more tests.
    let odd = [
        "two words",
        "she said \"no\"",
        r"C:\ends in a backslash\",
        r#"\\before \"quotes\\""#,
        "Übergrößenträger",
        "",
    ];
    let arguments: Vec<String> = again()
        .iter()
        .chain(&odd)
        .map(|&each| each.to_owned())
        .collect();
    let (_locked, _input, output) = grev_sandbox::start(&Start {
        container: &container.0,
        program: &std::env::current_exe().unwrap(),
        arguments: &arguments,
        variables: &[(ASKED, "tell".into())],
        may_read: &[],
        most_memory: PLENTY,
    })
    .unwrap();
    let said = Said::read(output);
    assert_eq!(said.all("argument"), arguments);

    // The last two are Windows' own doing, and lie in the container's folder.
    let known = [
        "LOCALAPPDATA",
        "SystemDrive",
        "SystemRoot",
        "windir",
        ASKED,
        "TEMP",
        "TMP",
    ];
    let told = said.all("variable");
    assert!(told.contains(&ASKED));
    for name in told {
        assert!(known.contains(&name), "it was told {name}");
    }
}

#[test]
fn it_can_hold_no_more_memory_than_it_is_let() {
    const MOST: u64 = 256 << 20;
    let container = Container::of("eat");
    let (locked, _input, output) = container.start("eat", &[], MOST).unwrap();
    let said = Said::read(output);
    let held: u64 = said.one("sixteens of megabytes").parse().unwrap();
    assert!((8..16).contains(&held), "{held}");
    let most = locked.most_held();
    assert!(most > held << 24 && most <= MOST, "{most}");
}

#[test]
fn how_it_ended_is_known() {
    let container = Container::of("leave");
    let (locked, _input, _output) = container.start("leave", &[], PLENTY).unwrap();
    assert_eq!(locked.ended_within(PATIENCE).unwrap().code(), Some(7));
}

/// A program that says its number and then stays, held by that number.
struct Staying(OwnedHandle);

impl Staying {
    /// The one that says so on this output, or whose number is passed on there.
    fn heard(output: impl Read) -> Self {
        let (_, number) = BufReader::new(output)
            .lines()
            .find_map(|line| said(&line.unwrap()))
            .expect("it says its number");
        // SAFETY: nothing is pointed to, and the handle that comes back is this function's own.
        Self(unsafe {
            let program = OpenProcess(PROCESS_SYNCHRONIZE, false, number.parse().unwrap()).unwrap();
            OwnedHandle::from_raw_handle(program.0)
        })
    }

    fn ends_within(&self, limit: Duration) -> bool {
        let program = HANDLE(self.0.as_raw_handle());
        // SAFETY: the handle is this test's own, and open.
        match unsafe { WaitForSingleObject(program, limit.as_millis() as u32) } {
            WAIT_OBJECT_0 => true,
            WAIT_TIMEOUT => false,
            other => panic!("{other:?}"),
        }
    }
}

#[test]
fn it_ends_when_it_is_let_go() {
    let container = Container::of("stay");
    let (locked, _input, output) = container.start("stay", &[], PLENTY).unwrap();
    let staying = Staying::heard(output);
    assert_eq!(locked.ended_within(Duration::from_millis(300)), None);
    drop(locked);
    assert!(staying.ends_within(PATIENCE / 2));
}

#[test]
fn it_ends_with_the_program_that_started_it() {
    let container = Container::of("keep");
    let mut keeper = outside(&format!("keep|{}", container.0));
    let staying = Staying::heard(keeper.stdout.take().unwrap());
    assert!(!staying.ends_within(Duration::from_millis(300)));
    // The one in the middle is ended from outside, with no chance to tidy up.
    keeper.kill().unwrap();
    assert!(staying.ends_within(PATIENCE / 2));
    keeper.wait().unwrap();
}

#[test]
fn many_can_start_at_once_in_a_container_that_is_new() {
    let container = Container::of("many");
    let gate = std::sync::Barrier::new(12);
    std::thread::scope(|scope| {
        for _ in 0..12 {
            scope.spawn(|| {
                gate.wait();
                let (locked, _input, _output) = container.start("leave", &[], PLENTY).unwrap();
                assert_eq!(locked.ended_within(PATIENCE).unwrap().code(), Some(7));
            });
        }
    });
}

#[test]
fn many_programs_can_start_one_at_once_in_a_container_that_is_new() {
    let container = Container::of("together");
    // By this moment they are all there and waiting for it.
    let moment = since_1970() + Duration::from_millis(500);
    let asked = format!("together|{}|{}", container.0, moment.as_millis());
    let starting: Vec<Child> = (0..8).map(|_| outside(&asked)).collect();
    for each in starting {
        let ended = each.wait_with_output().unwrap();
        assert!(ended.status.success(), "{ended:?}");
    }
}

/// Asks Windows' own program for the registry, and gives back what it says.
fn registry(asked: &[&str]) -> String {
    let done = Command::new("reg").args(asked).output().unwrap();
    assert!(done.status.success(), "{asked:?}: {done:?}");
    String::from_utf8_lossy(&done.stdout).into_owned()
}

#[test]
fn a_container_left_half_made_is_made_anew() {
    let container = Container::of("half");
    let starts = || {
        let (locked, _input, _output) = container.start("leave", &[], PLENTY).unwrap();
        assert_eq!(locked.ended_within(PATIENCE).unwrap().code(), Some(7));
    };
    starts();
    // This is where Windows keeps its list. It is written down nowhere, and was found by looking.
    let list = r"HKCU\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppContainer\Mappings";
    let found = registry(&["query", list, "/s", "/d", "/f", &container.0]);
    let entry = found.lines().find(|line| line.starts_with("HKEY_"));
    // A program that is ended while it makes one can leave an entry with nothing in it.
    grev_sandbox::forget(&container.0).unwrap();
    registry(&["add", entry.unwrap(), "/f"]);
    starts();
}

/// A file's rights as Windows writes them down: whether they are shut off from those of the
/// folder above, and each entry just as it stands.
fn rights(file: &Path) -> (bool, Vec<String>) {
    let mut holder = PSECURITY_DESCRIPTOR::default();
    let mut text = PWSTR::null();
    // SAFETY: the name outlives the calls, and each answer has a place to go. Both are given back
    // once the text has been copied.
    let written = unsafe {
        GetNamedSecurityInfoW(
            &HSTRING::from(file),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            None,
            None,
            None,
            None,
            &mut holder,
        )
        .ok()
        .unwrap();
        ConvertSecurityDescriptorToStringSecurityDescriptorW(
            holder,
            SDDL_REVISION_1,
            DACL_SECURITY_INFORMATION,
            &mut text,
            None,
        )
        .unwrap();
        let written = text.to_string().unwrap();
        LocalFree(Some(HLOCAL(text.0.cast())));
        LocalFree(Some(HLOCAL(holder.0)));
        written
    };
    let mut parts = written.split('(').map(str::to_owned);
    let of_itself = parts.next().unwrap();
    (of_itself.contains('P'), parts.collect())
}

/// Has Windows' own program change a file's rights.
fn icacls(file: &Path, change: &[&str]) {
    let changed = Command::new("icacls")
        .arg(file)
        .args(change)
        .output()
        .unwrap();
    assert!(changed.status.success(), "{changed:?}");
}

#[test]
fn a_file_lent_gains_one_right_and_nothing_else_about_it_changes() {
    let (_folder, private, lent) = made_up();
    // This one takes nothing from the folder above any more, and has to stay so.
    icacls(&private, &["/inheritance:d"]);
    let container = Container::of("rights");
    for (file, apart) in [(lent, false), (private, true)] {
        let before = rights(&file);
        assert_eq!(before.0, apart, "{before:?}");
        for _ in 0..2 {
            let (locked, _input, _output) = container
                .start("leave", std::slice::from_ref(&file), PLENTY)
                .unwrap();
            locked.ended_within(PATIENCE).unwrap();
            let mut after = rights(&file);
            assert_eq!(after.0, apart, "{before:?}, then {after:?}");
            let known = after.1.iter().filter(|entry| before.1.contains(entry));
            assert_eq!(known.count(), before.1.len(), "{before:?}, then {after:?}");
            after.1.retain(|entry| !before.1.contains(entry));
            assert_eq!(after.1.len(), 1, "{before:?}, then {after:?}");
        }
    }
}

#[test]
fn a_file_open_to_everyone_stays_so() {
    let (_folder, _, lent) = made_up();
    // SAFETY: the name outlives the call. With no list of rights, everyone may do anything.
    unsafe {
        SetNamedSecurityInfoW(
            &HSTRING::from(lent.as_path()),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            None,
            None,
            Some(ptr::null()),
            None,
        )
    }
    .ok()
    .unwrap();
    let container = Container::of("open");
    let said = container.says(
        &format!("read|{}", lent.display()),
        std::slice::from_ref(&lent),
    );
    assert_eq!(said.one("reading it"), "done");
    fs::write(&lent, "still anyone's to write").unwrap();
}

#[test]
fn if_a_file_cannot_be_lent_nothing_starts_and_it_says_which() {
    let (_folder, _, lent) = made_up();
    // Not even its owner may change who may do what with it. Some folders pass their rights on to a
    // new file, and in others it gets rights of its own: those go first, and then the folder's.
    icacls(&lent, &["/reset"]);
    icacls(&lent, &["/inheritance:r", "/grant:r", "*S-1-3-4:(RX)"]);
    assert_eq!(rights(&lent), (true, vec!["A;;0x1200a9;;;OW)".to_owned()]));
    let container = Container::of("refused");
    match container.start("leave", std::slice::from_ref(&lent), PLENTY) {
        Err(NotLocked::Reading { file, error }) => {
            assert_eq!(file, "lent.txt");
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
        }
        Err(other) => panic!("{other}"),
        Ok(_) => panic!("it started all the same: {:?}", rights(&lent)),
    }
}

#[test]
fn a_program_that_is_not_there_is_said_to_be_missing() {
    let folder = tempfile::tempdir().unwrap();
    let container = Container::of("missing");
    let refused = grev_sandbox::start(&Start {
        container: &container.0,
        program: &folder.path().join("missing.exe"),
        arguments: &[],
        variables: &[],
        may_read: &[],
        most_memory: PLENTY,
    });
    match refused.map(|_| ()) {
        Err(NotLocked::Starting(error)) => assert_eq!(error.kind(), io::ErrorKind::NotFound),
        other => panic!("{other:?}"),
    }
}
