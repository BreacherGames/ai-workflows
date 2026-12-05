use aiw::{Cli, Command, add, clean_legacy, doctor, find, install, list, remove, rule, update};
use anyhow::Result;
use clap::Parser;

fn main() -> Result<()> {
    match Cli::parse().command {
        Command::Install(args) => install(args.pack.path.as_deref(), &args.agent, args.copy),
        Command::Update(args) => update(args.pack.path.as_deref(), &args.agent, args.copy),
        Command::Remove(args) => remove(args.pack.path.as_deref(), &args.agent),
        Command::List(args) => list(args.path.as_deref()),
        Command::Rule(args) => rule(args.path.as_deref()),
        Command::Doctor(args) => doctor(args.path.as_deref()),
        Command::CleanLegacy(args) => clean_legacy(args.pack.path.as_deref(), args.yes),
        Command::Add(args) => add(&args.source, args.skill.as_deref()),
        Command::Find(args) => find(args.query.as_deref()),
    }
}
