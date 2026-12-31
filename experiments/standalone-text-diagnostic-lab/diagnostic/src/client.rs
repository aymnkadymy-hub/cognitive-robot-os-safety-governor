//! Standalone fixed harmless text diagnostics; no operational interface.
#![no_std]
#![no_main]
use educational_diagnostic_text_codec::encode;
use sel4_microkit::{debug_println, get_mr, protection_domain, set_mr, Channel, Handler, Infallible, MessageInfo};

struct Client;
impl Handler for Client { type Error = Infallible; }

// Fixed diagnostic-only vectors. Mutations are after a successful actual encode.
#[derive(Clone,Copy)]
enum Case { Valid, UnsupportedVersion, Truncated, Trailing }
const FIXTURES: [(u32,&[u8],Case,u64,u64);6] = [
    (1,b"OK",Case::Valid,0,1), (2,b"hello",Case::Valid,0,2),
    (3,b"hello",Case::UnsupportedVersion,1,2), (4,b"hello",Case::Truncated,2,2),
    (5,b"hello",Case::Trailing,3,2), (6,b"12345678",Case::Valid,0,3),
];
fn words(bytes:&[u8;16])->(u64,u64) {
    let mut lo=[0;8]; let mut hi=[0;8]; lo.copy_from_slice(&bytes[..8]);hi.copy_from_slice(&bytes[8..]);
    (u64::from_le_bytes(lo),u64::from_le_bytes(hi))
}

#[protection_domain]
fn init() -> Client {
    debug_println!("[codec-client] ONLINE standalone codec text lab");
    let mut matched=0;
    for (seq,text,case,expected_status,expected_count) in FIXTURES {
        let mut bytes=[0u8;16];
        let mut len=match encode(seq,text,&mut bytes) {
            Ok(n)=>n, Err(_)=>{debug_println!("[codec-client] ENCODE_FAIL");break;}
        };
        let (lo,hi)=words(&bytes);
        debug_println!("[codec-client] ENC {} {} {} {}",seq,len,lo,hi);
        match case {
            Case::Valid=>{}, Case::UnsupportedVersion=>bytes[0]=2,
            Case::Truncated=>{len-=1; bytes[len]=0;},
            Case::Trailing=>{len+=1;},
        }
        let (lo,hi)=words(&bytes);
        set_mr(0,len as u64);set_mr(1,lo);set_mr(2,hi);
        debug_println!("[codec-client] TX 1 3 {} {} {}",len,lo,hi);
        let reply=Channel::new(1).pp_call(MessageInfo::new(1,3));
        if reply.count()!=4 {debug_println!("[codec-client] BAD_REPLY_COUNT {}",reply.count());break;}
        let (rs,rl,rw,rc)=(get_mr(0),get_mr(1),get_mr(2),get_mr(3));
        debug_println!("[codec-client] RX {} {} {} {} {} {}",reply.label(),reply.count(),rs,rl,rw,rc);
        let (es,el,ew)=if expected_status==0 {
            let mut t=[0u8;8];t[..text.len()].copy_from_slice(text);
            (u64::from(seq),text.len() as u64,u64::from_le_bytes(t))
        } else {(0,0,0)};
        if reply.label()!=expected_status || (rs,rl,rw,rc)!=(es,el,ew,expected_count) {break;}
        matched+=1;
    }
    debug_println!("[codec-client] RESULT {}/6",matched);
    Client
}
