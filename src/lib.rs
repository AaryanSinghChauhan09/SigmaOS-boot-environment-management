#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! SigmaOS-boot-environment-management: kernel command line and boot
//! environment inspection/management.
//!
//! - `/proc/cmdline` parser → BootParam list (key=value, flags, quoted
//!   values with spaces).
//! - Parameter classification: boot-critical (root/init/rdinit),
//!   display (quiet/splash/vt.), security (secureboot/lockdown/memmap),
//!   debugging (loglevel/ignore_loglevel), mitigations, systemd.*,
//!   hardware quirks.
//! - mokutil SecureBoot state backend (`mokutil --sb-state`).
//! - Boot environment snapshot: kernel release, boot_id, cmdline,
//!   secureboot, EFI presence.
//!
//! Env: SIGMAOS_PROC_CMDLINE, SIGMAOS_MOKUTIL.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

fn proc_cmdline() -> PathBuf {
    PathBuf::from(std::env::var("SIGMAOS_PROC_CMDLINE").unwrap_or_else(|_| "/proc/cmdline".into()))
}

fn mokutil() -> String {
    std::env::var("SIGMAOS_MOKUTIL").unwrap_or_else(|_| "mokutil".into())
}

fn read_file(p: &PathBuf) -> Option<String> {
    fs::read_to_string(p).ok().map(|s| s.trim().to_string())
}

/// One kernel command-line parameter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BootParam {
    /// Parameter name.
    pub key: String,
    /// Value if `key=value` form.
    pub value: Option<String>,
    /// True for bare flag params (no `=`).
    pub is_flag: bool,
}

/// Classification of a parameter's role.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ParamClass {
    /// Root/init selection: root=, rootflags=, init=, rdinit=, BOOT_IMAGE=.
    BootCritical,
    /// Filesystem/mount: ro, rw, rootfstype=, rootflags=, resume=, resume_offset=.
    Mount,
    /// Display/console: quiet, splash, vt.global_cursor_default=, console=, fbcon=.
    Console,
    /// Security: secureboot=, lockdown=, memmap=, initcall_blacklist=, mitigations=.
    Security,
    /// Debugging: loglevel=, ignore_loglevel, earlyprintk, initcall_debug, printk.time=.
    Debug,
    /// Systemd: systemd.*, rd.systemd.*.
    Systemd,
    /// Hardware quirks: acpi=, pci=, iomem=, crashkernel=, microcode.
    Hardware,
    /// Module params: module.sig_enforce, names with '.' are often module params.
    Module,
    /// Unknown/other.
    Other,
}

/// Classify a param key.
pub fn classify(key: &str) -> ParamClass {
    match key {
        "root" | "init" | "rdinit" | "BOOT_IMAGE" | "rootflags" => ParamClass::BootCritical,
        "ro" | "rw" | "rootfstype" | "resume" | "resume_offset" => ParamClass::Mount,
        "quiet" | "splash" | "vt.global_cursor_default" | "console" | "fbcon" | "vga" => {
            ParamClass::Console
        }
        "secureboot" | "lockdown" | "memmap" | "initcall_blacklist" | "mitigations" => {
            ParamClass::Security
        }
        "loglevel" | "ignore_loglevel" | "earlyprintk" | "initcall_debug" | "printk.time" => {
            ParamClass::Debug
        }
        "crashkernel" | "acpi" | "pci" | "iomem" | "microcode" => ParamClass::Hardware,
        _ => {
            if key.starts_with("systemd.") || key.starts_with("rd.systemd.") {
                ParamClass::Systemd
            } else if key.contains('.') && !key.starts_with("BOOT") {
                ParamClass::Module
            } else {
                ParamClass::Other
            }
        }
    }
}

