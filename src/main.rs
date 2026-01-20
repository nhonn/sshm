mod cli;
mod model;
mod paths;
mod secrets;
mod ssh;
mod storage;
mod tui;

use anyhow::Result;

fn main() -> Result<()> {
    cli::run()
}
