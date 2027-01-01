//! The address of the device on the network.

use std::net::Ipv4Addr;

use serde::Serialize;

use crate::checks::require;
use crate::fields::fields;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Addressing {
    pub address: Ipv4Addr,
    pub mask: Ipv4Addr,
    /// The router.
    pub gateway: Ipv4Addr,
    pub dns: Ipv4Addr,
}

impl Addressing {
    const NONE: Self = {
        let none = Ipv4Addr::UNSPECIFIED;
        Self { address: none, mask: none, gateway: none, dns: none }
    };
}

fields!(Addressing { address, mask, gateway, dns } from Addressing::NONE, needs [address, mask, gateway, dns]);

impl Addressing {
    /// Refuses what could never work.
    pub(crate) fn check(&self) -> Result<(), String> {
        let mask = self.mask.to_bits();
        require(mask.leading_ones() == mask.count_ones(), "mask: not a mask")?;
        require((8..=30).contains(&mask.count_ones()), "mask: not a mask")?;
        let usable = |address: Ipv4Addr| {
            let host = address.to_bits() & !mask;
            let special = address.is_loopback() || address.is_multicast() || address.is_unspecified();
            !special && !address.is_broadcast() && host != 0 && host != !mask
        };
        require(usable(self.address), "address: cannot be used")?;
        require(usable(self.gateway) && self.gateway != self.address, "gateway: cannot be used")?;
        let same = self.address.to_bits() & mask == self.gateway.to_bits() & mask;
        require(same, "gateway: not in the same network as the address")?;
        require(!self.dns.is_unspecified(), "dns: missing")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_can_work() {
        let with = |address: &str, mask: &str, gateway: &str| Addressing {
            address: address.parse().unwrap(),
            mask: mask.parse().unwrap(),
            gateway: gateway.parse().unwrap(),
            dns: Ipv4Addr::new(1, 1, 1, 1),
        };
        assert_eq!(with("192.168.1.50", "255.255.255.0", "192.168.1.1").check(), Ok(()));
        assert_eq!(with("10.1.4.9", "255.255.0.0", "10.1.0.1").check(), Ok(()));
        for (address, mask, gateway) in [
            ("192.168.1.0", "255.255.255.0", "192.168.1.1"),
            ("192.168.1.255", "255.255.255.0", "192.168.1.1"),
            ("192.168.1.1", "255.255.255.0", "192.168.1.1"),
            ("192.168.2.5", "255.255.255.0", "192.168.1.1"),
            ("192.168.1.5", "255.0.255.0", "192.168.1.1"),
            ("192.168.1.5", "0.0.0.0", "192.168.1.1"),
            ("127.0.0.5", "255.255.255.0", "127.0.0.1"),
        ] {
            assert!(with(address, mask, gateway).check().is_err(), "{address} {mask}");
        }
    }
}
