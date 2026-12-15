mod config;
mod helper;
mod logging;
mod state;
mod ui;

use std::path::PathBuf;

use clap::{Parser, Subcommand};
use gtk4::{
    Application,
    prelude::{ApplicationExt, ApplicationExtManual, GtkApplicationExt},
};

use crate::{
    config::{
        Config,
        io::{load_config, write_config},
    },
    state::StateLocation,
    ui::{build_ui, focus_window},
};

#[derive(Parser)]
#[command(
    name = "dragevac",
    about = "Quickly drag and drop across multiple windows without having to hold your left mouse button down!"
)]
struct Args {
    /// Enable verbose output
    #[arg(short, long)]
    verbose: bool,

    /// Path to config file
    #[arg(short, long)]
    config: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand, Clone)]
enum Command {
    /// Writes default config. If config already exists, this will fill out missing fields, delete
    /// invalid fields, and write the result back.
    Config,
    /// Pre-fill the list with the items of the directory
    Dir {
        /// Directory to display
        directory: PathBuf,
        /// Do not accept drops into the directory
        #[arg(long)]
        readonly: bool,
    },
    /// Start with an empty list, or load and update a state file
    Free {
        /// File to load and update when the list changes
        /// If there is no state file, assume it will be ephemeral
        #[arg(long)]
        state: Option<PathBuf>,
        /// Do not update states
        #[arg(long)]
        readonly: bool,
    },
}

impl Default for Command {
    #[cfg(debug_assertions)]
    fn default() -> Self {
        Command::Dir {
            directory: PathBuf::from("/home/main/Downloads/"),
            readonly: false,
        }
    }

    #[cfg(not(debug_assertions))]
    fn default() -> Self {
        Command::Free {
            state: std::env::var_os("XDG_STATE_HOME")
                .map(|dir| PathBuf::from(dir).join("dragevac/state")),
            readonly: false,
        }
    }
}

fn main() {
    let args = Args::parse();
    logging::set_verbose(args.verbose);
    let config_path = args.config;

    match args.command.unwrap_or_default() {
        Command::Config => {
            write_config(config_path.as_deref(), Config::default());
        }
        command => {
            let config = load_config(config_path.as_deref());
            let (location, readonly) = match command {
                Command::Dir {
                    directory,
                    readonly,
                } => (StateLocation::Directory(directory), readonly),
                Command::Free { state, readonly } => (StateLocation::Free(state), readonly),
                Command::Config => unreachable!(),
            };
            let app = Application::builder()
                .application_id("ch.skew.dragevac")
                .build();

            app.connect_activate(move |app| {
                if let Some(window) = app.active_window() {
                    debug!("Instance already running.");
                    focus_window(&window);
                } else {
                    build_ui(app, &config, location.clone(), readonly);
                }
            });

            app.run_with_args::<String>(&[]);
        }
    }
}
