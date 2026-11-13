//! Windows elevation (spec 11). UIPI hides input from a normal process's low-level hooks
//! while an administrator window is focused (and blocks SendInput into it), so switching
//! stopped there. A Task Scheduler task with the highest privileges starts puppet-mkd
//! elevated without a UAC prompt; registering or removing it asks once.

use std::{
    os::windows::process::CommandExt,
    path::Path,
    process::{Command, Stdio},
};

use puppet_application::AppResult;
use windows_sys::{
    Win32::{
        Foundation::CloseHandle,
        System::Threading::{GetExitCodeProcess, INFINITE, WaitForSingleObject},
        UI::{
            Shell::{SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, ShellExecuteExW},
            WindowsAndMessaging::SW_HIDE,
        },
    },
    core::w,
};

use super::err;

const TASK: &str = "Puppet MK";
/// Marks a start by the task, which must not hand itself to the task again.
pub const ELEVATED_ARG: &str = "--elevated";
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

fn schtasks(args: &[&str]) -> bool {
    Command::new("schtasks")
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .status()
        .is_ok_and(|s| s.success())
}

pub fn task_installed() -> bool {
    schtasks(&["/Query", "/TN", TASK])
}

/// Starts puppet-mkd through the task. False when there is no task.
pub fn run_task() -> bool {
    schtasks(&["/Run", "/TN", TASK])
}

pub fn set_task(on: bool, daemon: &Path) -> AppResult<()> {
    let tmp = std::env::temp_dir().join("puppet-mk-task.xml");
    let params = if on {
        // UTF-16 with BOM: what schtasks /XML reads reliably.
        let bytes: Vec<u8> =
            std::iter::once(0xFEFF).chain(task_xml(daemon).encode_utf16()).flat_map(u16::to_le_bytes).collect();
        std::fs::write(&tmp, bytes).map_err(err)?;
        format!("/Create /F /TN \"{TASK}\" /XML \"{}\"", tmp.display())
    } else {
        format!("/Delete /F /TN \"{TASK}\"")
    };
    let code = run_as_admin(&params);
    let _ = std::fs::remove_file(&tmp);
    match code? {
        0 => Ok(()),
        c => Err(err(format!("schtasks exited with {c}"))),
    }
}

/// schtasks through the UAC prompt; waits for it. Cancelling the prompt is an error.
fn run_as_admin(params: &str) -> AppResult<u32> {
    let params: Vec<u16> = params.encode_utf16().chain([0]).collect();
    // SAFETY: the strings outlive the call; the process handle is closed below.
    unsafe {
        let mut info: SHELLEXECUTEINFOW = std::mem::zeroed();
        info.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
        info.fMask = SEE_MASK_NOCLOSEPROCESS;
        info.lpVerb = w!("runas");
        info.lpFile = w!("schtasks.exe");
        info.lpParameters = params.as_ptr();
        info.nShow = SW_HIDE;
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return Err(err(std::io::Error::last_os_error()));
        }
        WaitForSingleObject(info.hProcess, INFINITE);
        let mut code = 1;
        GetExitCodeProcess(info.hProcess, &mut code);
        CloseHandle(info.hProcess);
        Ok(code)
    }
}

/// No trigger: "start with the computer" (HKCU Run) and the app still decide when it starts;
/// this only lifts it. Task defaults that would hurt a background input service are undone:
/// the 72 h time limit, no start on battery, and below-normal priority (laggy hooks).
fn task_xml(daemon: &Path) -> String {
    let esc = |s: &str| s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    // The user running the app, not whoever approves the prompt (another admin account).
    let user = format!(
        "{}\\{}",
        std::env::var("USERDOMAIN").unwrap_or_default(),
        std::env::var("USERNAME").unwrap_or_default()
    );
    format!(
        r#"<?xml version="1.0" encoding="UTF-16"?>
<Task version="1.2" xmlns="http://schemas.microsoft.com/windows/2004/02/mit/task">
  <Principals>
    <Principal id="Author">
      <UserId>{user}</UserId>
      <LogonType>InteractiveToken</LogonType>
      <RunLevel>HighestAvailable</RunLevel>
    </Principal>
  </Principals>
  <Settings>
    <MultipleInstancesPolicy>IgnoreNew</MultipleInstancesPolicy>
    <DisallowStartIfOnBatteries>false</DisallowStartIfOnBatteries>
    <StopIfGoingOnBatteries>false</StopIfGoingOnBatteries>
    <AllowStartOnDemand>true</AllowStartOnDemand>
    <ExecutionTimeLimit>PT0S</ExecutionTimeLimit>
    <Priority>4</Priority>
  </Settings>
  <Actions Context="Author">
    <Exec>
      <Command>{path}</Command>
      <Arguments>{ELEVATED_ARG}</Arguments>
    </Exec>
  </Actions>
</Task>
"#,
        user = esc(&user),
        path = esc(&daemon.to_string_lossy()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn task_runs_the_daemon_elevated_without_default_limits() {
        let xml = task_xml(Path::new(r"C:\Apps\R&D <x>\puppet-mkd.exe"));
        assert!(xml.contains(r"<Command>C:\Apps\R&amp;D &lt;x&gt;\puppet-mkd.exe</Command>"));
        assert!(xml.contains("<Arguments>--elevated</Arguments>"));
        assert!(xml.contains("<RunLevel>HighestAvailable</RunLevel>"));
        assert!(xml.contains("<ExecutionTimeLimit>PT0S</ExecutionTimeLimit>"));
    }
}
