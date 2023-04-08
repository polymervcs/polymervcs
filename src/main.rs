mod commands;
mod database;
mod systray;

use std::{path::Path, fs};

use clap::{Command, Subcommand, FromArgMatches};
use commands::Commands;

fn main() {
    let cli = Commands::augment_subcommands(Command::new("Version Control"));
    if let Ok(args) = Commands::from_arg_matches(&cli.get_matches()) {
        match args {
            Commands::New { name } => println!("Name: {name}"),
        }
    }

    let db = database::init();

    //let systray = systray::new();

    let path = Path::new("SekienAkashita.jpg");

    db.upload(&path);
    fs::write(Path::new("out.jpg"), db.download(&path)).unwrap();

    // let mut quit = false;
    // while !quit {
    //     match systray.rx.recv() {
    //         Ok(systray::Message::Quit) => quit = true,
    //         _ => {}
    //     }
    // }
}
