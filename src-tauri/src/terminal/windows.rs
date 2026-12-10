use crate::{
    error::{AppError, Result},
    shell::Dialect,
};
use std::{
    fs::File,
    mem::{size_of, zeroed},
    os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle},
    path::Path,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::INVALID_HANDLE_VALUE,
    System::{Console::*, JobObjects::*, Pipes::*, Threading::*},
};
fn fail() -> AppError {
    std::io::Error::last_os_error().into()
}
fn wide(value: &std::ffi::OsStr) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    value.encode_wide().chain(Some(0)).collect()
}
struct Console(HPCON);
impl Drop for Console {
    fn drop(&mut self) {
        if self.0 != 0 {
            // SAFETY: this wrapper uniquely owns a successfully created pseudoconsole.
            unsafe {
                ClosePseudoConsole(self.0);
            }
        }
    }
}
struct Attributes {
    words: Vec<usize>,
    initialized: bool,
}
impl Attributes {
    fn ptr(&mut self) -> LPPROC_THREAD_ATTRIBUTE_LIST {
        self.words.as_mut_ptr().cast()
    }
}
impl Drop for Attributes {
    fn drop(&mut self) {
        if self.initialized {
            // SAFETY: initialized attribute list, backed by this aligned allocation.
            unsafe {
                DeleteProcThreadAttributeList(self.ptr());
            }
        }
    }
}
pub(super) struct Pty {
    console: Console,
    process: OwnedHandle,
    job: OwnedHandle,
    killed: bool,
}
impl Pty {
    pub fn spawn(
        path: &str,
        dialect: Dialect,
        cwd: &Path,
        cols: u16,
        rows: u16,
    ) -> Result<(Self, File, File)> {
        // SAFETY: all Win32 pointers reference initialized owned buffers for the duration of each call.
        // Fresh pipe/process/job handles are immediately transferred to OwnedHandle/File.
        unsafe {
            let pipe = || -> Result<(OwnedHandle, OwnedHandle)> {
                let mut read = null_mut();
                let mut write = null_mut();
                if CreatePipe(&mut read, &mut write, null(), 65536) == 0 {
                    return Err(fail());
                }
                Ok((
                    OwnedHandle::from_raw_handle(read),
                    OwnedHandle::from_raw_handle(write),
                ))
            };
            let (input_read, input_write) = pipe()?;
            let (output_read, output_write) = pipe()?;
            // Do not permit a full input pipe to block the terminal registry/Stop path.
            let mode = PIPE_NOWAIT;
            if SetNamedPipeHandleState(input_write.as_raw_handle(), &mode, null(), null()) == 0 {
                return Err(fail());
            }
            let mut hpc = 0;
            if CreatePseudoConsole(
                COORD {
                    X: cols as i16,
                    Y: rows as i16,
                },
                input_read.as_raw_handle(),
                output_write.as_raw_handle(),
                0,
                &mut hpc,
            ) < 0
            {
                return Err(AppError::new("unavailable"));
            }
            let console = Console(hpc);
            let mut bytes = 0usize;
            InitializeProcThreadAttributeList(null_mut(), 1, 0, &mut bytes);
            if bytes == 0 || bytes > 1_048_576 {
                return Err(fail());
            }
            let mut attributes = Attributes {
                words: vec![0; bytes.div_ceil(size_of::<usize>())],
                initialized: false,
            };
            if InitializeProcThreadAttributeList(attributes.ptr(), 1, 0, &mut bytes) == 0 {
                return Err(fail());
            }
            attributes.initialized = true;
            if UpdateProcThreadAttribute(
                attributes.ptr(),
                0,
                PROC_THREAD_ATTRIBUTE_PSEUDOCONSOLE as usize,
                hpc as *const _,
                size_of::<HPCON>(),
                null_mut(),
                null(),
            ) == 0
            {
                return Err(fail());
            }
            let job_raw = CreateJobObjectW(null(), null());
            if job_raw.is_null() {
                return Err(fail());
            }
            let job = OwnedHandle::from_raw_handle(job_raw);
            let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = zeroed();
            limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            if SetInformationJobObject(
                job.as_raw_handle(),
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
            {
                return Err(fail());
            }
            let args = match dialect {
                Dialect::Powershell => " -NoLogo -NoProfile",
                Dialect::Cmd => " /D /Q /K",
                Dialect::Posix => " -i",
            };
            let application = wide(std::ffi::OsStr::new(path));
            let mut command = wide(std::ffi::OsStr::new(&format!("\"{path}\"{args}")));
            let cwd = wide(cwd.as_os_str());
            let mut startup: STARTUPINFOEXW = zeroed();
            startup.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
            // A GUI app/test host can have redirected standard handles. Do not
            // inherit those and bypass ConPTY: request console-owned stdio.
            startup.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
            startup.StartupInfo.hStdInput = INVALID_HANDLE_VALUE;
            startup.StartupInfo.hStdOutput = INVALID_HANDLE_VALUE;
            startup.StartupInfo.hStdError = INVALID_HANDLE_VALUE;
            startup.lpAttributeList = attributes.ptr();
            let mut info: PROCESS_INFORMATION = zeroed();
            if CreateProcessW(
                application.as_ptr(),
                command.as_mut_ptr(),
                null(),
                null(),
                0,
                EXTENDED_STARTUPINFO_PRESENT | CREATE_SUSPENDED,
                null(),
                cwd.as_ptr(),
                &startup.StartupInfo,
                &mut info,
            ) == 0
            {
                return Err(fail());
            }
            let process = OwnedHandle::from_raw_handle(info.hProcess);
            let thread = OwnedHandle::from_raw_handle(info.hThread);
            // Assign while suspended, before the shell can spawn any descendant.
            if AssignProcessToJobObject(job.as_raw_handle(), process.as_raw_handle()) == 0 {
                TerminateProcess(process.as_raw_handle(), 1);
                return Err(fail());
            }
            let pty = Self {
                console,
                process,
                job,
                killed: false,
            };
            if ResumeThread(thread.as_raw_handle()) == u32::MAX {
                return Err(fail());
            }
            drop(input_read);
            drop(output_write);
            Ok((pty, File::from(output_read), File::from(input_write)))
        }
    }
    pub fn status(&mut self) -> Result<Option<i32>> {
        let mut code = 0;
        // SAFETY: live process handle, initialized output pointer. Wait distinguishes actual exit259.
        unsafe {
            if WaitForSingleObject(self.process.as_raw_handle(), 0) == 0 {
                if GetExitCodeProcess(self.process.as_raw_handle(), &mut code) == 0 {
                    return Err(fail());
                }
                Ok(Some(code as i32))
            } else if WaitForSingleObject(self.process.as_raw_handle(), 0) == 0xFFFFFFFF {
                Err(fail())
            } else {
                Ok(None)
            }
        }
    }
    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<()> {
        // SAFETY: live pseudoconsole and validated dimensions.
        if unsafe {
            ResizePseudoConsole(
                self.console.0,
                COORD {
                    X: cols as i16,
                    Y: rows as i16,
                },
            )
        } < 0
        {
            return Err(AppError::new("io"));
        }
        Ok(())
    }
    pub fn kill(&mut self) -> Result<()> {
        if !self.killed {
            // SAFETY: unique job ownership; never accepts caller-supplied PIDs.
            unsafe {
                if TerminateJobObject(self.job.as_raw_handle(), 1) == 0 {
                    return Err(fail());
                }
            }
            self.killed = true;
        }
        Ok(())
    }
}
impl Drop for Pty {
    fn drop(&mut self) {
        let _ = self.kill();
    }
}