/// Parse /proc/cmdline content: whitespace-separated tokens,
/// `key=value` pairs, flags. Handles quoted values with spaces.
pub fn parse_cmdline(text: &str) -> Vec<BootParam> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        // Skip whitespace.
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        // Read token, honoring double quotes.
        let start = i;
        let mut in_quote = false;
        while i < bytes.len() {
            let c = bytes[i];
            if c == b'"' {
                in_quote = !in_quote;
                i += 1;
                continue;
            }
            if c.is_ascii_whitespace() && !in_quote {
                break;
            }
            i += 1;
        }
        let raw = &text[start..i];
        // Strip surrounding quotes if whole token quoted.
        let tok = raw.trim_matches('"');
        if tok.is_empty() {
            continue;
        }
        if let Some(eq) = tok.find('=') {
            let key = tok[..eq].to_string();
            let value = tok[eq + 1..].to_string();
            // Strip quotes around value.
            let value = value.trim_matches('"').to_string();
            out.push(BootParam {
                key,
                value: Some(value),
                is_flag: false,
            });
        } else {
            out.push(BootParam {
                key: tok.to_string(),
                value: None,
                is_flag: true,
            });
        }
    }
    out
}

/// Read and parse the live /proc/cmdline.
pub fn current_cmdline() -> Vec<BootParam> {
    read_file(&proc_cmdline())
        .map(|t| parse_cmdline(&t))
        .unwrap_or_default()
}

/// Get a param value by key.
pub fn get<'a>(params: &'a [BootParam], key: &str) -> Option<&'a str> {
    params
        .iter()
        .find(|p| p.key == key)
        .and_then(|p| p.value.as_deref())
        .or_else(|| {
            params
                .iter()
                .find(|p| p.key == key && p.is_flag)
                .map(|_| "")
        })
}

/// Whether a flag param is present.
pub fn has_flag(params: &[BootParam], key: &str) -> bool {
    params
        .iter()
        .any(|p| p.key == key && (p.is_flag || p.value.is_some()))
}

/// Group params by class.
pub fn group_by_class(params: &[BootParam]) -> BTreeMap<ParamClass, Vec<&BootParam>> {
    let mut m: BTreeMap<ParamClass, Vec<&BootParam>> = BTreeMap::new();
    for p in params {
        m.entry(classify(&p.key)).or_default().push(p);
    }
    m
}

/// Secure Boot state via mokutil.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecureBoot {
    Enabled,
    Disabled,
    SetupMode,
    UserMode,
    Unknown,
}

/// Parse mokutil --sb-state output.
pub fn parse_sb_state(text: &str) -> SecureBoot {
    let t = text.to_lowercase();
    if t.contains("secureboot enabled") {
        SecureBoot::Enabled
    } else if t.contains("secureboot disabled") {
        SecureBoot::Disabled
    } else if t.contains("setup mode") {
        SecureBoot::SetupMode
    } else if t.contains("user mode") {
        SecureBoot::UserMode
    } else {
        SecureBoot::Unknown
    }
}

/// Live mokutil query.
pub fn secure_boot_state() -> Option<SecureBoot> {
    let out = Command::new(mokutil()).args(["--sb-state"]).output().ok()?;
    if !out.status.success() {
        return None;
    }
    Some(parse_sb_state(&String::from_utf8_lossy(&out.stdout)))
}

/// Whether EFI runtime is present.
pub fn efi_present() -> bool {
    PathBuf::from("/sys/firmware/efi").is_dir()
}

/// Boot environment snapshot.
#[derive(Debug, Clone)]
pub struct BootEnv {
    /// Kernel release (`uname -r` equivalent via /proc/sys/kernel/osrelease).
    pub kernel_release: String,
    /// Boot ID (/proc/sys/kernel/random/boot_id).
    pub boot_id: String,
    /// Parsed cmdline.
    pub cmdline: Vec<BootParam>,
    /// SecureBoot state.
    pub secure_boot: Option<SecureBoot>,
    /// EFI runtime present.
    pub efi: bool,
}

