mod app;
mod diff;
mod git;
mod highlight;
mod keys;
mod ui;

use anyhow::Result;
use clap::Parser;
use crossterm::event::{DisableMouseCapture, EnableMouseCapture};
use crossterm::execute;
use std::io::stdout;

use crate::app::App;

#[derive(Parser)]
#[command(
    name = "ilgi",
    version,
    about = "Read git diffs in a vim-style terminal UI"
)]
struct Cli {}

fn main() -> Result<()> {
    let _cli = Cli::parse();
    let diff = git::run_git_diff(&[])?;
    let files = diff::parse_unified_diff(&diff);
    let mut app = App::new(files);

    let mut terminal = ratatui::init();
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            let _ = execute!(stdout(), DisableMouseCapture);
            ratatui::restore();
        }
    }
    let _restore = Restore;
    execute!(stdout(), EnableMouseCapture)?;
    app.run(&mut terminal)
}
