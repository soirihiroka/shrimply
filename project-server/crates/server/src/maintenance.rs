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

pub fn action_name(plan: &Plan) -> Result<&'static str, Status> {
    match plan.action() {
        Action::Restart => Ok("restart"),
        Action::Upgrade => Ok("upgrade"),
        Action::Unspecified => Err(Status::invalid_argument("Unknown maintenance action")),
    }
}

pub fn validate(plan: &Plan) -> Result<(), Status> {
    action_name(plan)?;
    if plan.protocol == 0
        || plan.version.is_empty()
        || plan.version.len() > 40
        || !plan
            .version
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || b".-+".contains(&byte))
        || plan.revision.len() != 40
        || !plan.revision.bytes().all(|byte| byte.is_ascii_hexdigit())
    {
        return Err(Status::invalid_argument("Invalid project server build"));
    }
    Ok(())
}

pub async fn available(socket: &Path) -> Result<Plan, Status> {
    let reply = exchange(socket, "available\n").await?;
    let fields: Vec<_> = reply.split('\t').collect();
    let [action, protocol, version, revision] = fields.as_slice() else {
        return Err(Status::not_found("No project server build has been staged"));
    };
    let action = match *action {
        "restart" => Action::Restart,
        "upgrade" => Action::Upgrade,
        _ => Action::Unspecified,
    };
    let plan = Plan {
        action: action.into(),
        protocol: protocol.parse().unwrap_or_default(),
        version: (*version).into(),
        revision: (*revision).into(),
        running_revision: String::new(),
    };
    validate(&plan)?;
    Ok(plan)
}
