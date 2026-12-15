#![forbid(unsafe_code)]
//! SigmaOS-keyboard-layout-management CLI.
//!
//!   kbdmap vc                  Show console keymap (vconsole.conf)
//!   kbdmap vc-set KEYMAP        Set console keymap (+ optional loadkeys)
//!   kbdmap vc-load KEYMAP       loadkeys KEYMAP now
//!   kbdmap x11                  Show current X11 layout
//!   kbdmap x11-set LAYOUT [VARIANT]  setxkbmap + localectl persist
//!   kbdmap layouts [FILTER]     List X11 layouts from base.lst
//!
//! Env: SIGMAOS_VCONSOLE_CONF, SIGMAOS_LOADKEYS, SIGMAOS_SETXKBMAP,
//!      SIGMAOS_LOCALECTL, SIGMAOS_XKB_BASE_LST.

use std::process::ExitCode;

use keyboard_layout_management::{
    console_keymap, current_x11_layout, list_x11_layouts, load_keymap, set_console_keymap,
    set_x11_layout,
};

fn fail(msg: impl std::fmt::Display) -> ExitCode {
    eprintln!("sigmaos-keyboard-layout-management: {msg}");
    ExitCode::FAILURE
}

const USAGE: &str = "usage: sigmaos-keyboard-layout-management <command>\n\
         \n\
         commands:\n\
         \x20 vc\n\
         \x20 vc-set KEYMAP [--load]\n\
         \x20 vc-load KEYMAP\n\
         \x20 x11\n\
         \x20 x11-set LAYOUT [VARIANT]\n\
         \x20 layouts [FILTER]";

fn usage() -> ! {
    eprintln!("{USAGE}");
    std::process::exit(2);
}

fn help() -> ! {
    println!("{USAGE}");
    std::process::exit(0);
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() || args[0] == "-h" || args[0] == "--help" {
        help();
    }
    match args[0].as_str() {
        "vc" => match console_keymap() {
            Ok(Some(k)) => {
                println!("{k}");
                ExitCode::SUCCESS
            }
            Ok(None) => {
                println!("us");
                ExitCode::SUCCESS
            }
            Err(e) => fail(e),
        },
        "vc-set" => {
            let Some(km) = args.get(1) else { usage() };
            match set_console_keymap(km) {
                Ok(()) => {
                    println!("KEYMAP={km}");
                    if args.iter().any(|a| a == "--load") {
                        match load_keymap(km) {
                            Ok(()) => println!("loaded"),
                            Err(e) => eprintln!("loadkeys: {e}"),
                        }
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "vc-load" => {
            let Some(km) = args.get(1) else { usage() };
            match load_keymap(km) {
                Ok(()) => {
                    println!("loaded {km}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "x11" => match current_x11_layout() {
            Ok(Some(l)) => {
                println!("{l}");
                ExitCode::SUCCESS
            }
            Ok(None) => {
                println!("-");
                ExitCode::from(1)
            }
            Err(e) => fail(e),
        },
        "x11-set" => {
            let Some(layout) = args.get(1) else { usage() };
            let variant = args.get(2).map(String::as_str);
            match set_x11_layout(layout, variant, None) {
                Ok(()) => {
                    println!(
                        "x11 layout → {layout}{}",
                        variant.map(|v| format!(" ({v})")).unwrap_or_default()
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        "layouts" => {
            let filter = args.get(1).map(|s| s.to_lowercase());
            match list_x11_layouts() {
                Ok(layouts) => {
                    for (code, desc) in layouts {
                        if let Some(f) = &filter {
                            if !code.contains(f.as_str())
                                && !desc.to_lowercase().contains(f.as_str())
                            {
                                continue;
                            }
                        }
                        println!("{}\t{}", code, desc);
                    }
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        _ => usage(),
    }
}
