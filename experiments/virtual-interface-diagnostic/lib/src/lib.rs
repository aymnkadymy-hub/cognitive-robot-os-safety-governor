// Written without compiler access, so not yet compiled or tested. Check with:
//   rustc --edition 2021 --crate-type lib lib.rs
//   rustc --edition 2021 --test lib.rs -o vdev_tests && ./vdev_tests

//! Reference interface for NON-ACTUATING virtual devices (civilian, educational).
//!
//! Scope: console/log byte transport, a read-only monotonic virtual clock, and
//! identity/capability registration for those services. Nothing here touches hardware or
//! controls equipment. This is NOT a seL4/Microkit component, NOT a physical device
//! driver, and NOT integrated with CROS or any other OS.
//!
//! Layers, kept separate so an `embedded-io` or seL4 service adapter can be added later:
//! 1. `ByteSource`, `ByteSink`, `VirtualClock`: transport traits, unaware of the registry.
//! 2. `VirtualDevice`, `Registry`: identity and lifecycle only; the registry does no I/O.
//! 3. `mem`: in-memory adapters for tests and demos.
//!
//! Property: `Registry::lookup` succeeds only for a supported class with permitted
//! capabilities and the explicitly supported interface version 1, whose device reported ready during
//! `publish`. Equal call sequences with equal device answers give equal results, and a
//! failed call changes nothing. Readiness is sampled, not monitored: the owner must call
//! `stop` if a published device later goes offline.
#![no_std]
#![forbid(unsafe_code)]

#[cfg(test)]
extern crate std;

/// Caller-assigned identity, unique within one registry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DeviceId(pub u32);

/// The complete set of supported classes. Any other class code is rejected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeviceClass { Console, Log, Clock }

impl DeviceClass {
    pub const fn code(self) -> u16 {
        match self { DeviceClass::Console => 1, DeviceClass::Log => 2, DeviceClass::Clock => 3 }
    }
    pub const fn from_code(code: u16) -> Option<Self> {
        match code {
            1 => Some(DeviceClass::Console),
            2 => Some(DeviceClass::Log),
            3 => Some(DeviceClass::Clock),
            _ => None,
        }
    }
    /// Largest capability set a device of this class may declare.
    pub const fn permitted(self) -> Capabilities {
        match self {
            DeviceClass::Console => Capabilities::READ.union(Capabilities::WRITE),
            DeviceClass::Log => Capabilities::WRITE,
            DeviceClass::Clock => Capabilities::TIME,
        }
    }
}

/// Capability set; the private field means unknown bits cannot be constructed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Capabilities(u8);

impl Capabilities {
    pub const NONE: Self = Capabilities(0);
    pub const READ: Self = Capabilities(1);
    pub const WRITE: Self = Capabilities(2);
    pub const TIME: Self = Capabilities(4);
    pub const fn union(self, other: Self) -> Self { Capabilities(self.0 | other.0) }
    pub const fn contains(self, other: Self) -> bool { (self.0 & other.0) == other.0 }
}

/// `Missing`: never supplied by the provider. `Unavailable`: cannot be supplied right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Metadata<T> { Present(T), Missing, Unavailable }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MetadataError { Missing, Unavailable }

impl<T> Metadata<T> {
    pub fn get(self) -> Result<T, MetadataError> {
        match self {
            Metadata::Present(value) => Ok(value),
            Metadata::Missing => Err(MetadataError::Missing),
            Metadata::Unavailable => Err(MetadataError::Unavailable),
        }
    }
}

/// Unvalidated self-description. `interface_version` is needed to publish; `label` is not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Descriptor {
    pub id: DeviceId,
    pub class_code: u16,
    pub capabilities: Capabilities,
    pub interface_version: Metadata<u16>,
    pub label: Metadata<&'static str>,
}

