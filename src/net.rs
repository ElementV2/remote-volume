// The PC's IPv4 addresses, one per network adapter, to show the address Companion should use.
// Remote Volume listens on all of them; the list only helps pick the one on the show network
// (e.g. the control network rather than Dante).
//
// Read from the network adapters rather than from the route to the Internet, so it also works on
// an isolated show network with no gateway. Best first: adapters that are up, with a gateway,
// physical (Ethernet, Wi-Fi) rather than virtual (Hyper-V, WSL, Docker, VPN...), then the rest.

use windows::Win32::NetworkManagement::IpHelper::{
	GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
	GetAdaptersAddresses, IF_TYPE_ETHERNET_CSMACD, IF_TYPE_IEEE80211, IF_TYPE_SOFTWARE_LOOPBACK,
	IP_ADAPTER_ADDRESSES_LH,
};
use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
use windows::Win32::Networking::WinSock::AF_INET;

const VIRTUAL: [&str; 9] = ["vethernet", "hyper-v", "virtual", "vmware", "virtualbox", "wsl", "docker", "tap-", "loopback"];

pub struct Address {
	/// The adapter's name as Windows shows it, e.g. "Ethernet 2" or "Dante".
	pub adapter: String,
	pub ip: String,
}

pub fn local_ips() -> Vec<Address> {
	let mut found: Vec<((bool, bool, bool), Address)> = Vec::new();
	unsafe {
		let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
		let mut size = 16 * 1024u32;
		let mut buf: Vec<u64> = Vec::new(); // u64 for the structure's alignment
		for _ in 0..3 {
			buf = vec![0u64; (size as usize).div_ceil(8)];
			let r = GetAdaptersAddresses(AF_INET.0 as u32, flags, None, Some(buf.as_mut_ptr() as *mut _), &mut size);
			if r == 0 {
				break;
			}
			if r != 111 {
				// anything but ERROR_BUFFER_OVERFLOW: give up
				buf.clear();
				break;
			}
		}
		if buf.is_empty() {
			return vec![Address { adapter: "Ce PC".into(), ip: "127.0.0.1".into() }];
		}
		let mut cursor = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
		while !cursor.is_null() {
			let a = &*cursor;
			cursor = a.Next;
			if a.OperStatus != IfOperStatusUp || a.IfType == IF_TYPE_SOFTWARE_LOOPBACK {
				continue;
			}
			let adapter = a.FriendlyName.to_string().unwrap_or_default();
			let name = format!("{} {}", adapter, a.Description.to_string().unwrap_or_default()).to_lowercase();
			let physical = a.IfType == IF_TYPE_ETHERNET_CSMACD || a.IfType == IF_TYPE_IEEE80211;
			let real = !VIRTUAL.iter().any(|v| name.contains(v));
			let gateway = !a.FirstGatewayAddress.is_null();
			let mut unicast = a.FirstUnicastAddress;
			while !unicast.is_null() {
				let u = &*unicast;
				unicast = u.Next;
				let sa = u.Address.lpSockaddr;
				if sa.is_null() || (*sa).sa_family != AF_INET {
					continue;
				}
				// SOCKADDR_IN: family (2 bytes), port (2), address (4)
				let b = sa as *const u8;
				let ip = [*b.add(4), *b.add(5), *b.add(6), *b.add(7)];
				if ip[0] == 127 {
					continue;
				}
				let text = format!("{}.{}.{}.{}", ip[0], ip[1], ip[2], ip[3]);
				let link_local = ip[0] == 169 && ip[1] == 254;
				if !found.iter().any(|(_, a)| a.ip == text) {
					let rank = (gateway && !link_local, physical && real && !link_local, real && !link_local);
					found.push((rank, Address { adapter: adapter.clone(), ip: text }));
				}
			}
		}
	}
	// Virtual adapters (WSL, Docker, Hyper-V...) are useless to Companion: drop them when there is
	// anything else. Then best rank first, adapter order otherwise (the sort is stable).
	if found.iter().any(|(rank, _)| rank.2) {
		found.retain(|(rank, _)| rank.2);
	}
	found.sort_by(|a, b| b.0.cmp(&a.0));
	let list: Vec<Address> = found.into_iter().map(|(_, a)| a).collect();
	if list.is_empty() { vec![Address { adapter: "Ce PC".into(), ip: "127.0.0.1".into() }] } else { list }
}

#[cfg(test)]
mod tests {
	#[test]
	fn lists_this_pc_addresses() {
		let list = super::local_ips();
		assert!(!list.is_empty());
		for a in &list {
			println!("{} — {}", a.adapter, a.ip);
		}
	}
}
