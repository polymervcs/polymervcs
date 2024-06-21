mod command;
mod find;

use std::env;

use clap::Parser;
use command::Command;
use common::{db::op::{branch::branch, commit::commit, create::create, findbranches::find_branches, findlocks::find_locks, lock::lock, merge::merge, open::open, refreshpending::refresh_pending, status::status, switch::switch}, vcerror::VCError};
use find::FindCommands;
use native_db::DatabaseBuilder;

fn main() -> Result<(), VCError> {
    let cli = command::Cli::parse();

    return if let Some(command) = cli.command {
        run_command(&command)
    } else {
        Err(VCError::CommitError("No Commands Run!".to_owned()))
    }
}

fn run_command(command: &Command) -> Result<(), VCError> {
    let db_path = env::current_dir()?.join("vc.db");
    let mut builder = DatabaseBuilder::new();
    
    match command {
        Command::Branch { name } => { 
            let db = open(&db_path, &mut builder)?;
            branch(&db, &name)
        },
        Command::Commit { message } => { 
            let db = open(&db_path, &mut builder)?;
            commit(&db, &message)
        },
        Command::Create { path } => create(path, &env::current_dir().unwrap()),
        Command::Find(find) => { match find.command {
            FindCommands::Branches => { 
                let db = open(&db_path, &mut builder)?;

                for branch_name in find_branches(&db)? {
                    println!("\t{}", branch_name);
                }
                Ok(())
            },
            FindCommands::Commits => { 
                let db = open(&db_path, &mut builder)?;
                for file_path in find_locks(&db)? {
                    println!("\t{}", file_path);
                }
                Ok(())
            },
        }},
        Command::Lock { file_name } => { 
            let db = open(&db_path, &mut builder)?;
            lock(&db, &file_name)
        },
        Command::Merge { branch_name } => { 
            let db = open(&db_path, &mut builder)?;
            merge(&db, &branch_name)
        },
        Command::RefreshPending => { 
            let db = open(&db_path, &mut builder)?;
            refresh_pending(&db)
        },
        Command::Status => { 
            let db = open(&db_path, &mut builder)?;
            status(&db)
        },
        Command::Switch { branch_name } => { 
            let db = open(&db_path, &mut builder)?;
            switch(&db, &branch_name)
        },
    }
}
