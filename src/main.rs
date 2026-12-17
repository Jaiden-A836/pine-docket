//! Starts the window of Pine Docket, or runs one command for people who prefer the terminal.

use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use pine_docket::app::App;
use pine_docket::gui::{open_browser, Server};
use pine_docket::{
    describe, query, smoke, Store, StoreError, DATA_FILE, DEFAULT_PRIORITY, DEFAULT_TAG,
    LIST_LIMIT, MAX_PRIORITY, NOUN, PRIORITY_LABEL, QUERY_HELP,
};

const ACCENT: &str = "\x1b[38;2;51;248;233m";
const RESET: &str = "\x1b[0m";

enum Command {
    Add {
        title: String,
        tag: Option<String>,
        priority: Option<u32>,
    },
    List {
        all: bool,
    },
    Query(String),
    Remove(u32),
    Smoke,
    Window {
        port: u16,
        open: bool,
    },
    Help,
    Version,
}

struct Cli {
    data: Option<PathBuf>,
    command: Command,
}

fn help() -> String {
    format!(
        "Pine Docket - keep a list of {NOUN}s

USAGE:
    pine-docket [--data <FILE>] [--port <N>] [--no-open]
    pine-docket [--data <FILE>] <COMMAND>

Without a command the window opens in your browser. Press Ctrl+C here to quit.

COMMANDS:
    add <TITLE> [--tag <TAG>] [--priority <N>]
                    Add a {NOUN} (default tag: {DEFAULT_TAG}, {PRIORITY_LABEL}: {DEFAULT_PRIORITY}, at most {MAX_PRIORITY})
    list [--all]    Show the first {LIST_LIMIT} {NOUN}s, or all of them
    query <ARG>     {QUERY_HELP}
    remove <ID>     Delete the {NOUN} with that number
    --smoke         Run a self check in a temporary folder
    --port <N>      Port for the window (default: any free port)
    --no-open       Do not open the browser; only print the address
    --help          Show this help
    --version       Show the version

The list is kept in ./data/{DATA_FILE} unless --data or PINE_DOCKET_DATA is set."
    )
}

fn parse_args<I: Iterator<Item = String>>(mut args: I) -> Result<Cli, String> {
    let (mut data, mut port, mut open) = (None, 0u16, true);
    let mut rest: Vec<String> = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--data" => {
                data = Some(PathBuf::from(
                    args.next().ok_or("--data needs a file path")?,
                ))
            }
            "--port" => {
                let value = args.next().ok_or("--port needs a number")?;
                port = value
                    .parse()
                    .map_err(|_| format!("'{value}' is not a valid port"))?;
            }
            "--no-open" => open = false,
            _ => rest.push(arg),
        }
    }
    let mut rest = rest.into_iter();
    let command = match rest.next().as_deref() {
        Some("--help" | "-h" | "help") => Command::Help,
        Some("--version" | "-V") => Command::Version,
        Some("--smoke") => Command::Smoke,
        Some("add") => parse_add(rest)?,
        Some("list") => Command::List {
            all: rest.next().as_deref() == Some("--all"),
        },
        Some("query") => Command::Query(rest.next().unwrap_or_default()),
        Some("remove") => {
            let id = rest.next().ok_or("remove needs a number")?;
            Command::Remove(
                id.parse()
                    .map_err(|_| format!("'{id}' is not a valid number"))?,
            )
        }
        Some(other) => return Err(format!("unknown command '{other}'")),
        None => Command::Window { port, open },
    };
    Ok(Cli { data, command })
}

fn parse_add<I: Iterator<Item = String>>(mut args: I) -> Result<Command, String> {
    let (mut words, mut tag, mut priority) = (Vec::new(), None, None);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--tag" => tag = Some(args.next().ok_or("--tag needs a value")?),
            "--priority" => {
                let value = args.next().ok_or("--priority needs a number")?;
                priority = Some(
                    value
                        .parse()
                        .map_err(|_| format!("'{value}' is not a valid number"))?,
                );
            }
            _ => words.push(arg),
        }
    }
    if words.is_empty() {
        return Err("add needs a title".into());
    }
    Ok(Command::Add {
        title: words.join(" "),
        tag,
        priority,
    })
}