/// Generic non-actuating virtual device, as seen by the registry.
pub trait VirtualDevice {
    fn descriptor(&self) -> Descriptor;
    fn is_ready(&self) -> bool;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IoError { Empty, Full, Unavailable }

pub trait ByteSource {
    /// Reads 1..=buf.len() bytes. An empty `buf` gives `Ok(0)`; no pending data gives `Empty`.
    fn read(&mut self, buf: &mut [u8]) -> Result<usize, IoError>;
}
pub trait ByteSink {
    /// Accepts 1..=data.len() bytes. Empty `data` gives `Ok(0)`; no free space gives `Full`.
    fn write(&mut self, data: &[u8]) -> Result<usize, IoError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ticks(pub u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClockError { Unavailable, Overflow }

/// Read-only clock. Implementers must never return a value below an earlier one.
pub trait VirtualClock {
    fn now(&self) -> Result<Ticks, ClockError>;
}

/// Registered -> Ready -> Published; Ready or Published -> Stopped; Stopped -> Ready.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State { Registered, Ready, Published, Stopped }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegistryError {
    UnsupportedClass(u16),
    InvalidCapabilities(DeviceId),
    UnsupportedVersion { id: DeviceId, version: u16 },
    DuplicateId(DeviceId),
    CapacityExhausted,
    UnknownId(DeviceId),
    /// Class or capabilities differ from those registered under this id.
    IdentityMismatch(DeviceId),
    DeviceNotReady(DeviceId),
    InvalidTransition { from: State, to: State },
    NotPublished(DeviceId),
    /// The device must be stopped before it can be unregistered.
    StillActive(DeviceId),
    Metadata(MetadataError),
}

impl From<MetadataError> for RegistryError {
    fn from(error: MetadataError) -> Self { RegistryError::Metadata(error) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Entry { class: DeviceClass, state: State, desc: Descriptor }

/// View of a published interface. It borrows the registry, so it cannot outlive a `stop`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Published<'a> { entry: &'a Entry, version: u16 }

impl<'a> Published<'a> {
    pub fn id(&self) -> DeviceId { self.entry.desc.id }
    pub fn class(&self) -> DeviceClass { self.entry.class }
    pub fn capabilities(&self) -> Capabilities { self.entry.desc.capabilities }
    pub fn interface_version(&self) -> u16 { self.version }
    pub fn label(&self) -> Result<&'static str, MetadataError> { self.entry.desc.label.get() }
}

/// Registry holding at most `N` devices in fixed storage.
pub struct Registry<const N: usize> { slots: [Option<Entry>; N] }

impl<const N: usize> Registry<N> {
    pub const fn new() -> Self { Registry { slots: [None; N] } }

    /// Checks, in order: class, capabilities, duplicate id, capacity.
    pub fn register<D: VirtualDevice + ?Sized>(&mut self, device: &D) -> Result<DeviceId, RegistryError> {
        let desc = device.descriptor();
        let class = DeviceClass::from_code(desc.class_code)
            .ok_or(RegistryError::UnsupportedClass(desc.class_code))?;
        if desc.capabilities == Capabilities::NONE || !class.permitted().contains(desc.capabilities) {
            return Err(RegistryError::InvalidCapabilities(desc.id));
        }
        if self.entry(desc.id).is_ok() {
            return Err(RegistryError::DuplicateId(desc.id));
        }
        let slot = self.slots.iter_mut().find(|s| s.is_none()).ok_or(RegistryError::CapacityExhausted)?;
        *slot = Some(Entry { class, state: State::Registered, desc });
        Ok(desc.id)
    }

    pub fn mark_ready<D: VirtualDevice + ?Sized>(&mut self, device: &D) -> Result<(), RegistryError> {
        self.advance(device, &[State::Registered, State::Stopped], State::Ready)
    }

    /// Makes the interface visible to `lookup`, after re-checking the device.
    pub fn publish<D: VirtualDevice + ?Sized>(&mut self, device: &D) -> Result<(), RegistryError> {
        self.advance(device, &[State::Ready], State::Published)
    }

    pub fn stop(&mut self, id: DeviceId) -> Result<(), RegistryError> {
        let entry = self.entry_mut(id)?;
        if !matches!(entry.state, State::Ready | State::Published) {
            return Err(RegistryError::InvalidTransition { from: entry.state, to: State::Stopped });
        }
        entry.state = State::Stopped;
        Ok(())
    }

    /// Frees the slot of a device that is `Registered` or `Stopped`.
    pub fn unregister(&mut self, id: DeviceId) -> Result<(), RegistryError> {
        if matches!(self.entry(id)?.state, State::Ready | State::Published) {
            return Err(RegistryError::StillActive(id));
        }
        for slot in self.slots.iter_mut() {
            if matches!(slot, Some(e) if e.desc.id == id) { *slot = None; }
        }
        Ok(())
    }

    pub fn state(&self, id: DeviceId) -> Result<State, RegistryError> { Ok(self.entry(id)?.state) }

    pub fn lookup(&self, id: DeviceId) -> Result<Published<'_>, RegistryError> {
        let entry = self.entry(id)?;
        if entry.state != State::Published {
            return Err(RegistryError::NotPublished(id));
        }
        Ok(Published { entry, version: entry.desc.interface_version.get()? })
    }

    /// Shared gate for `mark_ready` and `publish`. Metadata may be refreshed; identity may not.
    fn advance<D: VirtualDevice + ?Sized>(
        &mut self, device: &D, from: &[State], to: State,
    ) -> Result<(), RegistryError> {
        let desc = device.descriptor();
        let entry = self.entry_mut(desc.id)?;
        if !from.contains(&entry.state) {
            return Err(RegistryError::InvalidTransition { from: entry.state, to });
        }
        if desc.class_code != entry.desc.class_code || desc.capabilities != entry.desc.capabilities {
            return Err(RegistryError::IdentityMismatch(desc.id));
        }
        let version = desc.interface_version.get()?;
        if version != 1 {
            return Err(RegistryError::UnsupportedVersion { id: desc.id, version });
        }
        if !device.is_ready() {
            return Err(RegistryError::DeviceNotReady(desc.id));
        }
        entry.desc = desc;
        entry.state = to;
        Ok(())
    }

    fn entry(&self, id: DeviceId) -> Result<&Entry, RegistryError> {
        self.slots.iter().flatten().find(|e| e.desc.id == id).ok_or(RegistryError::UnknownId(id))
    }
    fn entry_mut(&mut self, id: DeviceId) -> Result<&mut Entry, RegistryError> {
        self.slots.iter_mut().flatten().find(|e| e.desc.id == id).ok_or(RegistryError::UnknownId(id))
    }
}

/// Allocation-free in-memory adapters. They hold bytes and counters only.
pub mod mem {
    use super::{ByteSink, ByteSource, ClockError, Descriptor, DeviceClass, DeviceId, IoError};
    use super::{Metadata, Ticks, VirtualClock, VirtualDevice};

