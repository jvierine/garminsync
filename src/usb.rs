use crate::units::Policy;
use anyhow::{Result, bail, ensure};
use rusb::{DeviceHandle, Direction, GlobalContext, TransferType};
use std::time::{Duration, Instant};

type Handle = DeviceHandle<GlobalContext>;
struct Link {
    handle: Handle,
    out: u8,
    bulk: u8,
    interrupt: u8,
    packet: usize,
    reading_bulk: bool,
}

fn packet(layer: u8, id: u16, data: &[u8]) -> Vec<u8> {
    let mut p = vec![0; 12];
    p[0] = layer;
    p[4..6].copy_from_slice(&id.to_le_bytes());
    p[8..12].copy_from_slice(&(data.len() as u32).to_le_bytes());
    p.extend_from_slice(data);
    p
}

trait Protocol {
    fn send(&self, layer: u8, id: u16, data: &[u8]) -> Result<()>;
    fn wait(&mut self, layer: u8, id: u16, seconds: u64) -> Result<Option<Vec<u8>>>;
}

impl Protocol for Link {
    fn send(&self, layer: u8, id: u16, data: &[u8]) -> Result<()> {
        let bytes = packet(layer, id, data);
        ensure!(
            self.handle
                .write_bulk(self.out, &bytes, Duration::from_secs(3))?
                == bytes.len(),
            "Incomplete USB write"
        );
        Ok(())
    }
    fn wait(&mut self, layer: u8, id: u16, seconds: u64) -> Result<Option<Vec<u8>>> {
        let deadline = Instant::now() + Duration::from_secs(seconds);
        let mut buf = vec![0; 65536];
        let mut frame = Vec::new();
        while Instant::now() < deadline {
            let timeout = Duration::from_millis(500);
            let read = if self.reading_bulk {
                self.handle.read_bulk(self.bulk, &mut buf, timeout)
            } else {
                self.handle
                    .read_interrupt(self.interrupt, &mut buf[..self.packet], timeout)
            };
            match read {
                Ok(0) | Err(rusb::Error::Timeout) => {
                    self.reading_bulk = false;
                    continue;
                }
                Err(e) => return Err(e.into()),
                Ok(n) => frame.extend_from_slice(&buf[..n]),
            }
            while frame.len() >= 12 {
                let end = 12 + u32::from_le_bytes(frame[8..12].try_into()?) as usize;
                ensure!(end <= 65548, "Invalid USB frame");
                if frame.len() < end {
                    break;
                }
                let key = (frame[0], u16::from_le_bytes([frame[4], frame[5]]));
                if key == (0, 2) {
                    self.reading_bulk = true;
                }
                if key == (layer, id) {
                    return Ok(Some(frame[12..end].to_vec()));
                }
                frame.drain(..end);
            }
        }
        Ok(None)
    }
}

fn request(link: &mut impl Protocol, policy: &Policy) -> Result<bool> {
    for _ in 0..3 {
        link.send(0, 5, &[])?;
        let Some(session) = link.wait(0, 6, 1)? else {
            continue;
        };
        // Garmin session-start response contains the little-endian unit ID.
        if !policy.unrestricted()
            && !policy.permits(u32::from_le_bytes(
                session
                    .try_into()
                    .map_err(|_| anyhow::anyhow!("Invalid session unit ID"))?,
            ))
        {
            return Ok(false);
        }
        link.send(20, 8843, &[])?;
        let status = link.wait(20, 8843, 5)?.unwrap_or_default();
        ensure!(status.first().copied().unwrap_or(0) == 0, "Watch locked");
        link.send(20, 254, &[])?;
        let protocols = link.wait(20, 253, 5)?.unwrap_or_default();
        ensure!(
            protocols.as_chunks::<3>().0.contains(&[b'A', 0x1a, 4]),
            "Missing A1050 support"
        );
        link.send(20, 1071, &[0])?;
        return Ok(true);
    }
    bail!("Garmin session timed out")
}

pub fn switch(bus: u8, address: u8, policy: &Policy) -> Result<bool> {
    let devices = rusb::devices()?;
    let dev = devices
        .iter()
        .find(|d| d.bus_number() == bus && d.address() == address)
        .ok_or_else(|| anyhow::anyhow!("Disconnected"))?;
    let desc = dev.device_descriptor()?;
    ensure!(
        (desc.vendor_id(), desc.product_id()) == (0x091e, 3),
        "Wrong USB device"
    );
    let config = dev.active_config_descriptor()?;
    let iface = config
        .interfaces()
        .find(|i| i.number() == 0)
        .and_then(|i| i.descriptors().next())
        .ok_or_else(|| anyhow::anyhow!("Missing interface"))?;
    let ep = |kind, dir| {
        iface
            .endpoint_descriptors()
            .find(|e| e.transfer_type() == kind && e.direction() == dir)
            .ok_or_else(|| anyhow::anyhow!("Missing endpoint"))
    };
    let irq = ep(TransferType::Interrupt, Direction::In)?;
    let mut link = Link {
        handle: dev.open()?,
        out: ep(TransferType::Bulk, Direction::Out)?.address(),
        bulk: ep(TransferType::Bulk, Direction::In)?.address(),
        interrupt: irq.address(),
        packet: irq.max_packet_size() as usize,
        reading_bulk: false,
    };
    link.handle.set_auto_detach_kernel_driver(true)?;
    link.handle.claim_interface(0)?;
    if !request(&mut link, policy)? {
        return Ok(false);
    }
    std::thread::sleep(Duration::from_secs(1));
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    struct Watch(u8, u16, RefCell<Vec<u16>>);
    impl Protocol for Watch {
        fn send(&self, _: u8, id: u16, _: &[u8]) -> Result<()> {
            self.2.borrow_mut().push(id);
            Ok(())
        }
        fn wait(&mut self, _: u8, id: u16, _: u64) -> Result<Option<Vec<u8>>> {
            Ok(Some(match id {
                6 => 42u32.to_le_bytes().to_vec(),
                8843 => vec![self.0],
                253 => vec![b'A', self.1 as u8, (self.1 >> 8) as u8],
                _ => unreachable!(),
            }))
        }
    }
    #[test]
    fn excluded_unit_stops_after_session_start() {
        let mut w = Watch(0, 1050, RefCell::default());
        assert!(
            !request(
                &mut w,
                &Policy {
                    excluded: vec![42],
                    ..Default::default()
                }
            )
            .unwrap()
        );
        assert_eq!(*w.2.borrow(), vec![5]);
    }
    #[test]
    fn other_unit_never_requests_transfer() {
        let mut w = Watch(0, 1050, RefCell::default());
        assert!(
            !request(
                &mut w,
                &Policy {
                    allowed: Some(vec![43]),
                    ..Default::default()
                }
            )
            .unwrap()
        );
        assert_eq!(*w.2.borrow(), vec![5]);
    }
    #[test]
    fn switch_only_supported_unlocked() {
        for (lock, cap, ok) in [(0, 1050, true), (1, 1050, false), (0, 10, false)] {
            let mut w = Watch(lock, cap, RefCell::default());
            assert_eq!(
                request(
                    &mut w,
                    &Policy {
                        allowed: Some(vec![42]),
                        ..Default::default()
                    }
                )
                .is_ok(),
                ok
            );
            assert_eq!(w.2.borrow().contains(&1071), ok);
        }
        assert_eq!(
            packet(20, 1071, &[0]),
            [20, 0, 0, 0, 47, 4, 0, 0, 1, 0, 0, 0, 0]
        );
    }
}
