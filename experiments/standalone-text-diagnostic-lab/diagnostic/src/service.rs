//! Standalone in-memory log service; no hardware, network, or operational interface.
#![no_std]
#![no_main]
use educational_virtual_interfaces::{mem::MemLog, ByteSink, ByteSource, DeviceId, IoError, Registry};
use sel4_microkit::{debug_println, get_mr, protection_domain, set_mr, Channel, Handler, Infallible, MessageInfo};

struct Service { log: MemLog<8>, accepted: u64, ready: bool }
impl Handler for Service {
    type Error = Infallible;
    fn protected(&mut self, channel: Channel, msg: MessageInfo) -> Result<MessageInfo, Self::Error> {
        let count = msg.count();
        // Never read a register excluded by the received message's declared count.
        let seq = if count >= 1 {get_mr(0)} else {0};
        let len = if count >= 2 {get_mr(1)} else {0};
        let word = if count >= 3 {get_mr(2)} else {0};
        debug_println!("[text-service] RX {} {} {} {} {}",msg.label(),count,seq,len,word);
        let mut status = 1u64;
        let mut result_len = 0u64;
        let mut result_word = 0u64;
        if self.ready && channel == Channel::new(2) && msg.label() == 1 && count == 3 && len <= 8 {
            let bytes = word.to_le_bytes();
            let size = len as usize;
            let mut returned = [0u8;8];
            if bytes[size..].iter().all(|&b|b == 0) {
                // The client gets bytes actually copied back from this PD's bounded log.
                if self.log.write(&bytes[..size]) == Ok(size)
                    && self.log.output.read(&mut returned[..size]) == Ok(size)
                    && self.log.output.read(&mut [0u8;1]) == Err(IoError::Empty) {
                    if let Some(n) = self.accepted.checked_add(1) {
                        self.accepted = n;
                        status = 0;
                        result_len = len;
                        result_word = u64::from_le_bytes(returned);
                    } else { status = 2; }
                } else { status = 2; }
            }
        }
        // Check no residual bytes even after malformed requests, and fail visibly if any.
        if self.log.output.read(&mut [0u8;1]) != Err(IoError::Empty) { status = 2; }
        set_mr(0,seq); set_mr(1,result_len); set_mr(2,result_word); set_mr(3,self.accepted);
        debug_println!("[text-service] TX {} 4 {} {} {} {}",status,seq,result_len,result_word,self.accepted);
        Ok(MessageInfo::new(status,4))
    }
}

#[protection_domain]
fn init() -> Service {
    let log = MemLog::<8>::new(DeviceId(1));
    let mut registry = Registry::<1>::new();
    let ready = registry.register(&log) == Ok(DeviceId(1)) && registry.mark_ready(&log) == Ok(())
        && registry.publish(&log) == Ok(())
        && registry.lookup(DeviceId(1)).is_ok_and(|v| v.interface_version() == 1);
    if ready {debug_println!("[text-service] ONLINE standalone text lab");}
    else {debug_println!("[text-service] INIT_FAIL");}
    Service {log,accepted:0,ready}
}
