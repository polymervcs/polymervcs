use clap::{Parser};

#[derive(Parser, Debug)]
pub enum Commands {
    #[command(arg_required_else_help = true)]
    Upload { path: String }
}