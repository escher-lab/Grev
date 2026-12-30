//! The lock on Windows: an AppContainer with no capabilities, in a job of its own.
//!
//! Each `unsafe` block is one call to Windows, or a few that belong together. What Windows
//! hands over is held at once by something that gives it back.

use std::ffi::{OsStr, OsString, c_void};
use std::fs::File;
use std::io::{self, PipeReader, PipeWriter};
use std::marker::PhantomData;
use std::os::windows::ffi::OsStrExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::ExitStatusExt;
use std::path::Path;
use std::process::ExitStatus;
use std::time::Duration;
use std::{env, ptr};

use windows::Win32::Foundation::{
    HANDLE, HANDLE_FLAG_INHERIT, HLOCAL, LocalFree, SetHandleInformation, WAIT_ABANDONED,
    WAIT_OBJECT_0,
};
use windows::Win32::Security::Authorization::{
    EXPLICIT_ACCESS_W, GRANT_ACCESS, GetSecurityInfo, SE_FILE_OBJECT, SetEntriesInAclW,
    TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
};
use windows::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows::Win32::Security::{
    ACCESS_ALLOWED_ACE, ACL, CreateWellKnownSid, DACL_SECURITY_INFORMATION, EqualSid, FreeSid,
    GetAce, GetSecurityDescriptorControl, GetTokenInformation, INHERIT_ONLY_ACE,
    InitializeSecurityDescriptor, NO_INHERITANCE, PSECURITY_DESCRIPTOR, PSID,
    SE_DACL_AUTO_INHERIT_REQ, SE_DACL_AUTO_INHERITED, SE_DACL_PROTECTED, SECURITY_CAPABILITIES,
    SECURITY_DESCRIPTOR, SECURITY_DESCRIPTOR_CONTROL, SECURITY_MAX_SID_SIZE,
    SetKernelObjectSecurity, SetSecurityDescriptorControl, SetSecurityDescriptorDacl, TOKEN_QUERY,
    TokenIsAppContainer, WELL_KNOWN_SID_TYPE, WinBuiltinAnyPackageSid, WinWorldSid,
};
use windows::Win32::Storage::FileSystem::{
    FILE_ACCESS_RIGHTS, FILE_ALL_ACCESS, FILE_GENERIC_EXECUTE, FILE_GENERIC_READ, READ_CONTROL,
    WRITE_DAC,
};
use windows::Win32::System::Diagnostics::Debug::{
    GetErrorMode, SEM_FAILCRITICALERRORS, SetErrorMode, THREAD_ERROR_MODE,
};
use windows::Win32::System::JobObjects::{
    CreateJobObjectW, JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE, JOB_OBJECT_LIMIT_PROCESS_MEMORY, JOB_OBJECT_UILIMIT,
    JOB_OBJECT_UILIMIT_DESKTOP, JOB_OBJECT_UILIMIT_DISPLAYSETTINGS, JOB_OBJECT_UILIMIT_EXITWINDOWS,
    JOB_OBJECT_UILIMIT_GLOBALATOMS, JOB_OBJECT_UILIMIT_HANDLES, JOB_OBJECT_UILIMIT_READCLIPBOARD,
    JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS, JOB_OBJECT_UILIMIT_WRITECLIPBOARD,
    JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation, QueryInformationJobObject,
    SetInformationJobObject,
};
use windows::Win32::System::Threading::{
    CREATE_UNICODE_ENVIRONMENT, CreateMutexW, CreateProcessW, DETACHED_PROCESS,
    DeleteProcThreadAttributeList, EXTENDED_STARTUPINFO_PRESENT, GetCurrentProcess,
    GetExitCodeProcess, INFINITE, InitializeProcThreadAttributeList, LPPROC_THREAD_ATTRIBUTE_LIST,
    OpenProcessToken, PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, PROC_THREAD_ATTRIBUTE_JOB_LIST,
    PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, PROCESS_INFORMATION, ReleaseMutex,
    STARTF_USESTDHANDLES, STARTUPINFOEXW, UpdateProcThreadAttribute, WaitForSingleObject,
};
use windows::core::{PCWSTR, PWSTR, w};

use crate::{NotLocked, Start};