fn data_path(explicit: Option<PathBuf>) -> PathBuf {
    explicit
        .or_else(|| std::env::var_os("PINE_DOCKET_DATA").map(PathBuf::from))
        .unwrap_or_else(|| PathBuf::from("data").join(DATA_FILE))
}

fn run(cli: Cli) -> Result<(), StoreError> {
    match cli.command {
        Command::Help => println!("{}", help()),
        Command::Version => println!("pine-docket {}", env!("CARGO_PKG_VERSION")),
        Command::Window { port, open } => {
            let server = Server::bind(port)?;
            let url = server.url();
            println!(
                "Pine Docket is running. Open this address if the browser does not start:\n{url}"
            );
            if open && !open_browser(&url) {
                println!("The browser could not be started automatically.");
            }
            let mut app = App::new(data_path(cli.data));
            server.serve(None, move |request| app.handle(request))?;
        }
        Command::Smoke => {
            let dir =
                std::env::temp_dir().join(format!("pine-docket-smoke-{}", std::process::id()));
            let outcome = smoke(&dir);
            fs::remove_dir_all(&dir).ok();
            println!(
                "{{\"project\":\"pine-docket\",\"status\":\"ok\",\"detail\":\"{}\"}}",
                outcome?
            );
        }
        Command::Add {
            title,
            tag,
            priority,
        } => {
            let mut store = Store::open(&data_path(cli.data))?;
            let line = describe(store.add(&title, tag.as_deref(), priority)?);
            store.save()?;
            println!("added {line}");
        }
        Command::List { all } => {
            let store = Store::open(&data_path(cli.data))?;
            let shown = if all { store.items().len() } else { LIST_LIMIT };
            println!("{ACCENT}{} {NOUN}(s){RESET}", store.items().len());
            for item in store.items().iter().take(shown) {
                println!("{}", describe(item));
            }
        }
        Command::Query(arg) => {
            let store = Store::open(&data_path(cli.data))?;
            let hits = query(store.items(), &arg);
            println!("{ACCENT}{} match(es){RESET}", hits.len());
            for item in hits {
                println!("{}", describe(item));
            }
        }
        Command::Remove(id) => {
            let mut store = Store::open(&data_path(cli.data))?;
            if !store.remove(id) {
                return Err(StoreError::Invalid(format!("no {NOUN} with number {id}")));
            }
            store.save()?;
            println!("removed {NOUN} {id}");
        }
    }
    Ok(())
}

fn main() -> ExitCode {
    let cli = match parse_args(std::env::args().skip(1)) {
        Ok(cli) => cli,
        Err(message) => {
            eprintln!("error: {message}\n\n{}", help());
            return ExitCode::from(2);
        }
    };
    match run(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Result<Cli, String> {
        parse_args(args.iter().map(|s| (*s).to_owned()))
    }

    #[test]
    fn parses_add_with_options() {
        let cli =
            parse(&["add", "buy", "milk", "--tag", "home", "--priority", "2"]).expect("parses");
        match cli.command {
            Command::Add {
                title,
                tag,
                priority,
            } => {
                assert_eq!(title, "buy milk");
                assert_eq!(tag.as_deref(), Some("home"));
                assert_eq!(priority, Some(2));
            }
            _ => panic!("expected add"),
        }
    }

    #[test]
    fn no_command_opens_the_window() {
        let cli = parse(&["--port", "9000", "--no-open"]).expect("parses");
        assert!(matches!(
            cli.command,
            Command::Window {
                port: 9000,
                open: false
            }
        ));
        assert!(matches!(
            parse(&[]).expect("parses").command,
            Command::Window { open: true, .. }
        ));
    }

    #[test]
    fn data_flag_can_come_first() {
        let cli = parse(&["--data", "x.db", "list"]).expect("parses");
        assert_eq!(cli.data, Some(PathBuf::from("x.db")));
        assert!(matches!(cli.command, Command::List { all: false }));
    }

    #[test]
    fn rejects_bad_input() {
        assert!(parse(&["add"]).is_err());
        assert!(parse(&["--port", "x"]).is_err());
        assert!(parse(&["remove", "x"]).is_err());
        assert!(parse(&["frobnicate"]).is_err());
        assert!(parse(&["--data"]).is_err());
    }
}
