//! Standalone, diagnostic-only virtual PD. No device MMIO or control channels.
#![no_std]
#![no_main]

use educational_virtual_interfaces::{
    mem::{ByteRing, ManualClock, MemConsole, MemLog},
    ByteSink, ByteSource, Capabilities, ClockError, Descriptor, DeviceClass, DeviceId, IoError,
    Metadata, MetadataError, Registry, RegistryError, State, Ticks, VirtualClock, VirtualDevice,
};
use sel4_microkit::{debug_println, protection_domain, Handler, Infallible};

struct Fake {
    desc: Descriptor,
    ready: bool,
}
impl VirtualDevice for Fake {
    fn descriptor(&self) -> Descriptor {
        self.desc
    }
    fn is_ready(&self) -> bool {
        self.ready
    }
}
fn fake(id: u32, class_code: u16) -> Fake {
    Fake {
        desc: Descriptor {
            id: DeviceId(id),
            class_code,
            capabilities: Capabilities::WRITE,
            interface_version: Metadata::Present(1),
            label: Metadata::Missing,
        },
        ready: true,
    }
}

fn registry_lifecycle() -> bool {
    let id = DeviceId(1);
    let mut c = MemConsole::<4>::new(id);
    let mut r = Registry::<1>::new();
    if r.register(&c) != Ok(id)
        || r.state(id) != Ok(State::Registered)
        || r.publish(&c)
            != Err(RegistryError::InvalidTransition {
                from: State::Registered,
                to: State::Published,
            })
        || r.mark_ready(&c) != Err(RegistryError::DeviceNotReady(id))
    {
        return false;
    }
    c.online = true;
    if r.mark_ready(&c) != Ok(()) || r.lookup(id) != Err(RegistryError::NotPublished(id)) {
        return false;
    }
    c.online = false;
    if r.publish(&c) != Err(RegistryError::DeviceNotReady(id)) || r.state(id) != Ok(State::Ready) {
        return false;
    }
    c.online = true;
    if r.publish(&c) != Ok(()) {
        return false;
    }
    let metadata = match r.lookup(id) {
        Ok(v) => v,
        Err(_) => return false,
    };
    if metadata.id() != id
        || metadata.class() != DeviceClass::Console
        || metadata.interface_version() != 1
        || !metadata
            .capabilities()
            .contains(Capabilities::READ.union(Capabilities::WRITE))
    {
        return false;
    }
    r.unregister(id) == Err(RegistryError::StillActive(id))
        && r.stop(id) == Ok(())
        && r.lookup(id) == Err(RegistryError::NotPublished(id))
        && r.unregister(id) == Ok(())
        && r.state(id) == Err(RegistryError::UnknownId(id))
}
fn descriptor_bounds() -> bool {
    let mut r = Registry::<1>::new();
    let dev = fake(1, DeviceClass::Log.code());
    r.register(&fake(7, 99)) == Err(RegistryError::UnsupportedClass(99))
        && r.register(&fake(7, DeviceClass::Clock.code()))
            == Err(RegistryError::InvalidCapabilities(DeviceId(7)))
        && r.register(&dev) == Ok(DeviceId(1))
        && r.register(&dev) == Err(RegistryError::DuplicateId(DeviceId(1)))
        && r.register(&fake(2, DeviceClass::Log.code())) == Err(RegistryError::CapacityExhausted)
        && r.mark_ready(&fake(1, DeviceClass::Console.code()))
            == Err(RegistryError::IdentityMismatch(DeviceId(1)))
        && r.unregister(DeviceId(1)) == Ok(())
        && r.register(&fake(2, DeviceClass::Log.code())) == Ok(DeviceId(2))
        && Registry::<0>::new().register(&dev) == Err(RegistryError::CapacityExhausted)
}
fn console_bytes() -> bool {
    let mut c = MemConsole::<4>::new(DeviceId(1));
    let mut b = [0u8; 8];
    if c.write(b"x") != Err(IoError::Unavailable) || c.read(&mut b) != Err(IoError::Unavailable) {
        return false;
    }
    c.online = true;
    if c.read(&mut b) != Err(IoError::Empty)
        || c.write(b"abcde") != Ok(4)
        || c.write(b"x") != Err(IoError::Full)
        || c.output.read(&mut b[..3]) != Ok(3)
        || &b[..3] != b"abc"
    {
        return false;
    }
    c.write(b"xyz") == Ok(3)
        && c.output.read(&mut b) == Ok(4)
        && &b[..4] == b"dxyz"
        && c.input.write(b"hi") == Ok(2)
        && c.read(&mut b) == Ok(2)
        && &b[..2] == b"hi"
}
fn log_bytes() -> bool {
    let mut log = MemLog::<2>::new(DeviceId(2));
    let mut b = [0; 4];
    let mut zero = ByteRing::<0>::new();
    log.write(b"abc") == Ok(2)
        && log.write(b"x") == Err(IoError::Full)
        && log.output.read(&mut b) == Ok(2)
        && &b[..2] == b"ab"
        && log.output.read(&mut b) == Err(IoError::Empty)
        && zero.write(b"x") == Err(IoError::Full)
        && zero.read(&mut b) == Err(IoError::Empty)
}
fn manual_clock() -> bool {
    let mut t = ManualClock::new(DeviceId(3));
    let mut r = Registry::<1>::new();
    let id = DeviceId(3);
    if t.now() != Err(ClockError::Unavailable)
        || t.advance(1) != Err(ClockError::Unavailable)
        || r.register(&t) != Ok(id)
        || r.mark_ready(&t) != Err(RegistryError::DeviceNotReady(id))
    {
        return false;
    }
    t.start();
    if r.mark_ready(&t) != Ok(())
        || r.publish(&t) != Ok(())
        || t.now() != Ok(Ticks(0))
        || t.advance(5) != Ok(Ticks(5))
    {
        return false;
    }
    t.start();
    t.now() == Ok(Ticks(5))
        && t.advance(0) == Ok(Ticks(5))
        && t.advance(u64::MAX) == Err(ClockError::Overflow)
        && t.now() == Ok(Ticks(5))
}
fn version_gate() -> bool {
    let id = DeviceId(1);
    for version in [0, 2, u16::MAX] {
        let mut d = fake(1, DeviceClass::Log.code());
        let mut r = Registry::<1>::new();
        d.desc.interface_version = Metadata::Missing;
        if r.register(&d) != Ok(id)
            || r.mark_ready(&d) != Err(RegistryError::Metadata(MetadataError::Missing))
            || r.state(id) != Ok(State::Registered)
        {
            return false;
        }
        d.desc.interface_version = Metadata::Unavailable;
        if r.mark_ready(&d) != Err(RegistryError::Metadata(MetadataError::Unavailable))
            || r.state(id) != Ok(State::Registered)
        {
            return false;
        }
        let error = Err(RegistryError::UnsupportedVersion { id, version });
        d.desc.interface_version = Metadata::Present(version);
        if r.mark_ready(&d) != error
            || r.state(id) != Ok(State::Registered)
            || r.lookup(id) != Err(RegistryError::NotPublished(id))
        {
            return false;
        }
        d.desc.interface_version = Metadata::Present(1);
        if r.mark_ready(&d) != Ok(()) {
            return false;
        }
        d.desc.interface_version = Metadata::Present(version);
        if r.publish(&d) != error
            || r.state(id) != Ok(State::Ready)
            || r.lookup(id) != Err(RegistryError::NotPublished(id))
        {
            return false;
        }
        d.desc.interface_version = Metadata::Present(1);
        if r.publish(&d) != Ok(()) || r.state(id) != Ok(State::Published) {
            return false;
        }
        let v = match r.lookup(id) {
            Ok(v) => v,
            Err(_) => return false,
        };
        if v.interface_version() != 1 || v.label() != Err(MetadataError::Missing) {
            return false;
        }
    }
    true
}
fn readiness_snapshot() -> bool {
    let mut d = MemConsole::<2>::new(DeviceId(1));
    let mut r = Registry::<1>::new();
    let id = DeviceId(1);
    d.online = true;
    if r.register(&d) != Ok(id) || r.mark_ready(&d) != Ok(()) || r.publish(&d) != Ok(()) {
        return false;
    }
    d.online = false;
    // A published descriptor is a snapshot. Offline transport is still unavailable.
    r.lookup(id).is_ok()
        && d.write(b"") == Err(IoError::Unavailable)
        && d.read(&mut []) == Err(IoError::Unavailable)
        && r.stop(id) == Ok(())
        && r.lookup(id) == Err(RegistryError::NotPublished(id))
}
fn descriptive_identity() -> bool {
    let first = fake(8, DeviceClass::Log.code());
    let second = fake(8, DeviceClass::Log.code());
    let mut r = Registry::<1>::new();
    // Different objects with the same descriptive identity are accepted; not authentication.
    r.register(&first) == Ok(DeviceId(8))
        && r.mark_ready(&second) == Ok(())
        && r.publish(&second) == Ok(())
}
struct Diagnostic;
impl Handler for Diagnostic {
    type Error = Infallible;
}

#[protection_domain]
fn init() -> Diagnostic {
    debug_println!("[vdev-diag] ONLINE standalone no_std virtual mock services V2");
    let checks = [
        ("registry_lifecycle", registry_lifecycle()),
        ("descriptor_bounds", descriptor_bounds()),
        ("console_fifo", console_bytes()),
        ("log_fifo", log_bytes()),
        ("manual_clock", manual_clock()),
        ("version_gate_accept_1_reject_0_2_65535", version_gate()),
        ("readiness_snapshot_not_live", readiness_snapshot()),
        (
            "descriptive_identity_not_authentication",
            descriptive_identity(),
        ),
    ];
    let mut passed = 0;
    for (name, ok) in checks {
        if ok {
            passed += 1;
            debug_println!("[vdev-diag] CHECK {} PASS", name);
        } else {
            debug_println!("[vdev-diag] CHECK {} FAIL", name);
        }
    }
    debug_println!("[vdev-diag] RESULT {}/8", passed);
    Diagnostic
}
