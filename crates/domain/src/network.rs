//! Network interfaces and the interface filter (spec 2). Pure subnet math; the OS listing
//! lives in the infrastructure adapter.

use std::net::{IpAddr, Ipv4Addr};

use serde::{Deserialize, Serialize};

use crate::Client;

/// A client as heard on the LAN: what it announced plus the address the packet came from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Peer {
    pub client: Client,
    pub address: IpAddr,
}

/// One IPv4 address of a local interface, as the OS reports it. An interface with two
/// addresses appears twice, with the same `name`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NetworkInterface {
    /// OS identifier, the value stored in `NetworkSettings.interface` (en0, eth0, "Ethernet 2").
    pub name: String,
    /// Human name when the OS has one ("Wi-Fi"), else the same as `name`.
    pub label: String,
    pub ip: Ipv4Addr,
    pub netmask: Ipv4Addr,
}

impl NetworkInterface {
    /// Subnet broadcast address; `None` for /31 and /32 links (VPN tunnels) that have none.
    pub fn broadcast(&self) -> Option<Ipv4Addr> {
        let mask = u32::from(self.netmask);
        (mask.leading_ones() < 31).then(|| Ipv4Addr::from(u32::from(self.ip) | !mask))
    }

    pub fn contains(&self, ip: Ipv4Addr) -> bool {
        let mask = u32::from(self.netmask);
        u32::from(self.ip) & mask == u32::from(ip) & mask
    }
}

/// The interfaces Puppet MK may use: all of them when `filter` is `None`, else only the
/// one with that name (none if it is not connected right now).
pub fn allowed_interfaces<'a>(
    all: &'a [NetworkInterface],
    filter: Option<&'a str>,
) -> impl Iterator<Item = &'a NetworkInterface> {
    all.iter().filter(move |i| filter.is_none_or(|f| i.name == f))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn iface(name: &str, ip: [u8; 4], mask: [u8; 4]) -> NetworkInterface {
        NetworkInterface { name: name.into(), label: name.into(), ip: ip.into(), netmask: mask.into() }
    }

    #[test]
    fn subnet_math() {
        let wifi = iface("en0", [192, 168, 1, 10], [255, 255, 255, 0]);
        assert_eq!(wifi.broadcast(), Some(Ipv4Addr::new(192, 168, 1, 255)));
        assert!(wifi.contains(Ipv4Addr::new(192, 168, 1, 77)));
        assert!(!wifi.contains(Ipv4Addr::new(192, 168, 2, 77)));
        assert_eq!(iface("utun0", [10, 8, 0, 2], [255, 255, 255, 255]).broadcast(), None);
    }

    #[test]
    fn filter_keeps_only_the_named_interface() {
        let all = [iface("en0", [192, 168, 1, 10], [255, 255, 255, 0]), iface("en1", [10, 0, 0, 5], [255, 0, 0, 0])];
        assert_eq!(allowed_interfaces(&all, None).count(), 2);
        assert_eq!(allowed_interfaces(&all, Some("en1")).map(|i| i.name.as_str()).collect::<Vec<_>>(), ["en1"]);
        assert_eq!(allowed_interfaces(&all, Some("eth9")).count(), 0);
    }
}
