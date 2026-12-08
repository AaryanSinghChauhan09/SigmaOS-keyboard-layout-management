#![forbid(unsafe_code)]
//! SigmaOS-keyboard-layout-management: real keyboard layout backend.
//!
//! Console keymaps via `/etc/vconsole.conf` (`KEYMAP=`) + `loadkeys`;
//! X11 layouts via `setxkbmap`/`localectl`. Layout metadata comes
//! from xkb rules files (`/usr/share/X11/xkb/rules/base.lst`) or
//! `localectl list-x11-keymap-layouts`.
//!
//! Env overrides (tests):
//!   SIGMAOS_VCONSOLE_CONF — vconsole.conf path
//!   SIGMAOS_LOADKEYS     — loadkeys binary
//!   SIGMAOS_SETXKBMAP    — setxkbmap binary
//!   SIGMAOS_LOCALECTL    — localectl binary
//!   SIGMAOS_XKB_BASE_LST — base.lst path for layout listing

use std::fmt;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

const VCONSOLE_CONF: &str = "/etc/vconsole.conf";
const BASE_LST: &str = "/usr/share/X11/xkb/rules/base.lst";

#[derive(Debug)]
pub enum KbdError {
    Io(std::io::Error),
    Cmd(String),
    Parse(String),
}

impl fmt::Display for KbdError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(e) => write!(f, "{e}"),
            Self::Cmd(m) => write!(f, "{m}"),
            Self::Parse(m) => write!(f, "parse error: {m}"),
        }
    }
}

impl std::error::Error for KbdError {}

impl From<std::io::Error> for KbdError {
    fn from(e: std::io::Error) -> Self {
        Self::Io(e)
    }
}

fn vconsole_path() -> PathBuf {
    std::env::var_os("SIGMAOS_VCONSOLE_CONF")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(VCONSOLE_CONF))
}

