//! Varints round-trip, and decoding arbitrary bytes never panics.
#![no_main]

use libfuzzer_sys::fuzz_target;
use omni_core::codec::{Reader, put_ivarint, put_uvarint, uvarint_len};

fuzz_target!(|data: &[u8]| {
    let mut r = Reader::new(data);
    while let Ok(v) = r.uvarint() {
        let mut buf = Vec::new();
        put_uvarint(&mut buf, v);
        assert_eq!(buf.len(), uvarint_len(v));
        assert_eq!(Reader::new(&buf).uvarint(), Ok(v));
        let s = v as i64;
        buf.clear();
        put_ivarint(&mut buf, s);
        assert_eq!(Reader::new(&buf).ivarint(), Ok(s));
    }
    let _ = Reader::new(data).str();
});