    fn describe(id: DeviceId, class: DeviceClass, label: &'static str) -> Descriptor {
        Descriptor {
            id,
            class_code: class.code(),
            capabilities: class.permitted(),
            interface_version: Metadata::Present(1),
            label: Metadata::Present(label),
        }
    }

    /// Fixed-capacity byte FIFO. It never overwrites unread data.
    pub struct ByteRing<const N: usize> { buf: [u8; N], head: usize, len: usize }

    impl<const N: usize> ByteRing<N> {
        pub const fn new() -> Self { ByteRing { buf: [0; N], head: 0, len: 0 } }
    }
    impl<const N: usize> ByteSource for ByteRing<N> {
        fn read(&mut self, out: &mut [u8]) -> Result<usize, IoError> {
            if out.is_empty() { return Ok(0); }
            if self.len == 0 { return Err(IoError::Empty); }
            let n = out.len().min(self.len);
            for byte in out[..n].iter_mut() {
                *byte = self.buf[self.head];
                self.head = (self.head + 1) % N;
            }
            self.len -= n;
            Ok(n)
        }
    }
    impl<const N: usize> ByteSink for ByteRing<N> {
        fn write(&mut self, data: &[u8]) -> Result<usize, IoError> {
            if data.is_empty() { return Ok(0); }
            if self.len == N { return Err(IoError::Full); }
            let n = data.len().min(N - self.len);
            for &byte in data[..n].iter() {
                self.buf[(self.head + self.len) % N] = byte;
                self.len += 1;
            }
            Ok(n)
        }
    }

