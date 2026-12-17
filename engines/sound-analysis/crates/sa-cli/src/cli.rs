// SPDX-License-Identifier: GPL-3.0-or-later
// Copyright (C) 2026 Torben Gräber

/*!
The command line, declared: clap derives the parser, the help and the
errors from these types.
*/

use std::sync::OnceLock;

use clap::{Args, Parser, Subcommand};

/// The version clap prints: the house's spelling.
fn version() -> &'static str {
    static V: OnceLock<String> = OnceLock::new();
    V.get_or_init(crate::report::house_version)
}

/// NI Sound Analysis on the command line: list the NI Listen-In buses, watch
/// them live, measure them for a while and report every problem -- or serve
/// all of it to an AI assistant over the Model Context Protocol.
#[derive(Debug, Parser)]
#[command(name = "ni-sound-analysis", version = version(), about, long_about = None)]
#[command(
    after_help = "Exit codes: 0 measured and clean (nothing of warning severity or worse); \
1 a warning or critical problem was found (analyse); 2 a usage error, or a bus that does not exist."
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Debug, Subcommand)]
pub enum Command {
    /// Every bus that exists: its slot, whether audio is arriving, its rate
    /// and its label.
    Buses {
        /// One JSON document instead of a table.
        #[arg(long)]
        json: bool,
    },
    /// The loudness targets a channel can be judged against.
    Targets {
        /// One JSON document instead of a table.
        #[arg(long)]
        json: bool,
    },
    /// Live readings of buses, and problems as they open and close. Ctrl-C
    /// ends it with a summary.
    Watch(Watch),
    /// Measure buses for a number of seconds, then report. Exits 1 if any
    /// problem of warning severity or worse was found.
    #[command(visible_alias = "analyze")]
    Analyse(Analyse),
    /// Serve the Model Context Protocol on stdin and stdout, for an AI
    /// assistant (e.g. `claude mcp add ni-sound-analysis -- ni-sound-analysis mcp`).
    Mcp,
}

/// What every measurement takes.
#[derive(Debug, Args)]
pub struct Measure {
    /// The buses: slot numbers (1-16) or Listen-In labels (case does not
    /// matter; a unique beginning is enough).
    #[arg(required = true, value_name = "BUS")]
    pub buses: Vec<String>,
    /// The loudness target, by name or by its number in `targets`
    /// [default: EBU R128].
    #[arg(long, value_name = "NAME|INDEX")]
    pub target: Option<String>,
    /// The true peak above which an over is reported, dBTP (-3.0 to -0.1).
    #[arg(long, value_name = "DBTP", allow_negative_numbers = true, default_value_t = -1.0)]
    pub ceiling: f64,
}

#[derive(Debug, Args)]
pub struct Watch {
    #[command(flatten)]
    pub measure: Measure,
    /// Stop after this many seconds of audio (default: until Ctrl-C).
    #[arg(long, value_name = "N", value_parser = seconds)]
    pub seconds: Option<f64>,
    /// Seconds between readings.
    #[arg(long, value_name = "S", default_value_t = 0.5, value_parser = interval)]
    pub interval: f64,
    /// Only the summary at the end, as one JSON document.
    #[arg(long, conflicts_with = "ndjson")]
    pub json: bool,
    /// One JSON object per line: readings, problems, and the summary last.
    #[arg(long)]
    pub ndjson: bool,
}

#[derive(Debug, Args)]
pub struct Analyse {
    #[command(flatten)]
    pub measure: Measure,
    /// How many seconds of audio to measure.
    #[arg(long, value_name = "N", required = true, value_parser = seconds)]
    pub seconds: f64,
    /// The report as one JSON document.
    #[arg(long)]
    pub json: bool,
    /// Progress on stderr, one JSON object per line ({"analysed_s", "seconds"}).
    #[arg(long)]
    pub progress: bool,
}

/// The longest measurement the command line takes, s.
pub const MAX_SECONDS: f64 = 3600.0;

fn seconds(s: &str) -> Result<f64, String> {
    let v: f64 = s.parse().map_err(|_| format!("\"{s}\" is not a number"))?;
    if v.is_finite() && v > 0.0 && v <= MAX_SECONDS {
        Ok(v)
    } else {
        Err(format!("must be more than 0 and at most {MAX_SECONDS}"))
    }
}

fn interval(s: &str) -> Result<f64, String> {
    let v: f64 = s.parse().map_err(|_| format!("\"{s}\" is not a number"))?;
    if v.is_finite() && (0.1..=10.0).contains(&v) {
        Ok(v)
    } else {
        Err("must be from 0.1 to 10".into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::CommandFactory;

    fn parse(args: &[&str]) -> Result<Cli, clap::Error> {
        Cli::try_parse_from(std::iter::once("ni-sound-analysis").chain(args.iter().copied()))
    }

    #[test]
    fn the_parser_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn analyse_takes_buses_seconds_and_settings() {
        let Command::Analyse(a) = parse(&[
            "analyse",
            "Drums",
            "3",
            "--seconds",
            "2",
            "--json",
            "--target",
            "spotify",
            "--ceiling",
            "-2",
        ])
        .unwrap()
        .command
        else {
            panic!()
        };
        assert_eq!(a.measure.buses, vec!["Drums", "3"]);
        assert_eq!(a.seconds, 2.0);
        assert!(a.json && !a.progress);
        assert_eq!(a.measure.target.as_deref(), Some("spotify"));
        assert_eq!(a.measure.ceiling, -2.0);
        assert!(matches!(
            parse(&["analyze", "1", "--seconds", "1"]).unwrap().command,
            Command::Analyse(_)
        ));
    }

    #[test]
    fn usage_errors_are_refused() {
        assert!(parse(&["analyse", "1"]).is_err(), "--seconds is required");
        assert!(
            parse(&["analyse", "--seconds", "1"]).is_err(),
            "a bus is required"
        );
        assert!(parse(&["analyse", "1", "--seconds", "0"]).is_err());
        assert!(parse(&["analyse", "1", "--seconds", "x"]).is_err());
        assert!(parse(&["analyse", "1", "--seconds", "4000"]).is_err());
        assert!(parse(&["watch", "1", "--json", "--ndjson"]).is_err());
        assert!(parse(&["watch", "1", "--interval", "0.01"]).is_err());
        assert!(parse(&["watch", "1", "--interval", "y"]).is_err());
        assert!(parse(&["frobnicate"]).is_err());
        assert!(parse(&[]).is_err());
    }

    #[test]
    fn watch_defaults_and_the_rest() {
        let Command::Watch(w) = parse(&["watch", "Bass"]).unwrap().command else {
            panic!()
        };
        assert_eq!(
            (w.seconds, w.interval, w.json, w.ndjson),
            (None, 0.5, false, false)
        );
        assert_eq!(w.measure.ceiling, -1.0);
        assert!(w.measure.target.is_none());
        assert!(matches!(
            parse(&["buses", "--json"]).unwrap().command,
            Command::Buses { json: true }
        ));
        assert!(matches!(
            parse(&["targets"]).unwrap().command,
            Command::Targets { json: false }
        ));
        assert!(matches!(parse(&["mcp"]).unwrap().command, Command::Mcp));
        let v = parse(&["--version"]).unwrap_err();
        assert_eq!(v.kind(), clap::error::ErrorKind::DisplayVersion);
        assert!(v.to_string().contains(&crate::report::house_version()));
    }
}
