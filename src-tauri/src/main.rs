// Hide the console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(name = "scout", version, about = "Scout: an AI-assisted research and news monitor for any topic")]
struct Cli {
    /// Start hidden in the system tray.
    #[arg(long)]
    minimized: bool,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Scan now without the GUI and print progress.
    Scan {
        /// Only this topic id (default: every enabled topic).
        #[arg(long)]
        topic: Option<i64>,
    },
    /// List topics.
    Topics,
    /// Write everything Scout keeps (without API keys) to one zip file.
    Backup {
        /// Where to write it, e.g. scout-backup.zip.
        file: std::path::PathBuf,
        /// Leave the downloaded documents out.
        #[arg(long)]
        no_documents: bool,
    },
}

/// With the "windows" subsystem there is no console; attach to the parent's so CLI output shows.
#[cfg(windows)]
fn attach_console() {
    use windows_sys::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
    // SAFETY: plain Win32 call without pointers; failure (no parent console) is harmless.
    unsafe {
        AttachConsole(ATTACH_PARENT_PROCESS);
    }
}

#[cfg(not(windows))]
fn attach_console() {}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let gui_only = args.iter().skip(1).all(|a| a == "--minimized");
    if !gui_only {
        attach_console();
    }

    let cli = match Cli::try_parse_from(&args) {
        Ok(cli) => cli,
        Err(e) => {
            use clap::error::ErrorKind;
            let is_cli_request = matches!(e.kind(), ErrorKind::DisplayHelp | ErrorKind::DisplayVersion)
                || args.get(1).is_some_and(|a| a == "scan" || a == "topics" || a == "backup");
            if is_cli_request {
                e.exit();
            }
            // Unknown arguments from the OS or a launcher: just start the app.
            Cli { minimized: args.iter().any(|a| a == "--minimized"), command: None }
        }
    };

    let code = match cli.command {
        None => {
            scout_lib::run(cli.minimized);
            0
        }
        Some(Command::Scan { topic }) => scout_lib::cli_scan(topic),
        Some(Command::Topics) => scout_lib::cli_topics(),
        Some(Command::Backup { file, no_documents }) => scout_lib::cli_backup(file, !no_documents),
    };
    std::process::exit(code);
}
