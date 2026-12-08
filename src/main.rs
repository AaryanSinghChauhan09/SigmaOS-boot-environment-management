#![forbid(unsafe_code)]
// SPDX-License-Identifier: GPL-3.0-or-later
//! sigmaos-boot-env — kernel cmdline and boot environment tool.

use boot_environment_management as lib;
use std::process::ExitCode;

fn usage() -> ! {
    eprintln!("usage: sigmaos-boot-env <cmd> [args]");
    eprintln!("  cmdline              show parsed /proc/cmdline");
    eprintln!("  classes              group params by class");
    eprintln!("  get <key>            value of one param");
    eprintln!("  env                  boot environment snapshot");
    eprintln!("  file <path>          parse a cmdline-format file");
    std::process::exit(2);
}

fn class_name(c: lib::ParamClass) -> &'static str {
    match c {
        lib::ParamClass::BootCritical => "boot-critical",
        lib::ParamClass::Mount => "mount",
        lib::ParamClass::Console => "console",
        lib::ParamClass::Security => "security",
        lib::ParamClass::Debug => "debug",
        lib::ParamClass::Systemd => "systemd",
        lib::ParamClass::Hardware => "hardware",
        lib::ParamClass::Module => "module",
        lib::ParamClass::Other => "other",
    }
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        usage();
    }
    match args[1].as_str() {
        "cmdline" => {
            for p in lib::current_cmdline() {
                match &p.value {
                    Some(v) => println!("{}={}", p.key, v),
                    None => println!("{}", p.key),
                }
            }
            ExitCode::SUCCESS
        }
        "classes" => {
            let params = lib::current_cmdline();
            let g = lib::group_by_class(&params);
            for (class, items) in &g {
                println!("[{}]", class_name(*class));
                for p in items {
                    match &p.value {
                        Some(v) => println!("  {}={}", p.key, v),
                        None => println!("  {}", p.key),
                    }
                }
            }
            ExitCode::SUCCESS
        }
        "get" if args.len() == 3 => {
            let params = lib::current_cmdline();
            match lib::get(&params, &args[2]) {
                Some(v) => {
                    println!("{v}");
                    ExitCode::SUCCESS
                }
                None => ExitCode::FAILURE,
            }
        }
        "env" => {
            let e = lib::snapshot();
            println!("kernel: {}", e.kernel_release);
            println!("boot_id: {}", e.boot_id);
            println!("efi: {}", e.efi);
            println!("secure_boot: {:?}", e.secure_boot);
            println!("cmdline params: {}", e.cmdline.len());
            println!("root: {}", lib::root_device(&e.cmdline).unwrap_or("?"));
            println!("readonly: {}", lib::boot_readonly(&e.cmdline));
            ExitCode::SUCCESS
        }
        "file" if args.len() == 3 => match std::fs::read_to_string(&args[2]) {
            Ok(text) => {
                for p in lib::parse_cmdline(&text) {
                    match &p.value {
                        Some(v) => println!("{}={}", p.key, v),
                        None => println!("{}", p.key),
                    }
                }
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("error: {e}");
                ExitCode::FAILURE
            }
        },
        _ => usage(),
    }
}