    /// Virtual console, initially offline. The host fills `input` and drains `output`.
    pub struct MemConsole<const N: usize> {
        id: DeviceId,
        pub online: bool,
        pub input: ByteRing<N>,
        pub output: ByteRing<N>,
    }
    impl<const N: usize> MemConsole<N> {
        pub const fn new(id: DeviceId) -> Self {
            MemConsole { id, online: false, input: ByteRing::new(), output: ByteRing::new() }
        }
    }
    impl<const N: usize> VirtualDevice for MemConsole<N> {
        fn descriptor(&self) -> Descriptor { describe(self.id, DeviceClass::Console, "mem-console") }
        fn is_ready(&self) -> bool { self.online }
    }
    impl<const N: usize> ByteSource for MemConsole<N> {
        fn read(&mut self, buf: &mut [u8]) -> Result<usize, IoError> {
            if self.online { self.input.read(buf) } else { Err(IoError::Unavailable) }
        }
    }
    impl<const N: usize> ByteSink for MemConsole<N> {
        fn write(&mut self, data: &[u8]) -> Result<usize, IoError> {
            if self.online { self.output.write(data) } else { Err(IoError::Unavailable) }
        }
    }

    /// Virtual log sink, always ready. The host drains `output`.
    pub struct MemLog<const N: usize> { id: DeviceId, pub output: ByteRing<N> }

    impl<const N: usize> MemLog<N> {
        pub const fn new(id: DeviceId) -> Self { MemLog { id, output: ByteRing::new() } }
    }
    impl<const N: usize> VirtualDevice for MemLog<N> {
        fn descriptor(&self) -> Descriptor { describe(self.id, DeviceClass::Log, "mem-log") }
        fn is_ready(&self) -> bool { true }
    }
    impl<const N: usize> ByteSink for MemLog<N> {
        fn write(&mut self, data: &[u8]) -> Result<usize, IoError> { self.output.write(data) }
    }

    /// Host-stepped clock. It has no way to move backwards; clients only see `VirtualClock`.
    pub struct ManualClock { id: DeviceId, ticks: Option<u64> }

