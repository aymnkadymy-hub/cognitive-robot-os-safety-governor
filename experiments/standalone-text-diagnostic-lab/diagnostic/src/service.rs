//! Standalone decoded text diagnostics; no device, network, or operational interface.
#![no_std]
#![no_main]
use educational_diagnostic_text_codec::{decode,CodecError};
use educational_virtual_interfaces::{mem::MemLog, ByteSink, ByteSource, DeviceId, IoError, Registry};
use sel4_microkit::{debug_println, get_mr, protection_domain, set_mr, Channel, Handler, Infallible, MessageInfo};

struct Service { log:MemLog<8>,accepted:u64,ready:bool }
impl Handler for Service {
    type Error=Infallible;
    fn protected(&mut self,channel:Channel,msg:MessageInfo)->Result<MessageInfo,Self::Error> {
        let count=msg.count();
        let len=if count>=1 {get_mr(0)} else {0};
        let lo=if count>=2 {get_mr(1)} else {0};
        let hi=if count>=3 {get_mr(2)} else {0};
        debug_println!("[codec-service] RX {} {} {} {} {}",msg.label(),count,len,lo,hi);
        // Status is derived from the actual codec result. Status 9 is lab framing/internal error.
        let mut status=9u64;let mut seq=0u64;let mut result_len=0u64;let mut result_word=0u64;
        let mut bytes=[0u8;16];bytes[..8].copy_from_slice(&lo.to_le_bytes());bytes[8..].copy_from_slice(&hi.to_le_bytes());
        if self.ready && channel==Channel::new(2) && msg.label()==1 && count==3 && len<=16 {
            let n=len as usize;
            if bytes[n..].iter().all(|&b|b==0) {
                match decode(&bytes[..n]) {
                    Ok(record) if record.text.len()<=8=>{
                        let mut returned=[0u8;8];let size=record.text.len();
                        if self.log.write(record.text)==Ok(size)
                            && self.log.output.read(&mut returned[..size])==Ok(size)
                            && self.log.output.read(&mut [0u8;1])==Err(IoError::Empty) {
                            if let Some(next)=self.accepted.checked_add(1) {
                                self.accepted=next;status=0;seq=u64::from(record.sequence);
                                result_len=size as u64;result_word=u64::from_le_bytes(returned);
                            }
                        }
                    }
                    Err(CodecError::UnsupportedVersion {found:2})=>status=1,
                    Err(CodecError::Truncated {..})=>status=2,
                    Err(CodecError::TrailingData {..})=>status=3,
                    _=>{},
                }
            }
        }
        if self.log.output.read(&mut [0u8;1])!=Err(IoError::Empty) {status=9;}
        debug_println!("[codec-service] DECODE {} {} {} {}",status,seq,result_len,result_word);
        set_mr(0,seq);set_mr(1,result_len);set_mr(2,result_word);set_mr(3,self.accepted);
        debug_println!("[codec-service] TX {} 4 {} {} {} {}",status,seq,result_len,result_word,self.accepted);
        Ok(MessageInfo::new(status,4))
    }
}
#[protection_domain]
fn init()->Service {
    let log=MemLog::<8>::new(DeviceId(1));let mut registry=Registry::<1>::new();
    let ready=registry.register(&log)==Ok(DeviceId(1)) && registry.mark_ready(&log)==Ok(())
        && registry.publish(&log)==Ok(()) && registry.lookup(DeviceId(1)).is_ok_and(|v| v.interface_version()==1);
    if ready {debug_println!("[codec-service] ONLINE standalone codec text lab");}
    else {debug_println!("[codec-service] INIT_FAIL");}
    Service {log,accepted:0,ready}
}
