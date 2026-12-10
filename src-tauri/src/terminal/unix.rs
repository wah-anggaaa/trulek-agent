use crate::{error::Result, shell::Dialect};
use std::{
    fs::File,
    os::{
        fd::{AsRawFd, FromRawFd},
        unix::process::CommandExt,
    },
    path::Path,
    process::{Child, Command, Stdio},
};
pub(super) struct Pty {
    child: Child,
    master: File,
    killed: bool,
    exit: Option<i32>,
}
impl Pty {
    pub fn spawn(
        path: &str,
        dialect: Dialect,
        cwd: &Path,
        cols: u16,
        rows: u16,
    ) -> Result<(Self, File, File)> {
        let mut master = -1;
        let mut slave = -1;
        let size = libc::winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: openpty initializes two distinct owned descriptors; pointers remain valid.
        if unsafe {
            libc::openpty(
                &mut master,
                &mut slave,
                std::ptr::null_mut(),
                std::ptr::null(),
                &size,
            )
        } < 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        // SAFETY: successful openpty transfers ownership of these fresh descriptors.
        let master = unsafe { File::from_raw_fd(master) };
        let slave = unsafe { File::from_raw_fd(slave) };
        // CLOEXEC on all original and cloned descriptors; stdio duplicates are set up by Command.
        for fd in [master.as_raw_fd(), slave.as_raw_fd()] {
            // SAFETY: both descriptors are live, no pointer arguments.
            if unsafe { libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC) } < 0 {
                return Err(std::io::Error::last_os_error().into());
            }
        }
        let mut command = Command::new(path);
        match dialect {
            Dialect::Powershell => {
                command.args(["-NoLogo", "-NoProfile"]);
            }
            Dialect::Cmd => {
                command.arg("/Q");
            }
            Dialect::Posix => {
                command.arg("-i");
            }
        }
        command
            .current_dir(cwd)
            .env("TERM", "xterm-256color")
            .stdin(Stdio::from(slave.try_clone()?))
            .stdout(Stdio::from(slave.try_clone()?))
            .stderr(Stdio::from(slave));
        // SAFETY: pre_exec only invokes async-signal-safe libc operations, with fd0 already redirected.
        unsafe {
            command.pre_exec(|| {
                if libc::setsid() < 0 || libc::ioctl(0, libc::TIOCSCTTY, 0) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = command.spawn()?;
        let pty = Self {
            child,
            master,
            killed: false,
            exit: None,
        };
        // SAFETY: master is owned; nonblocking applies to reader/writer duplicates too.
        if unsafe { libc::fcntl(pty.master.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) } < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        let reader = pty.master.try_clone()?;
        let writer = pty.master.try_clone()?;
        Ok((pty, reader, writer))
    }
    pub fn status(&mut self) -> Result<Option<i32>> {
        if self.exit.is_some() {
            return Ok(self.exit);
        }
        // Observe without reaping, so the PID cannot be reused before group cleanup.
        let mut info: libc::siginfo_t = unsafe { std::mem::zeroed() };
        // SAFETY: valid siginfo output and our own child PID, WNOWAIT preserves ownership.
        if unsafe {
            libc::waitid(
                libc::P_PID,
                self.child.id(),
                &mut info,
                libc::WEXITED | libc::WNOHANG | libc::WNOWAIT,
            )
        } < 0
        {
            return Err(std::io::Error::last_os_error().into());
        }
        // SAFETY: waitid initialized siginfo_t; si_pid is valid for child status notifications.
        if unsafe { info.si_pid() } != 0 {
            self.kill()?;
        }
        Ok(self.exit)
    }
    pub fn resize(&mut self, cols: u16, rows: u16) -> Result<()> {
        let size = libc::winsize {
            ws_row: rows,
            ws_col: cols,
            ws_xpixel: 0,
            ws_ypixel: 0,
        };
        // SAFETY: live PTY descriptor and initialized winsize.
        if unsafe { libc::ioctl(self.master.as_raw_fd(), libc::TIOCSWINSZ, &size) } < 0 {
            return Err(std::io::Error::last_os_error().into());
        }
        Ok(())
    }
    pub fn kill(&mut self) -> Result<()> {
        if self.killed {
            return Ok(());
        }
        self.killed = true;
        // SAFETY: PID is reserved by our unreaped child; kill only its owned process group.
        unsafe {
            libc::kill(-(self.child.id() as i32), libc::SIGKILL);
        }
        let _ = self.child.kill();
        if let Ok(status) = self.child.wait() {
            use std::os::unix::process::ExitStatusExt;
            self.exit = Some(
                status
                    .code()
                    .unwrap_or_else(|| 128 + status.signal().unwrap_or(0)),
            );
        }
        Ok(())
    }
}
impl Drop for Pty {
    fn drop(&mut self) {
        let _ = self.kill();
    }
}
