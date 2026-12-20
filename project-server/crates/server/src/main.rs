#![recursion_limit = "256"]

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
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let (address, database) = match args.as_slice() {
        [flag] if flag == "--version" => {
            println!("shrimply-project-server {}", env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        [flag] if flag == "--build-info" => {
            println!(
                "{}\t{}\t{}",
                shrimply_project_protocol::SERVER_PROTOCOL,
                env!("CARGO_PKG_VERSION"),
                std::env::var("SHRIMPLY_BUILD_GIT_HASH").unwrap_or_default(),
            );
            return Ok(());
        }
        [database] => ((Ipv4Addr::UNSPECIFIED, DEFAULT_HTTP_PORT).into(), database),
        [address, database] => (
            address
                .to_str()
                .ok_or("listen address must be UTF-8")?
                .parse()
                .map_err(|e| format!("invalid listen address: {e}"))?,
            database,
        ),
        _ => return Err("usage: shrimply-project-server [LISTEN_ADDRESS] DATABASE_PATH".into()),
    };
    let req = |k| std::env::var(k).map_err(|_| format!("set {k}"));
    let (user, pass) = (
        req("SHRIMPLY_PROJECT_SERVER_USERNAME")?,
        req("SHRIMPLY_PROJECT_SERVER_PASSWORD")?,
    );
    server::serve(address, Path::new(database), user, pass).await
}