/// What Windows' own list says a container is for.
const ABOUT: PCWSTR =
    w!("Holds a program of Grev's that reads files, with no way to anything else.");

/// The right to read a file, and to run it, as a library is read to be run.
const READING: u32 = FILE_GENERIC_READ.0 | FILE_GENERIC_EXECUTE.0;

/// The kind of an entry in a file's rights that allows something (`ACCESS_ALLOWED_ACE_TYPE`).
const ALLOWS: u8 = 0;

/// Starts no program (`PROCESS_CREATION_CHILD_PROCESS_RESTRICTED`).
const NO_PROGRAMS: u32 = 1;

/// All that a job can keep a program from of what programs on one desktop can do to each other:
/// using the windows of any outside it, reading the clipboard or changing it, and changing the
/// settings, names and desktops they share. A container alone lets it read the clipboard and the
/// titles of windows. What is on the screen it can see either way, as no job stops that.
const APART: JOB_OBJECT_UILIMIT = JOB_OBJECT_UILIMIT(
    JOB_OBJECT_UILIMIT_HANDLES.0
        | JOB_OBJECT_UILIMIT_READCLIPBOARD.0
        | JOB_OBJECT_UILIMIT_WRITECLIPBOARD.0
        | JOB_OBJECT_UILIMIT_SYSTEMPARAMETERS.0
        | JOB_OBJECT_UILIMIT_DISPLAYSETTINGS.0
        | JOB_OBJECT_UILIMIT_GLOBALATOMS.0
        | JOB_OBJECT_UILIMIT_DESKTOP.0
        | JOB_OBJECT_UILIMIT_EXITWINDOWS.0,
);

/// The variables Windows needs to start a program in a container at all. It turns the first into
/// the container's own folder.
const NEEDED: [&str; 4] = ["LOCALAPPDATA", "SystemDrive", "SystemRoot", "windir"];

/// How long to wait for a [`Turn`], in milliseconds. One took under 0.1 s when this was written.
const PATIENCE: u32 = 20_000;

/// What went wrong, in Windows' own words.
fn said(error: &windows::core::Error) -> io::Error {
    // The numbers the rest of Rust knows are wrapped in larger ones here.
    let code = error.code().0;
    io::Error::from_raw_os_error(if code as u32 >> 16 == 0x8007 {
        code & 0xFFFF
    } else {
        code
    })
}

/// Text as Windows takes it, with a zero at its end.
fn wide(text: impl AsRef<OsStr>) -> io::Result<Vec<u16>> {
    ended(text.as_ref().encode_wide().collect())
}

/// Puts the zero at the end of a text, which can have none before it.
fn ended(mut units: Vec<u16>) -> io::Result<Vec<u16>> {
    if units.contains(&0) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    units.push(0);
    Ok(units)
}

/// Something Windows gave that is to be given back with `LocalFree`.
struct Lent(*mut c_void);

impl Drop for Lent {
    fn drop(&mut self) {
        // SAFETY: Windows allocated it for this program to free, and only this does.
        unsafe { LocalFree(Some(HLOCAL(self.0))) };
    }
}

/// An identity that is the same on every computer, in room for the largest there can be.
struct WellKnown([u32; Self::ROOM]);

impl WellKnown {
    const ROOM: usize = SECURITY_MAX_SID_SIZE as usize / size_of::<u32>();

    fn new(kind: WELL_KNOWN_SID_TYPE) -> io::Result<Self> {
        let mut room = [0_u32; Self::ROOM];
        let whole = PSID(room.as_mut_ptr().cast());
        let mut size = SECURITY_MAX_SID_SIZE;
        // SAFETY: there is as much room as is said.
        unsafe { CreateWellKnownSid(kind, None, Some(whole), &mut size) }
            .map_err(|error| said(&error))?;
        Ok(Self(room))
    }

    /// As Windows takes it, to be read and not written to.
    fn id(&self) -> PSID {
        PSID(self.0.as_ptr().cast_mut().cast())
    }
}

/// An entry for a file's list of rights that lets someone have these.
fn allow(whom: PSID, rights: u32) -> EXPLICIT_ACCESS_W {
    EXPLICIT_ACCESS_W {
        grfAccessPermissions: rights,
        grfAccessMode: GRANT_ACCESS,
        grfInheritance: NO_INHERITANCE,
        Trustee: TRUSTEE_W {
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_UNKNOWN,
            ptstrName: PWSTR(whom.0.cast()),
            ..TRUSTEE_W::default()
        },
    }
}

