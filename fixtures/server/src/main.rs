use std::process::ExitCode;

use svalbard_fixtures::{COMMITTED_BASE, FixtureServer, fixtures_dir};
use svalbard_schema::Tier;

const USAGE: &str = "usage: svalbard-fixtures build | serve [--port <port>]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let result = match args.as_slice() {
        ["build"] => build(),
        ["serve"] => serve(8765),
        ["serve", "--port", port] => match port.parse() {
            Ok(port) => serve(port),
            Err(_) => Err(format!("invalid port {port:?}")),
        },
        _ => Err(USAGE.to_owned()),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("{message}");
            ExitCode::FAILURE
        }
    }
}

fn build() -> Result<(), String> {
    let fixtures = fixtures_dir();
    let outputs = svalbard_fixtures::build(&fixtures).map_err(|e| e.to_string())?;
    let changed = svalbard_fixtures::diff(&fixtures, &outputs).map_err(|e| e.to_string())?;
    svalbard_fixtures::write(&fixtures, &outputs).map_err(|e| e.to_string())?;
    for path in &changed {
        println!("updated {}", path.display());
    }
    println!("{} files, {} changed", outputs.len(), changed.len());
    Ok(())
}

fn serve(port: u16) -> Result<(), String> {
    let server = FixtureServer::start_on(port).map_err(|e| e.to_string())?;
    println!(
        "serving {} at {}",
        fixtures_dir().display(),
        server.base_url()
    );
    println!("catalogs: {}", server.catalog_url(Tier::Free));
    println!("          {}", server.catalog_url(Tier::Pro));
    if server.base_url() != COMMITTED_BASE {
        println!("file URLs rewritten to this port and catalogs re-signed with the test key");
    }
    println!("press Ctrl-C to stop");
    loop {
        std::thread::park();
    }
}
