use std::io::{Read, Seek};

/// Bytes to read: a file, a byte range of a file (a member of an ISO), or a buffer (an inflated member).
pub trait ByteSource: Read + Seek + Send {
    fn len(&self) -> u64;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}
