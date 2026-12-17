// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
`ni-sound-analysis`: NI Sound Analysis without its window -- the buses, live
readings, a measurement and its report on the command line, and the same as
an MCP server for an AI assistant (docs/adr/0010).

  - `cli`       the arguments, declared
  - `commands`  buses, targets, watch, analyse
  - `mcp`       the Model Context Protocol server
  - `session`   one engine and what it has delivered
  - `report`    what a measurement found, and the exit code
  - `resolve`   labels to slots, names to targets
  - `spectrum`  a channel's spectrum in third octaves
  - `words`     the numbers and words, the app's own
*/

mod cli;
mod commands;
mod mcp;
mod report;
mod resolve;
mod session;
mod spectrum;
mod words;

use std::io::IsTerminal;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};

use clap::Parser;

use crate::cli::{Cli, Command};

/// Raised by Ctrl-C: a watch or an analysis ends, with its summary.
static STOP: AtomicBool = AtomicBool::new(false);

fn main() -> ExitCode {
    let cli = Cli::parse();
    match run(cli.command) {
        Ok(code) => ExitCode::from(code),
        Err(e) => {
            eprintln!("ni-sound-analysis: {e}");
            ExitCode::from(report::EXIT_USAGE)
        }
    }
}

fn run(command: Command) -> Result<u8, String> {
    let mut out = std::io::stdout().lock();
    match command {
        Command::Buses { json } => {
            let _ = commands::print_buses(&commands::buses(), json, &mut out);
            Ok(report::EXIT_CLEAN)
        }
        Command::Targets { json } => {
            let _ = commands::print_targets(json, &mut out);
            Ok(report::EXIT_CLEAN)
        }
        Command::Watch(w) => {
            on_ctrl_c()?;
            let tty = std::io::stdout().is_terminal();
            commands::watch(&w, &STOP, tty, &mut out)
        }
        Command::Analyse(a) => {
            on_ctrl_c()?;
            let err_tty = std::io::stderr().is_terminal();
            commands::analyse(&a, &STOP, &mut out, &mut std::io::stderr(), err_tty)
        }
        Command::Mcp => {
            drop(out);
            mcp::serve().map(|()| report::EXIT_CLEAN)
        }
    }
}

fn on_ctrl_c() -> Result<(), String> {
    ctrlc::set_handler(|| STOP.store(true, Ordering::Relaxed))
        .map_err(|e| format!("could not handle Ctrl-C: {e}"))
}
