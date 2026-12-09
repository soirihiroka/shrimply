//! Bounded DNS-SD browsing for the Add Server dialog.

use std::{
    collections::{BTreeMap, HashSet},
    net::{IpAddr, SocketAddr},
    time::{Duration, Instant},
};

use mdns_sd::{ServiceDaemon, ServiceEvent};
use shrimply_project_protocol::DNS_SD_SERVICE;

const BROWSE_TIME: Duration = Duration::from_secs(3);
const MAX_RESULTS: usize = 32;

#[derive(serde::Serialize)]
pub struct DiscoveredServer {
    pub label: String,
    pub url: String,
}

pub fn discover() -> Result<Vec<DiscoveredServer>, String> {
    let daemon = ServiceDaemon::new().map_err(|error| error.to_string())?;
    let browsing = daemon.browse(DNS_SD_SERVICE);
    let result = browsing.map(|events| {
        let mut servers = BTreeMap::new();
        let deadline = Instant::now() + BROWSE_TIME;
        while servers.len() < MAX_RESULTS && Instant::now() < deadline {
            match events.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(ServiceEvent::ServiceResolved(service)) if service.get_port() != 0 => {
                    let ip = service
                        .get_addresses()
                        .iter()
                        .map(|ip| ip.to_ip_addr())
                        .filter(|ip| {
                            !ip.is_unspecified()
                                && !ip.is_multicast()
                                && !ip.is_loopback()
                                && !matches!(ip, IpAddr::V6(ip) if ip.is_unicast_link_local())
                        })
                        .min_by_key(|ip| (ip.is_ipv6(), *ip));
                    if let Some(ip) = ip {
                        let url = format!("http://{}", SocketAddr::new(ip, service.get_port()));
                        let name = service
                            .get_property_val_str("name")
                            .filter(|name| {
                                !name.trim().is_empty() && !name.chars().any(char::is_control)
                            })
                            .unwrap_or(service.get_hostname());
                        servers.insert(
                            service.get_fullname().to_owned(),
                            DiscoveredServer {
                                label: format!("{name} ({url})"),
                                url,
                            },
                        );
                    }
                }
                Ok(ServiceEvent::ServiceRemoved(_, name)) => {
                    servers.remove(&name);
                }
                Ok(_) => (),
                Err(_) => break,
            }
        }
        let mut servers: Vec<_> = servers.into_values().collect();
        servers.sort_by(|a, b| a.label.cmp(&b.label));
        let mut urls = HashSet::new();
        servers.retain(|server| urls.insert(server.url.clone()));
        servers
    });
    let _ = daemon.shutdown();
    result.map_err(|error| error.to_string())
}
