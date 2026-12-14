use std::path::Path;

use shrimply_rpc::project_maintenance::{Action, Plan};
use tonic::Status;

#[cfg(unix)]
pub async fn exchange(socket: &Path, command: &str) -> Result<String, Status> {
    use tokio::{
        io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader},
        net::UnixStream,
    };

    tokio::time::timeout(std::time::Duration::from_secs(3), async {
        let mut stream = UnixStream::connect(socket).await?;
        stream.write_all(command.as_bytes()).await?;
        stream.shutdown().await?;
        let mut reply = String::new();
        BufReader::new(stream)
            .take(512)
            .read_line(&mut reply)
            .await?;
        Ok::<_, std::io::Error>(reply.trim_end().to_owned())
    })
    .await
    .map_err(|_| Status::unavailable("The deployment manager did not respond"))?
    .map_err(|_| Status::unavailable("The deployment manager is unavailable"))
}

#[cfg(not(unix))]
pub async fn exchange(_socket: &Path, _command: &str) -> Result<String, Status> {
    Err(Status::unimplemented("Remote maintenance is unavailable"))
}

pub fn validate(plan: &Plan) -> Result<&'static str, Status> {
    let action = match plan.action() {
        Action::Restart => "restart",
        Action::Upgrade => "upgrade",
        Action::Unspecified => return Err(Status::invalid_argument("Unknown maintenance action")),
    };
    if plan.protocol == 0
        || !(1..=40).contains(&plan.version.len())
        || !plan
            .version
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b".-+".contains(&b))
        || plan.revision.len() != 40
        || !plan.revision.bytes().all(|b| b.is_ascii_hexdigit())
    {
        return Err(Status::invalid_argument("Invalid project server build"));
    }
    Ok(action)
}

pub async fn available(socket: &Path) -> Result<Plan, Status> {
    let reply = exchange(socket, "available\n").await?;
    let fields: Vec<_> = reply.split('\t').collect();
    let [action, protocol, version, revision] = fields.as_slice() else {
        return Err(Status::not_found("No project server build has been staged"));
    };
    let plan = Plan {
        action: match *action {
            "restart" => Action::Restart,
            "upgrade" => Action::Upgrade,
            _ => Action::Unspecified,
        }
        .into(),
        protocol: protocol.parse().unwrap_or_default(),
        version: (*version).into(),
        revision: (*revision).into(),
        running_revision: String::new(),
    };
    validate(&plan)?;
    Ok(plan)
}