/// Gives a file this list of rights in place of the one it had. What the old one said of itself
/// stays: whether it takes anything from the folder above. Windows has a simpler way, but that
/// works out anew what the file has from that folder, which may no longer be what it had.
///
/// # Safety
///
/// Both have to be what Windows gave, and still held.
unsafe fn replace(
    file: &File,
    before: PSECURITY_DESCRIPTOR,
    list: *const ACL,
) -> windows::core::Result<()> {
    let mut now = SECURITY_DESCRIPTOR::default();
    let whole = PSECURITY_DESCRIPTOR((&raw mut now).cast());
    let (mut said, mut version) = (0, 0);
    // SAFETY: the caller answers for the two that are given. The new one is made here, where it
    // stays until the last call is over, and so does each place an answer goes to.
    unsafe {
        GetSecurityDescriptorControl(before, &mut said, &mut version)?;
        InitializeSecurityDescriptor(whole, version)?;
        SetSecurityDescriptorDacl(whole, true, Some(list), false)?;
        let mut stays =
            SECURITY_DESCRIPTOR_CONTROL(said) & (SE_DACL_PROTECTED | SE_DACL_AUTO_INHERITED);
        if stays.contains(SE_DACL_AUTO_INHERITED) {
            // Windows keeps the one only if it is asked with the other.
            stays |= SE_DACL_AUTO_INHERIT_REQ;
        }
        SetSecurityDescriptorControl(whole, stays, stays)?;
        SetKernelObjectSecurity(
            HANDLE(file.as_raw_handle()),
            DACL_SECURITY_INFORMATION,
            whole,
        )
    }
}

/// The turn to change what Windows' list of containers says of one. Windows does that in several
/// steps, and two that do it at once undo each other's: a start can fail then, and now and again
/// no later one works either. So programs do it one after another, as do the threads of one.
struct Turn(OwnedHandle);

impl Turn {
    fn with(container: &str) -> io::Result<Self> {
        // All the person's programs find the same thing by this name. It goes with the last.
        let name = wide(format!("Local\\{container}"))?;
        // SAFETY: the name ends in a zero and outlives the call, and the handle that comes back
        // is this function's own.
        let turn = unsafe {
            let turn = CreateMutexW(None, false, PCWSTR(name.as_ptr()));
            OwnedHandle::from_raw_handle(turn.map_err(|error| said(&error))?.0)
        };
        // SAFETY: the handle is open.
        match unsafe { WaitForSingleObject(HANDLE(turn.as_raw_handle()), PATIENCE) } {
            // It is free as well if the one that had it ended before passing it on.
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Self(turn)),
            _ => Err(io::ErrorKind::TimedOut.into()),
        }
    }
}

impl Drop for Turn {
    fn drop(&mut self) {
        // SAFETY: the handle is open, and this is the thread that has the turn.
        let _ = unsafe { ReleaseMutex(HANDLE(self.0.as_raw_handle())) };
    }
}

/// A container, by its name and by the identity that rights to files are given to. The identity
/// follows from the name, so it is the same at every start.
struct Container {
    name: Vec<u16>,
    id: PSID,
}

impl Drop for Container {
    fn drop(&mut self) {
        // SAFETY: the identity was made for this container, and is freed once.
        unsafe { FreeSid(self.id) };
    }
}

impl Container {
    fn named(name: &str) -> io::Result<Self> {
        let name = wide(name)?;
        // SAFETY: the name ends in a zero, and outlives the call.
        let id = unsafe { DeriveAppContainerSidFromAppContainerName(PCWSTR(name.as_ptr())) }
            .map_err(|error| said(&error))?;
        Ok(Self { name, id })
    }