fn run(bin: &str, args: &[&str]) -> Result<String, KbdError> {
    let out = Command::new(bin).args(args).output()?;
    if !out.status.success() {
        return Err(KbdError::Cmd(format!(
            "{bin} {}: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}

/// Parse KEYMAP= from vconsole.conf.
pub fn console_keymap() -> Result<Option<String>, KbdError> {
    let text = match fs::read_to_string(vconsole_path()) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    for line in text.lines() {
        let t = line.trim();
        if t.starts_with('#') {
            continue;
        }
        if let Some(v) = t.strip_prefix("KEYMAP=") {
            let v = v.trim().trim_matches('"').to_string();
            return Ok(if v.is_empty() { None } else { Some(v) });
        }
    }
    Ok(None)
}

/// Set KEYMAP in vconsole.conf, preserving other keys.
pub fn set_console_keymap(keymap: &str) -> Result<(), KbdError> {
    if keymap.is_empty() || keymap.contains(char::is_whitespace) {
        return Err(KbdError::Parse(format!("bad keymap '{keymap}'")));
    }
    let path = vconsole_path();
    let existing = fs::read_to_string(&path).unwrap_or_default();
    let mut out = String::new();
    let mut replaced = false;
    for line in existing.lines() {
        let t = line.trim_start();
        if !replaced && !t.starts_with('#') && t.starts_with("KEYMAP=") {
            out.push_str(&format!("KEYMAP={keymap}\n"));
            replaced = true;
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    if !replaced {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(&format!("KEYMAP={keymap}\n"));
    }
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("conf.tmp");
    fs::write(&tmp, out)?;
    fs::rename(&tmp, &path)?;
    Ok(())
}

/// Load a console keymap immediately via `loadkeys`.
pub fn load_keymap(keymap: &str) -> Result<(), KbdError> {
    let bin = std::env::var("SIGMAOS_LOADKEYS").unwrap_or_else(|_| "loadkeys".into());
    run(&bin, &[keymap]).map(|_| ())
}

/// Parse `base.lst` layout section: lines "  us          English (US)".
pub fn parse_layouts_lst(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut in_layouts = false;
    for line in text.lines() {
        let t = line.trim_end();
        if t.starts_with("! layout") || t.starts_with("! Layouts") {
            in_layouts = true;
            continue;
        }
        if in_layouts && t.starts_with('!') {
            // next section
            if t.contains("variant") || t.contains("option") {
                break;
            }
            continue;
        }
        if !in_layouts {
            continue;
        }
        let t = t.trim();
        if t.is_empty() || t.starts_with('#') {
            continue;
        }
        // "  us          English (US)"
        let mut it = t.split_whitespace();
        let code = it.next().unwrap_or("");
        let desc = it.collect::<Vec<_>>().join(" ");
        if !code.is_empty() && !desc.is_empty() {
            out.push((code.to_string(), desc));
        }
    }
    out
}

/// List X11 layouts from base.lst (or localectl fallback).
pub fn list_x11_layouts() -> Result<Vec<(String, String)>, KbdError> {
    let lst = std::env::var("SIGMAOS_XKB_BASE_LST").unwrap_or_else(|_| BASE_LST.into());
    match fs::read_to_string(&lst) {
        Ok(text) => Ok(parse_layouts_lst(&text)),
        Err(_) => {
            // Fallback: localectl list-x11-keymap-layouts
            let bin = std::env::var("SIGMAOS_LOCALECTL").unwrap_or_else(|_| "localectl".into());
            let out = run(&bin, &["list-x11-keymap-layouts"])?;
            Ok(out
                .lines()
                .filter_map(|l| {
                    let t = l.trim();
                    if t.is_empty() {
                        None
                    } else {
                        Some((t.to_string(), String::new()))
                    }
                })
                .collect())
        }
    }
}

/// Current X11 layout via localectl.
pub fn current_x11_layout() -> Result<Option<String>, KbdError> {
    let bin = std::env::var("SIGMAOS_LOCALECTL").unwrap_or_else(|_| "localectl".into());
    match run(&bin, &["status"]) {
        Ok(out) => {
            for line in out.lines() {
                let t = line.trim();
                if t.starts_with("X11 Layout:") {
                    let v = t.trim_start_matches("X11 Layout:").trim();
                    return Ok(if v.is_empty() {
                        None
                    } else {
                        Some(v.to_string())
                    });
                }
            }
            Ok(None)
        }
        Err(_) => Ok(None),
    }
}

/// Apply X11 layout via setxkbmap (and localectl if available).
pub fn set_x11_layout(
    layout: &str,
    variant: Option<&str>,
    model: Option<&str>,
) -> Result<(), KbdError> {
    let mut args: Vec<String> = Vec::new();
    if let Some(m) = model {
        args.push(m.to_string());
    }
    args.push(layout.to_string());
    if let Some(v) = variant {
        args.push(v.to_string());
    }
    let argrefs: Vec<&str> = args.iter().map(String::as_str).collect();
    let bin = std::env::var("SIGMAOS_SETXKBMAP").unwrap_or_else(|_| "setxkbmap".into());
    run(&bin, &argrefs).map(|_| ())?;
    // Persist via localectl (best-effort).
    let lbin = std::env::var("SIGMAOS_LOCALECTL").unwrap_or_else(|_| "localectl".into());
    let mut largs = vec!["set-x11-keymap", layout];
    if let Some(v) = variant {
        largs.push(v);
    }
    let _ = Command::new(&lbin).args(&largs).output();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LST: &str = "\
! model
! Layouts
  us          English (US)
  de          German
  fr          French (France)
  gb          English (UK)
! variant
  deadacute   '\\' Dead Acute
";

    #[test]
    fn test_parse_layouts_lst() {
        let v = parse_layouts_lst(LST);
        assert_eq!(v.len(), 4);
        assert_eq!(v[0], ("us".into(), "English (US)".into()));
        assert_eq!(v[3].0, "gb");
    }

    #[test]
    fn test_vconsole_roundtrip() {
        let dir = std::env::temp_dir().join(format!("sigmaos-kbd-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let conf = dir.join("vconsole.conf");
        fs::write(&conf, "KEYMAP=us\nFONT=latarcyrheb-sun32\n").unwrap();
        std::env::set_var("SIGMAOS_VCONSOLE_CONF", &conf);
        assert_eq!(console_keymap().unwrap().as_deref(), Some("us"));
        set_console_keymap("de-latin1-nodeadkeys").unwrap();
        let text = fs::read_to_string(&conf).unwrap();
        assert!(text.contains("KEYMAP=de-latin1-nodeadkeys"));
        assert!(text.contains("FONT=latarcyrheb-sun32"));
        assert_eq!(
            console_keymap().unwrap().as_deref(),
            Some("de-latin1-nodeadkeys")
        );
        // empty file → append
        fs::write(&conf, "").unwrap();
        set_console_keymap("fr").unwrap();
        assert_eq!(console_keymap().unwrap().as_deref(), Some("fr"));
        std::env::remove_var("SIGMAOS_VCONSOLE_CONF");
        let _ = fs::remove_dir_all(&dir);
    }
}
