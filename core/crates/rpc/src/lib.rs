use std::{io, sync::OnceLock};

use serde::{Serialize, de::DeserializeOwned};

mod shrimply {
    pub mod project {
        pub mod v4 {
            tonic::include_proto!("shrimply.project.v4");
        }
    }

    pub mod waveform {
        pub const MAX_BINS: usize = 4 * 1024 * 1024;

        tonic::include_proto!("shrimply.waveform");
    }

    pub mod editing {
        pub mod v2 {
            pub const MAX_COMMAND_BYTES: usize = 16 * 1024 * 1024;
            pub const MAX_REPLY_BYTES: usize = u32::MAX as usize;

            tonic::include_proto!("shrimply.editing.v2");
        }
    }
}

#[cfg(feature = "db")]
pub mod db;

pub use shrimply::{editing::v2 as editing, project::v4 as project, waveform};

pub mod project_maintenance {
    tonic::include_proto!("shrimply.project.maintenance.v1");
}

pub fn encode(value: &impl Serialize) -> Result<Vec<u8>, rmp_serde::encode::Error> {
    let mut data = Vec::new();
    value.serialize(
        &mut rmp_serde::Serializer::new(&mut data)
            .with_struct_map()
            .with_human_readable(),
    )?;
    Ok(data)
}

pub fn decode<T: DeserializeOwned>(bytes: &[u8]) -> Result<T, rmp_serde::decode::Error> {
    T::deserialize(&mut rmp_serde::Deserializer::from_read_ref(bytes).with_human_readable())
}

pub fn client_runtime() -> io::Result<&'static tokio::runtime::Runtime> {
    static RUNTIME: OnceLock<io::Result<tokio::runtime::Runtime>> = OnceLock::new();
    RUNTIME
        .get_or_init(|| {
            tokio::runtime::Builder::new_multi_thread()
                .worker_threads(2)
                .thread_name("shrimply-rpc")
                .enable_all()
                .build()
        })
        .as_ref()
        .map_err(|error| io::Error::new(error.kind(), error.to_string()))
}

pub fn block_on<F: std::future::Future>(future: F) -> io::Result<F::Output> {
    Ok(client_runtime()?.block_on(future))
}

pub fn spawn<F>(future: F) -> io::Result<tokio::task::JoinHandle<()>>
where
    F: std::future::Future<Output = ()> + Send + 'static,
{
    Ok(client_runtime()?.spawn(future))
}

pub fn spawn_blocking(work: impl FnOnce() + Send + 'static) {
    if let Ok(runtime) = client_runtime() {
        runtime.spawn_blocking(work);
    } else {
        std::thread::spawn(work);
    }
}

pub fn spawn_blocking_after(delay: std::time::Duration, work: impl FnOnce() + Send + 'static) {
    if let Ok(runtime) = client_runtime() {
        runtime.spawn(async move {
            tokio::time::sleep(delay).await;
            spawn_blocking(work);
        });
    } else {
        std::thread::spawn(move || {
            std::thread::sleep(delay);
            work();
        });
    }
}