    /// Enters the container in Windows' own list, as it must be before anything can start in it.
    /// It takes no administrator. What there is of it goes first: a program that ends while it is
    /// doing this can leave one half made, and Windows would mend only part of that.
    fn register(&self, _: &Turn) -> io::Result<()> {
        let name = PCWSTR(self.name.as_ptr());
        // SAFETY: both texts end in a zero and outlive the calls, and no capability is asked for.
        let made = unsafe {
            // If this goes wrong, so does the next, and says why.
            let _ = DeleteAppContainerProfile(name);
            CreateAppContainerProfile(name, name, ABOUT, None)
        };
        let id = made.map_err(|error| said(&error))?;
        // SAFETY: this copy of the identity was made for this call, and nothing keeps it.
        unsafe { FreeSid(id) };
        Ok(())
    }

    /// Lets the container read a file, if it cannot already. Nothing else about its rights changes:
    /// the list it gets is the one it had, with one entry more.
    fn let_read(&self, file: &Path) -> io::Result<()> {
        // The file is opened as any other is, not named to Windows for it to open. Then nobody's
        // privileges, such as an administrator may have for restoring files, pass its rights by.
        let open = |access: FILE_ACCESS_RIGHTS| File::options().access_mode(access.0).open(file);
        let held = open(READ_CONTROL)?;
        let mut rights: *mut ACL = ptr::null_mut();
        let mut holder = PSECURITY_DESCRIPTOR::default();
        // SAFETY: the file is open to have its rights read, and each answer has a place to go. The
        // rights lie within the holder, which stays until the end.
        unsafe {
            GetSecurityInfo(
                HANDLE(held.as_raw_handle()),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION,
                None,
                None,
                Some(&mut rights),
                None,
                Some(&mut holder),
            )
        }
        .ok()
        .map_err(|error| said(&error))?;
        let holder = Lent(holder.0);
        // SAFETY: the rights are looked at only if there are any, and are still held.
        if !rights.is_null() && unsafe { self.reads(rights) } {
            return Ok(());
        }
        let everyone = WellKnown::new(WinWorldSid)?;
        let mut entries = vec![allow(self.id, READING)];
        // A file with no list of rights is open to everyone, but not to a container. The list
        // it gets now has to say both, or it would shut everybody else out.
        if rights.is_null() {
            entries.push(allow(everyone.id(), FILE_ALL_ACCESS.0));
        }
        let mut added: *mut ACL = ptr::null_mut();
        // SAFETY: the rights, if there are any, were given by Windows and are still held, and
        // the entries name identities that outlive the call, as the form they are said to be in.
        unsafe { SetEntriesInAclW(Some(&entries), Some(rights), &mut added) }
            .ok()
            .map_err(|error| said(&error))?;
        let added = Lent(added.cast());
        let changed = open(WRITE_DAC)?;
        // SAFETY: the file is open to have its rights changed. The old rights and the new list
        // were given by Windows, and are held until this is over.
        unsafe { replace(&changed, PSECURITY_DESCRIPTOR(holder.0), added.0.cast()) }
            .map_err(|error| said(&error))
    }

    /// Whether a file's rights let the container read it already: under its own identity, or
    /// under the one that all containers share, as programs installed for everyone do.
    ///
    /// # Safety
    ///
    /// The rights must be a list that Windows gave, and still held.
    unsafe fn reads(&self, rights: *const ACL) -> bool {
        let Ok(every) = WellKnown::new(WinBuiltinAnyPackageSid) else {
            return false;
        };
        // SAFETY: the caller answers for the list, which begins with how many entries it has.
        let count = unsafe { (*rights).AceCount };
        (0..u32::from(count)).any(|index| {
            let mut entry = ptr::null_mut();
            // SAFETY: the list has an entry at this place. Every kind of entry begins with the
            // same header, and what follows is looked at only once that says that the entry is
            // one that allows something: then the identity it is for begins at its last field.
            unsafe {
                if GetAce(rights, index, &mut entry).is_err() {
                    return false;
                }
                let entry: *mut ACCESS_ALLOWED_ACE = entry.cast();
                let header = (*entry).Header;
                if header.AceType != ALLOWS
                    || u32::from(header.AceFlags) & INHERIT_ONLY_ACE.0 != 0
                    || (*entry).Mask & READING != READING
                {
                    return false;
                }
                let whose = PSID((&raw mut (*entry).SidStart).cast());
                EqualSid(whose, self.id).is_ok() || EqualSid(whose, every.id()).is_ok()
            }
        })
    }
}

