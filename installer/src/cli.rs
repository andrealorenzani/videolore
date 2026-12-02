// SPDX-License-Identifier: GPL-3.0-only
// Copyright (C) 2026 Andrea Lorenzani

//! The command line: without arguments the window opens; `--install` and `--uninstall` do
//! the same work without it.

use crate::install::{self, Program};
use crate::payload::Payload;
use crate::{System, payload_dir, ui};
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::PathBuf;

/// The version the installer installs (its own).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

pub const USAGE: &str = "usage: videolore-setup [--payload DIR] [--target DIR] \
[--install all|editor,player,screen-spy,lut-generator | --uninstall]\n\
Without --install or --uninstall a window asks what to do. --target is the data folder\n\
(default ~/.local/share).";

/// What the command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Window,
    Install(BTreeSet<Program>),
    Uninstall,
    Help,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Args {
    pub action: Action,
    pub payload: Option<PathBuf>,
    pub target: Option<PathBuf>,
}

/// The programs of a list like `editor,player`, or `all`.
pub fn programs(list: &str) -> Result<BTreeSet<Program>, String> {
    if list == "all" {
        return Ok(Program::ALL.into());
    }
    list.split(',')
        .map(|w| Program::from_word(w).ok_or_else(|| format!("unknown program '{w}'")))
        .collect()
}

pub fn parse(args: Vec<OsString>) -> Result<Args, String> {
    let mut out = Args {
        action: Action::Window,
        payload: None,
        target: None,
    };
    let mut args = args.into_iter();
    while let Some(a) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{a:?} needs a value"));
        match a.to_str() {
            Some("--payload") => out.payload = Some(value()?.into()),
            Some("--target") => out.target = Some(value()?.into()),
            Some("--install") => {
                let list = value()?;
                out.action = Action::Install(programs(&list.to_string_lossy())?);
            }
            Some("--uninstall") => out.action = Action::Uninstall,
            Some("--help" | "-h") => out.action = Action::Help,
            _ => return Err(format!("unknown argument {a:?}\n{USAGE}")),
        }
    }
    Ok(out)
}

/// Does what the arguments ask for; `say` gets the lines for the terminal.
pub fn run(
    args: Vec<OsString>,
    system: &dyn System,
    say: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let args = parse(args)?;
    if args.action == Action::Help {
        say(USAGE);
        return Ok(());
    }
    let data = args
        .target
        .or_else(|| system.data_dir())
        .ok_or("there is no home folder to install into")?;
    let payload = payload_dir(args.payload, system);
    let open = || {
        let dir = payload
            .clone()
            .ok_or("the installer has no files to install")?;
        Payload::open(&dir).map_err(|e| e.to_string())
    };
    match args.action {
        Action::Window => {
            let record = install::read_record(&data).map_err(|e| e.to_string())?;
            let setup = ui::Setup::new(open(), data.clone(), record);
            system.window(setup)?;
            system.refresh(&data);
        }
        Action::Install(chosen) => {
            let done = install::install(&open()?, &chosen, &data, VERSION, &mut |_| {})
                .map_err(|e| e.to_string())?;
            system.refresh(&data);
            let names: Vec<&str> = done.programs.iter().map(|p| p.id()).collect();
            say(&format!("installed: {}", names.join(", ")));
        }
        Action::Uninstall => {
            install::uninstall(&data).map_err(|e| e.to_string())?;
            system.refresh(&data);
            say("videolore was removed; your projects and recordings are untouched");
        }
        Action::Help => {}
    }
    Ok(())
}