    impl ManualClock {
        pub const fn new(id: DeviceId) -> Self { ManualClock { id, ticks: None } }
        /// Starts at zero. Starting again has no effect.
        pub fn start(&mut self) {
            if self.ticks.is_none() { self.ticks = Some(0); }
        }
        pub fn advance(&mut self, delta: u64) -> Result<Ticks, ClockError> {
            let current = self.ticks.ok_or(ClockError::Unavailable)?;
            let next = current.checked_add(delta).ok_or(ClockError::Overflow)?;
            self.ticks = Some(next);
            Ok(Ticks(next))
        }
    }
    impl VirtualDevice for ManualClock {
        fn descriptor(&self) -> Descriptor { describe(self.id, DeviceClass::Clock, "manual-clock") }
        fn is_ready(&self) -> bool { self.ticks.is_some() }
    }
    impl VirtualClock for ManualClock {
        fn now(&self) -> Result<Ticks, ClockError> {
            self.ticks.map(Ticks).ok_or(ClockError::Unavailable)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::mem::{ByteRing, ManualClock, MemConsole, MemLog};
    use super::*;

    struct Fake { desc: Descriptor, ready: bool }
    impl VirtualDevice for Fake {
        fn descriptor(&self) -> Descriptor { self.desc }
        fn is_ready(&self) -> bool { self.ready }
    }
    fn fake(id: u32, class_code: u16) -> Fake {
        let desc = Descriptor {
            id: DeviceId(id),
            class_code,
            capabilities: Capabilities::WRITE,
            interface_version: Metadata::Present(1),
            label: Metadata::Present("fake"),
        };
        Fake { desc, ready: true }
    }
    const LOG: u16 = DeviceClass::Log.code();

    #[test]
    fn lifecycle_gates_publication() {
        let id = DeviceId(1);
        let mut con = MemConsole::<8>::new(id);
        let mut reg = Registry::<2>::new();
        assert_eq!(reg.register(&con), Ok(id));
        let early = RegistryError::InvalidTransition { from: State::Registered, to: State::Published };
        assert_eq!(reg.publish(&con), Err(early));
        assert_eq!(reg.mark_ready(&con), Err(RegistryError::DeviceNotReady(id)));
        con.online = true;
        assert_eq!(reg.mark_ready(&con), Ok(()));
        assert_eq!(reg.lookup(id), Err(RegistryError::NotPublished(id)));
        con.online = false;
        assert_eq!(reg.publish(&con), Err(RegistryError::DeviceNotReady(id)));
        con.online = true;
        assert_eq!(reg.publish(&con), Ok(()));
        let view = reg.lookup(id).unwrap();
        assert_eq!((view.id(), view.class(), view.interface_version()), (id, DeviceClass::Console, 1));
        assert_eq!(view.capabilities(), DeviceClass::Console.permitted());
        assert_eq!(view.label(), Ok("mem-console"));
        assert_eq!(reg.unregister(id), Err(RegistryError::StillActive(id)));
        assert_eq!(reg.stop(id), Ok(()));
        assert_eq!(reg.lookup(id), Err(RegistryError::NotPublished(id)));
        assert_eq!(reg.mark_ready(&con), Ok(()));
        assert_eq!(reg.stop(id), Ok(()));
        assert_eq!(reg.unregister(id), Ok(()));
        assert_eq!(reg.state(id), Err(RegistryError::UnknownId(id)));
    }

    #[test]
    fn duplicate_and_changed_identity_are_rejected() {
        let id = DeviceId(7);
        let mut reg = Registry::<2>::new();
        assert_eq!(reg.register(&MemLog::<4>::new(id)), Ok(id));
        assert_eq!(reg.register(&ManualClock::new(id)), Err(RegistryError::DuplicateId(id)));
        let impostor = fake(7, DeviceClass::Console.code());
        assert_eq!(reg.mark_ready(&impostor), Err(RegistryError::IdentityMismatch(id)));
        assert_eq!(reg.state(id), Ok(State::Registered));
    }

    #[test]
    fn unsupported_class_and_capabilities_are_rejected() {
        let mut reg = Registry::<1>::new();
        for code in [0u16, 4, u16::MAX] {
            assert_eq!(reg.register(&fake(1, code)), Err(RegistryError::UnsupportedClass(code)));
        }
        let invalid = Err(RegistryError::InvalidCapabilities(DeviceId(1)));
        assert_eq!(reg.register(&fake(1, DeviceClass::Clock.code())), invalid);
        let mut dev = fake(1, LOG);
        dev.desc.capabilities = Capabilities::NONE;
        assert_eq!(reg.register(&dev), invalid);
        assert_eq!(reg.state(DeviceId(1)), Err(RegistryError::UnknownId(DeviceId(1))));
    }

    #[test]
    fn capacity_is_bounded_and_slots_are_reusable() {
        let mut reg = Registry::<1>::new();
        assert_eq!(reg.register(&fake(1, LOG)), Ok(DeviceId(1)));
        assert_eq!(reg.register(&fake(2, LOG)), Err(RegistryError::CapacityExhausted));
        assert_eq!(reg.unregister(DeviceId(1)), Ok(()));
        assert_eq!(reg.register(&fake(2, LOG)), Ok(DeviceId(2)));
        assert_eq!(Registry::<0>::new().register(&fake(1, LOG)), Err(RegistryError::CapacityExhausted));
    }

    #[test]
    fn read_and_write_boundaries() {
        let mut con = MemConsole::<4>::new(DeviceId(1));
        let mut buf = [0u8; 8];
        assert_eq!(con.write(b"x"), Err(IoError::Unavailable));
        assert_eq!(con.read(&mut buf), Err(IoError::Unavailable));
        con.online = true;
        assert_eq!(con.read(&mut []), Ok(0));
        assert_eq!(con.read(&mut buf), Err(IoError::Empty));
        assert_eq!(con.write(b""), Ok(0));
        assert_eq!(con.write(b"abcdef"), Ok(4));
        assert_eq!(con.write(b"g"), Err(IoError::Full));
        assert_eq!(con.output.read(&mut buf[..3]), Ok(3));
        assert_eq!(&buf[..3], b"abc");
        assert_eq!(con.write(b"xyz"), Ok(3)); // wraps around the ring
        assert_eq!(con.output.read(&mut buf), Ok(4));
        assert_eq!(&buf[..4], b"dxyz");
        assert_eq!(con.input.write(b"hi"), Ok(2));
        assert_eq!(con.read(&mut buf), Ok(2));
        assert_eq!(&buf[..2], b"hi");
        let mut log = MemLog::<2>::new(DeviceId(2));
        assert_eq!(log.write(b"abc"), Ok(2));
        assert_eq!(log.write(b"c"), Err(IoError::Full));
        let mut zero = ByteRing::<0>::new();
        assert_eq!(zero.write(b"a"), Err(IoError::Full));
        assert_eq!(zero.read(&mut buf), Err(IoError::Empty));
    }

    #[test]
    fn clock_is_monotonic() {
        let mut clock = ManualClock::new(DeviceId(3));
        assert_eq!(clock.now(), Err(ClockError::Unavailable));
        assert_eq!(clock.advance(1), Err(ClockError::Unavailable));
        clock.start();
        assert_eq!(clock.now(), Ok(Ticks(0)));
        assert_eq!(clock.advance(5), Ok(Ticks(5)));
        assert_eq!(clock.advance(0), Ok(Ticks(5)));
        clock.start();
        assert_eq!(clock.advance(u64::MAX), Err(ClockError::Overflow));
        assert_eq!(clock.now(), Ok(Ticks(5)));
    }

    #[test]
    fn missing_and_unavailable_metadata() {
        let mut dev = fake(1, LOG);
        let mut reg = Registry::<1>::new();
        dev.desc.interface_version = Metadata::Missing;
        dev.desc.label = Metadata::Missing;
        assert_eq!(reg.register(&dev), Ok(DeviceId(1)));
        assert_eq!(reg.mark_ready(&dev), Err(RegistryError::Metadata(MetadataError::Missing)));
        dev.desc.interface_version = Metadata::Unavailable;
        assert_eq!(reg.mark_ready(&dev), Err(RegistryError::Metadata(MetadataError::Unavailable)));
        dev.desc.interface_version = Metadata::Present(2);
        assert_eq!(reg.mark_ready(&dev), Err(RegistryError::UnsupportedVersion { id: DeviceId(1), version: 2 }));
        dev.desc.interface_version = Metadata::Present(1);
        assert_eq!(reg.mark_ready(&dev), Ok(()));
        assert_eq!(reg.publish(&dev), Ok(()));
        let view = reg.lookup(DeviceId(1)).unwrap();
        assert_eq!((view.interface_version(), view.label()), (1, Err(MetadataError::Missing)));
    }

    fn apply(reg: &mut Registry<1>, op: usize, dev: &Fake) -> Result<(), RegistryError> {
        match op {
            0 => reg.register(dev).map(|_| ()),
            1 => reg.mark_ready(dev),
            2 => reg.publish(dev),
            3 => reg.stop(dev.desc.id),
            _ => reg.unregister(dev.desc.id),
        }
    }

    /// Runs all 6^6 sequences of the five operations plus a readiness toggle.
    #[test]
    fn all_short_sequences_are_deterministic_and_gated() {
        for sequence in 0..6usize.pow(6) {
            let (mut a, mut b) = (Registry::<1>::new(), Registry::<1>::new());
            let mut dev = fake(1, LOG);
            dev.ready = false;
            let (mut rest, mut published) = (sequence, false);
            for _ in 0..6 {
                let op = rest % 6;
                rest /= 6;
                if op == 5 {
                    dev.ready = !dev.ready;
                    continue;
                }
                let before = a.state(dev.desc.id);
                let result = apply(&mut a, op, &dev);
                assert_eq!(result, apply(&mut b, op, &dev));
                if result.is_err() {
                    assert_eq!(a.state(dev.desc.id), before);
                } else if op == 2 {
                    assert!(dev.ready && before == Ok(State::Ready));
                    published = true;
                } else if op == 3 {
                    published = false;
                }
                assert_eq!(a.lookup(dev.desc.id).is_ok(), published);
            }
        }
    }
}
