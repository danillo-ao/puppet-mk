//! OS listing of local IPv4 interfaces (getifaddrs / GetAdaptersAddresses via `if-addrs`).

use std::collections::HashMap;

use puppet_application::{AppError, AppResult};
use puppet_domain::NetworkInterface;

/// Up, non-loopback IPv4 interfaces, sorted by name. Discovery is IPv4 broadcast, so IPv6
/// addresses are left out.
pub fn list_interfaces() -> AppResult<Vec<NetworkInterface>> {
    let labels = labels();
    let mut out: Vec<NetworkInterface> = if_addrs::get_if_addrs()
        .map_err(|e| AppError::Network(e.to_string()))?
        .into_iter()
        .filter(|i| !i.is_loopback() && i.is_oper_up())
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) => Some(NetworkInterface {
                label: labels.get(&i.name).cloned().unwrap_or_else(|| i.name.clone()),
                name: i.name,
                ip: v4.ip,
                netmask: v4.netmask,
            }),
            if_addrs::IfAddr::V6(_) => None,
        })
        .collect();
    out.sort_by(|a, b| (&a.name, a.ip).cmp(&(&b.name, b.ip)));
    Ok(out)
}

/// BSD name → localized display name ("en0" → "Wi-Fi").
#[cfg(target_os = "macos")]
fn labels() -> HashMap<String, String> {
    system_configuration::network_configuration::get_interfaces()
        .iter()
        .filter_map(|i| Some((i.bsd_name()?.to_string(), i.display_name()?.to_string())))
        .collect()
}

// Windows names are already the friendly name ("Wi-Fi", "Ethernet"); Linux has only eth0/wlan0.
#[cfg(not(target_os = "macos"))]
fn labels() -> HashMap<String, String> {
    HashMap::new()
}