/// A job for one program. The program can start no other, hold no more than `most` bytes of memory
/// and use neither the windows of others nor the clipboard. It ends when the last handle to the
/// job goes, as this program's does when it ends.
fn job(most: u64) -> windows::core::Result<OwnedHandle> {
    // SAFETY: nothing is pointed to, and the handle that comes back is this function's own.
    let job = unsafe { OwnedHandle::from_raw_handle(CreateJobObjectW(None, None)?.0) };
    let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
    // The last of these has a crash end it at once, with no box on the screen.
    limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
        | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
        | JOB_OBJECT_LIMIT_PROCESS_MEMORY
        | JOB_OBJECT_LIMIT_DIE_ON_UNHANDLED_EXCEPTION;
    limits.BasicLimitInformation.ActiveProcessLimit = 1;
    limits.ProcessMemoryLimit = usize::try_from(most).unwrap_or(usize::MAX);
    let apart = JOBOBJECT_BASIC_UI_RESTRICTIONS {
        UIRestrictionsClass: APART,
    };
    // SAFETY: each is of the type that its class of information asks for, whose size is given,
    // and the job is open.
    unsafe {
        let job = HANDLE(job.as_raw_handle());
        SetInformationJobObject(
            job,
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of_val(&limits) as u32,
        )?;
        SetInformationJobObject(
            job,
            JobObjectBasicUIRestrictions,
            (&raw const apart).cast(),
            size_of_val(&apart) as u32,
        )?;
    }
    Ok(job)
}

/// The attributes a program is started with. Each points to a value that has to be there until
/// the start is over, so the values are borrowed for as long as this is there.
struct Attributes<'a> {
    room: Vec<usize>,
    values: PhantomData<&'a ()>,
}

impl<'a> Attributes<'a> {
    fn with_room_for(count: u32) -> windows::core::Result<Self> {
        let mut size = 0;
        // SAFETY: with no list given, this only says how much room one takes. It says so with
        // an error, which is no fault.
        let _ = unsafe { InitializeProcThreadAttributeList(None, count, None, &mut size) };
        let mut room = vec![0_usize; size.div_ceil(size_of::<usize>())];
        let list = LPPROC_THREAD_ATTRIBUTE_LIST(room.as_mut_ptr().cast());
        // SAFETY: there is as much room as was asked for, and it is aligned for any pointer.
        unsafe { InitializeProcThreadAttributeList(Some(list), count, None, &mut size)? };
        Ok(Self {
            room,
            values: PhantomData,
        })
    }

    fn list(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        LPPROC_THREAD_ATTRIBUTE_LIST(self.room.as_mut_ptr().cast())
    }

    /// # Safety
    ///
    /// The value must be of the type that Windows asks for with this attribute.
    unsafe fn add<T>(&mut self, attribute: u32, value: &'a T) -> windows::core::Result<()> {
        // SAFETY: the list was initialised when this was made, the value outlives it, and the
        // size given is the value's own.
        unsafe {
            UpdateProcThreadAttribute(
                self.list(),
                0,
                attribute as usize,
                Some(ptr::from_ref(value).cast()),
                size_of::<T>(),
                None,
                None,
            )
        }
    }
}

impl Drop for Attributes<'_> {
    fn drop(&mut self) {
        // SAFETY: the list was initialised when this was made, and is deleted once.
        unsafe { DeleteProcThreadAttributeList(self.list()) };
    }
}

/// A command line that a program reads back as just these arguments.
fn command_line(program: &Path, arguments: &[String]) -> io::Result<Vec<u16>> {
    const QUOTE: u16 = b'"' as u16;
    const BACKSLASH: u16 = b'\\' as u16;
    let mut line = vec![QUOTE];
    line.extend(program.as_os_str().encode_wide());
    line.push(QUOTE);
    for argument in arguments {
        line.extend([u16::from(b' '), QUOTE]);
        // Backslashes stand for themselves, but before a quote each has to be written twice.
        let mut backslashes = 0;
        for unit in argument.encode_utf16() {
            if unit == QUOTE {
                line.extend(std::iter::repeat_n(BACKSLASH, backslashes + 1));
            }
            backslashes = if unit == BACKSLASH {
                backslashes + 1
            } else {
                0
            };
            line.push(unit);
        }
        line.extend(std::iter::repeat_n(BACKSLASH, backslashes));
        line.push(QUOTE);
    }
    ended(line)
}

