mod history;
mod live;
mod maintenance;
mod media;
mod server;
mod store;

use std::{net::Ipv4Addr, path::Path};

use shrimply_project_protocol::DEFAULT_HTTP_PORT;

#[tokio::main]
async fn main() -> Result<(), String> {
    let arguments = std::env::args_os().skip(1).collect::<Vec<_>>();
    if arguments.len() == 1 && arguments[0] == "--version" {
        println!("shrimply-project-server {}", env!("CARGO_PKG_VERSION"));
        return Ok(());
    }
    if arguments.len() == 1 && arguments[0] == "--build-info" {
        println!(
            "{}\t{}\t{}",
            shrimply_project_protocol::SERVER_PROTOCOL,
            env!("CARGO_PKG_VERSION"),
            std::env::var("SHRIMPLY_BUILD_GIT_HASH").unwrap_or_default(),
        );
        return Ok(());
    }
    let (address, database) = match arguments.as_slice() {
        [database] => ((Ipv4Addr::UNSPECIFIED, DEFAULT_HTTP_PORT).into(), database),
        [address, database] => (
            address
                .to_str()
                .ok_or("listen address must be UTF-8")?
                .parse()
                .map_err(|error| format!("invalid listen address: {error}"))?,
            database,
        ),
        _ => return Err("usage: shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH".into()),
    };
    let username = std::env::var("SHRIMPLY_PROJECT_SERVER_USERNAME")
        .map_err(|_| "set SHRIMPLY_PROJECT_SERVER_USERNAME")?;
    let password = std::env::var("SHRIMPLY_PROJECT_SERVER_PASSWORD")
        .map_err(|_| "set SHRIMPLY_PROJECT_SERVER_PASSWORD")?;
    server::serve(address, Path::new(database), username, password).await
}