/// Collect the current boot environment.
pub fn snapshot() -> BootEnv {
    BootEnv {
        kernel_release: read_file(&PathBuf::from("/proc/sys/kernel/osrelease")).unwrap_or_default(),
        boot_id: read_file(&PathBuf::from("/proc/sys/kernel/random/boot_id")).unwrap_or_default(),
        cmdline: current_cmdline(),
        secure_boot: secure_boot_state(),
        efi: efi_present(),
    }
}

/// Find the root= device spec.
pub fn root_device(params: &[BootParam]) -> Option<&str> {
    get(params, "root")
}

/// Whether the kernel was told to be read-only at boot (ro flag).
pub fn boot_readonly(params: &[BootParam]) -> bool {
    params.iter().any(|p| p.key == "ro" && p.is_flag)
        || params
            .iter()
            .any(|p| p.key == "rootflags" && p.value.as_deref() == Some("ro"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_cmdline_basic() {
        let p = parse_cmdline("BOOT_IMAGE=/boot/vmlinuz root=UUID=abc ro quiet splash");
        assert_eq!(p.len(), 5);
        assert_eq!(p[0].key, "BOOT_IMAGE");
        assert_eq!(p[0].value.as_deref(), Some("/boot/vmlinuz"));
        assert!(p[3].is_flag && p[3].key == "quiet");
    }

    #[test]
    fn parse_cmdline_quoted() {
        let p = parse_cmdline(r#"console=ttyS0,115200 loglevel=7 mitigations=off audit=1"#);
        assert!(p.iter().any(|x| x.key == "console"));
        let p2 = parse_cmdline(r#"BOOT_IMAGE="/boot/my kernel" root=/dev/sda1"#);
        assert_eq!(p2[0].value.as_deref(), Some("/boot/my kernel"));
    }

    #[test]
    fn classify_known() {
        assert_eq!(classify("root"), ParamClass::BootCritical);
        assert_eq!(classify("init"), ParamClass::BootCritical);
        assert_eq!(classify("quiet"), ParamClass::Console);
        assert_eq!(classify("loglevel"), ParamClass::Debug);
        assert_eq!(classify("systemd.unit"), ParamClass::Systemd);
        assert_eq!(classify("module.sig_enforce"), ParamClass::Module);
        assert_eq!(classify("acpi"), ParamClass::Hardware);
        assert_eq!(classify("randomkey"), ParamClass::Other);
    }

    #[test]
    fn get_and_flag() {
        let p = parse_cmdline("root=/dev/sda1 ro quiet loglevel=7");
        assert_eq!(get(&p, "root"), Some("/dev/sda1"));
        assert_eq!(get(&p, "quiet"), Some(""));
        assert!(has_flag(&p, "quiet"));
        assert!(!has_flag(&p, "splash"));
    }

    #[test]
    fn group_by_class_works() {
        let p = parse_cmdline("root=/dev/sda1 quiet loglevel=7 systemd.unit=emergency.target");
        let g = group_by_class(&p);
        assert_eq!(g[&ParamClass::BootCritical].len(), 1);
        assert_eq!(g[&ParamClass::Console].len(), 1);
        assert_eq!(g[&ParamClass::Debug].len(), 1);
        assert_eq!(g[&ParamClass::Systemd].len(), 1);
    }

    #[test]
    fn sb_state_parse() {
        assert_eq!(parse_sb_state("SecureBoot enabled"), SecureBoot::Enabled);
        assert_eq!(parse_sb_state("SecureBoot disabled"), SecureBoot::Disabled);
        assert_eq!(
            parse_sb_state("SecureBoot is in Setup Mode"),
            SecureBoot::SetupMode
        );
        assert_eq!(parse_sb_state("garbage"), SecureBoot::Unknown);
    }

    #[test]
    fn root_and_ro() {
        let p = parse_cmdline("root=UUID=xyz ro");
        assert_eq!(root_device(&p), Some("UUID=xyz"));
        assert!(boot_readonly(&p));
        let p2 = parse_cmdline("root=/dev/sda1 rw");
        assert!(!boot_readonly(&p2));
    }
}