/// The variables a program is given, as Windows takes them: in order of their names, each ended
/// by a zero, and one more at the end.
fn environment(given: &[(&str, OsString)]) -> io::Result<Vec<u16>> {
    let needed = NEEDED
        .iter()
        .filter_map(|name| Some((*name, env::var_os(name)?)));
    let mut variables: Vec<(&str, OsString)> = needed.chain(given.iter().cloned()).collect();
    variables.sort_by_key(|(name, _)| name.to_ascii_uppercase());
    let mut block = Vec::new();
    for (name, value) in variables {
        let mut variable = OsString::from(name);
        variable.push("=");
        variable.push(value);
        block.extend(wide(variable)?);
    }
    block.push(0);
    Ok(block)
}

/// What a program is started with, as Windows takes it.
struct Asked {
    program: Vec<u16>,
    line: Vec<u16>,
    variables: Vec<u16>,
    /// The folder it starts in: Windows' own, which it can read, and so not the person's.
    folder: Vec<u16>,
}

impl Asked {
    fn of(what: &Start<'_>) -> io::Result<Self> {
        Ok(Self {
            program: wide(what.program)?,
            line: command_line(what.program, what.arguments)?,
            variables: environment(what.variables)?,
            folder: wide(env::var_os("SystemRoot").ok_or(io::ErrorKind::NotFound)?)?,
        })
    }
}

/// Starts the program: in the container, in the job, and holding nothing but the two pipes, all
/// before its first instruction runs.
fn launch(
    container: &Container,
    job: &OwnedHandle,
    pipes: [HANDLE; 2],
    asked: &mut Asked,
) -> windows::core::Result<OwnedHandle> {
    let nothing_granted = SECURITY_CAPABILITIES {
        AppContainerSid: container.id,
        ..SECURITY_CAPABILITIES::default()
    };
    let jobs = [HANDLE(job.as_raw_handle())];
    let mut attributes = Attributes::with_room_for(4)?;
    // SAFETY: each value is what Windows asks for with its attribute: the container with its
    // capabilities, a list of handles, a list of jobs, and a number of four bytes.
    unsafe {
        attributes.add(
            PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
            &nothing_granted,
        )?;
        attributes.add(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &pipes)?;
        attributes.add(PROC_THREAD_ATTRIBUTE_JOB_LIST, &jobs)?;
        attributes.add(PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, &NO_PROGRAMS)?;
    }
    let mut startup = STARTUPINFOEXW::default();
    startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
    startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
    [
        startup.StartupInfo.hStdInput,
        startup.StartupInfo.hStdOutput,
    ] = pipes;
    startup.lpAttributeList = attributes.list();
    let mut started = PROCESS_INFORMATION::default();
    // SAFETY: each text ends in a zero, the line may be written to, and the variables end in
    // two. The flags say that the startup is of the longer kind, which it is, and that the
    // variables are in units of two bytes, which they are. All of it outlives the call.
    unsafe {
        CreateProcessW(
            PCWSTR(asked.program.as_ptr()),
            Some(PWSTR(asked.line.as_mut_ptr())),
            None,
            None,
            true,
            // Without a console there is none for it to start another program for.
            EXTENDED_STARTUPINFO_PRESENT | DETACHED_PROCESS | CREATE_UNICODE_ENVIRONMENT,
            Some(asked.variables.as_ptr().cast()),
            PCWSTR(asked.folder.as_ptr()),
            (&raw const startup).cast(),
            &mut started,
        )?;
    }
    // SAFETY: both handles were just given to this program, and nothing else holds them.
    unsafe {
        drop(OwnedHandle::from_raw_handle(started.hThread.0));
        Ok(OwnedHandle::from_raw_handle(started.hProcess.0))
    }
}

