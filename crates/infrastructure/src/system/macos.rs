//! macOS: TCC permission checks and the LoginWindow agent (ShareMouse installs the same
//! "pre login agent": `LimitLoadToSessionType=LoginWindow`).

use std::{path::Path, process::Command};

use core_foundation::{base::TCFType, boolean::CFBoolean, dictionary::CFDictionary, string::CFString};
use core_foundation::{dictionary::CFDictionaryRef, string::CFStringRef};
use puppet_application::AppResult;
use puppet_domain::{Permission, PermissionKind};

use super::err;

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: CFDictionaryRef) -> u8;
    static kAXTrustedCheckOptionPrompt: CFStringRef;
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOHIDCheckAccess(request: u32) -> u32;
    fn IOHIDRequestAccess(request: u32) -> u8;
}

const IOHID_REQUEST_LISTEN_EVENT: u32 = 1;
const IOHID_ACCESS_GRANTED: u32 = 0;

// shortcut: reports the permission of the process asking (the app). Once puppet-mkd runs
// under launchd it is its own TCC client; ask the daemon over IPC when that exists.
pub fn permissions() -> Vec<Permission> {
    use PermissionKind::*;
    [Accessibility, InputMonitoring].into_iter().map(|kind| Permission { kind, granted: granted(kind) }).collect()
}

fn granted(kind: PermissionKind) -> bool {
    // SAFETY: plain C calls without arguments that point anywhere.
    unsafe {
        match kind {
            PermissionKind::Accessibility => AXIsProcessTrusted() != 0,
            PermissionKind::InputMonitoring => IOHIDCheckAccess(IOHID_REQUEST_LISTEN_EVENT) == IOHID_ACCESS_GRANTED,
        }
    }
}

/// Both calls add the app to the list in System Settings (switched off), so the user only
/// has to flip it on. The system prompt shows once; afterwards we open the pane ourselves.
pub fn request(kind: PermissionKind) -> AppResult<()> {
    // SAFETY: the dictionary and the static key outlive the call.
    let ok = unsafe {
        match kind {
            PermissionKind::Accessibility => {
                let key = CFString::wrap_under_get_rule(kAXTrustedCheckOptionPrompt);
                let opts = CFDictionary::from_CFType_pairs(&[(key, CFBoolean::true_value())]);
                AXIsProcessTrustedWithOptions(opts.as_concrete_TypeRef()) != 0
            }
            PermissionKind::InputMonitoring => IOHIDRequestAccess(IOHID_REQUEST_LISTEN_EVENT) != 0,
        }
    };
    if ok {
        return Ok(());
    }
    let pane = match kind {
        PermissionKind::Accessibility => "Privacy_Accessibility",
        PermissionKind::InputMonitoring => "Privacy_ListenEvent",
    };
    let url = format!("x-apple.systempreferences:com.apple.preference.security?{pane}");
    Command::new("/usr/bin/open").arg(url).status().map_err(err).map(drop)
}

const AGENT: &str = "/Library/LaunchAgents/com.puppetmk.daemon.loginwindow.plist";

pub fn lock_screen_agent_installed() -> bool {
    Path::new(AGENT).exists()
}

// shortcut: in the LoginWindow session puppet-mkd runs as root and reads root's settings
// file, not the user's; share one system-wide settings file when sessions land.
pub fn set_lock_screen_agent(on: bool, daemon: &Path) -> AppResult<()> {
    let script = if on {
        let tmp = std::env::temp_dir().join("com.puppetmk.daemon.loginwindow.plist");
        std::fs::write(&tmp, agent_plist(daemon)).map_err(err)?;
        format!(
            "/bin/cp {src} {AGENT} && /usr/sbin/chown root:wheel {AGENT} && /bin/chmod 644 {AGENT}",
            src = sh_quote(&tmp.to_string_lossy())
        )
    } else {
        format!("/bin/rm -f {AGENT}")
    };
    // The system password dialog; cancelling it is an error (-128) the UI shows as is.
    let apple = format!("do shell script \"{}\" with administrator privileges", script.replace('\\', "\\\\").replace('"', "\\\""));
    let out = Command::new("/usr/bin/osascript").args(["-e", &apple]).output().map_err(err)?;
    if out.status.success() {
        Ok(())
    } else {
        Err(err(String::from_utf8_lossy(&out.stderr).trim()))
    }
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

fn agent_plist(daemon: &Path) -> String {
    let path = daemon.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>com.puppetmk.daemon.loginwindow</string>
	<key>LimitLoadToSessionType</key>
	<string>LoginWindow</string>
	<key>ProgramArguments</key>
	<array>
		<string>{path}</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>KeepAlive</key>
	<true/>
</dict>
</plist>
"#
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quoting_survives_shell_and_xml() {
        assert_eq!(sh_quote("/tmp/it's"), r"'/tmp/it'\''s'");
        let plist = agent_plist(Path::new("/Applications/A&B <x>.app/Contents/MacOS/puppet-mkd"));
        assert!(plist.contains("<string>/Applications/A&amp;B &lt;x&gt;.app/Contents/MacOS/puppet-mkd</string>"));
    }
}
