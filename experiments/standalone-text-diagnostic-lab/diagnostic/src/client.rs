//! Fixed educational diagnostics text vectors; no operating or control interface.
#![no_std]
#![no_main]
use sel4_microkit::{debug_println, get_mr, protection_domain, set_mr, Channel, Handler, Infallible, MessageInfo};

struct Client;
impl Handler for Client {
    type Error = Infallible;
}

// Request=(version, word count, sequence, byte length, fixed 8-byte text word).
// Reply label 0=accepted, 1=rejected, 2=internal error; exactly four words.
const FIXTURES: [(u64,usize,u64,u64,u64,u64,u64); 6] = [
    (1,3,1,5,u64::from_le_bytes(*b"hello\0\0\0"),0,1),
    (1,3,2,0,0,0,2),
    (2,3,3,5,u64::from_le_bytes(*b"hello\0\0\0"),1,2),
    (1,2,4,5,0,1,2),
    (1,3,5,9,u64::from_le_bytes(*b"12345678"),1,2),
    (1,3,6,8,u64::from_le_bytes(*b"12345678"),0,3),
];

#[protection_domain]
fn init() -> Client {
    debug_println!("[text-client] ONLINE standalone text lab");
    let mut matched = 0;
    for (version,count,seq,len,word,expected_status,expected_accepted) in FIXTURES {
        set_mr(0,seq); set_mr(1,len);
        if count == 3 { set_mr(2,word); }
        debug_println!("[text-client] TX {} {} {} {} {}", version,count,seq,len,word);
        let reply = Channel::new(1).pp_call(MessageInfo::new(version,count));
        if reply.count() != 4 {
            debug_println!("[text-client] BAD_REPLY_COUNT {}", reply.count());
            break;
        }
        let (seen_seq,seen_len,seen_word,seen_accepted) = (get_mr(0),get_mr(1),get_mr(2),get_mr(3));
        debug_println!("[text-client] RX {} {} {} {} {} {}",reply.label(),reply.count(),seen_seq,seen_len,seen_word,seen_accepted);
        let expected_len = if expected_status == 0 { len } else { 0 };
        let expected_word = if expected_status == 0 { word } else { 0 };
        if reply.label() != expected_status || seen_seq != seq || seen_len != expected_len
            || seen_word != expected_word || seen_accepted != expected_accepted { break; }
        matched += 1;
    }
    debug_println!("[text-client] RESULT {}/6",matched);
    Client
}