pub fn start(what: &Start<'_>) -> Result<(Process, PipeWriter, PipeReader), NotLocked> {
    let container = Container::named(what.container).map_err(NotLocked::Making)?;
    for file in what.may_read {
        container
            .let_read(file)
            .map_err(|error| NotLocked::Reading {
                file: file
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned(),
                error,
            })?;
    }
    let mut asked = Asked::of(what).map_err(NotLocked::Starting)?;
    let job = job(what.most_memory).map_err(|error| NotLocked::Starting(said(&error)))?;
    let (its_input, input) = io::pipe().map_err(NotLocked::Starting)?;
    let (output, its_output) = io::pipe().map_err(NotLocked::Starting)?;
    let pipes = [its_input.as_raw_handle(), its_output.as_raw_handle()].map(HANDLE);
    for pipe in pipes {
        // SAFETY: both ends are open, and stay so until the program has them.
        unsafe { SetHandleInformation(pipe, HANDLE_FLAG_INHERIT.0, HANDLE_FLAG_INHERIT) }
            .map_err(|error| NotLocked::Starting(said(&error)))?;
    }
    // A program that cannot start would put a box on the screen and wait for an answer to it,
    // unless the one that starts it has asked for none. Windows advises every program to ask.
    // SAFETY: this points to nothing, and only adds to what was asked for before.
    unsafe { SetErrorMode(THREAD_ERROR_MODE(GetErrorMode() | SEM_FAILCRITICALERRORS.0)) };

    let mut begin = || launch(&container, &job, pipes, &mut asked);
    // The container is in Windows' list already, but for the first time of all.
    let process = begin().or_else(|_| {
        let turn = Turn::with(what.container).map_err(NotLocked::Making)?;
        // Another program may have entered it while this one waited.
        begin().or_else(|_| {
            container.register(&turn).map_err(NotLocked::Making)?;
            begin().map_err(|error| NotLocked::Starting(said(&error)))
        })
    })?;
    Ok((Process { process, job }, input, output))
}

/// A program that was started inside the lock, and its job.
pub struct Process {
    process: OwnedHandle,
    job: OwnedHandle,
}

impl Process {
    pub fn ended_within(&self, limit: Duration) -> Option<ExitStatus> {
        let process = HANDLE(self.process.as_raw_handle());
        // The largest number would mean to wait for ever.
        let limit =
            u32::try_from(limit.as_millis()).map_or(INFINITE - 1, |ms| ms.min(INFINITE - 1));
        // SAFETY: the handle is this program's own, and open.
        if unsafe { WaitForSingleObject(process, limit) } != WAIT_OBJECT_0 {
            return None;
        }
        let mut code = 0;
        // SAFETY: as above, and the answer has a place to go.
        unsafe { GetExitCodeProcess(process, &mut code) }.ok()?;
        Some(ExitStatus::from_raw(code))
    }

    pub fn most_held(&self) -> u64 {
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        // SAFETY: the job is open, and there is room for an answer of the type that this class
        // of information gives, whose size is said.
        let told = unsafe {
            QueryInformationJobObject(
                Some(HANDLE(self.job.as_raw_handle())),
                JobObjectExtendedLimitInformation,
                (&raw mut limits).cast(),
                size_of_val(&limits) as u32,
                None,
            )
        };
        // Where Windows does not say, the job's own limit holds all the same.
        told.map_or(0, |()| limits.PeakProcessMemoryUsed as u64)
    }
}

pub fn locked_in() -> bool {
    let mut token = HANDLE::default();
    // SAFETY: this program may always look at its own token, and the handle has a place to go.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_err() {
        return false;
    }
    // SAFETY: the handle was just given to this program, and nothing else holds it.
    let token = unsafe { OwnedHandle::from_raw_handle(token.0) };
    let (mut inside, mut size) = (0_u32, 0);
    // SAFETY: the token is open, and the answer is a number of four bytes, whose size is given.
    unsafe {
        GetTokenInformation(
            HANDLE(token.as_raw_handle()),
            TokenIsAppContainer,
            Some((&raw mut inside).cast()),
            size_of_val(&inside) as u32,
            &mut size,
        )
    }
    .is_ok()
        && inside != 0
}

pub fn forget(container: &str) -> io::Result<()> {
    let name = wide(container)?;
    let _turn = Turn::with(container)?;
    // SAFETY: the name ends in a zero, and outlives the call.
    unsafe { DeleteAppContainerProfile(PCWSTR(name.as_ptr())) }.map_err(|error| said(&error))
}
