//! Repository tasks, run as `cargo xtask <command>`.

use std::ffi::OsString;
use std::process::ExitCode;

use capsella_xtask::{borrowed, licenses, links, rules, scenarios, upstream};

/// One `cargo xtask` command.
struct Command {
    name: &'static str,
    run: fn(Vec<OsString>) -> ExitCode,
}

/// Every command there is. A new command is one more entry here.
const COMMANDS: &[Command] = &[
    Command {
        name: "borrowed",
        run: borrowed::run,
    },
    Command {
        name: "licenses",
        run: licenses::run,
    },
    Command {
        name: "rules",
        run: rules::run,
    },
    Command {
        name: "scenarios",
        run: scenarios::run,
    },
    Command {
        name: "links",
        run: links::run,
    },
    Command {
        name: "upstream",
        run: upstream::run,
    },
];

fn main() -> ExitCode {
    let mut args = std::env::args_os().skip(1);
    let Some(name) = args.next() else {
        eprint!("{}", usage(COMMANDS));
        return ExitCode::from(2);
    };
    match COMMANDS.iter().find(|command| name == command.name) {
        Some(command) => (command.run)(args.collect()),
        None => {
            eprint!("unknown command: {}\n{}", name.display(), usage(COMMANDS));
            ExitCode::from(2)
        }
    }
}

/// How to call xtask, with the list of commands.
fn usage(commands: &[Command]) -> String {
    let mut text = String::from("usage: cargo xtask <command>\ncommands:\n");
    for command in commands {
        text.push_str(&format!("  {}\n", command.name));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_lists_every_command() {
        fn run(_: Vec<OsString>) -> ExitCode {
            ExitCode::SUCCESS
        }
        let sample = [
            Command { name: "first", run },
            Command {
                name: "second",
                run,
            },
        ];
        assert!(usage(&sample).ends_with("commands:\n  first\n  second\n"));
    }
}
