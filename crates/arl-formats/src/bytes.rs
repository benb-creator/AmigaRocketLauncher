use std::fs::File;
use std::io::{self, BufReader, Cursor, Read, Seek, SeekFrom};
use std::path::Path;
use std::sync::{Arc, Mutex};

/// Bytes to read: a file, a byte range of a file (a member of an ISO), or a buffer (an inflated member).
pub trait ByteSource: Read + Seek + Send {
    fn len(&self) -> u64;
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl ByteSource for Box<dyn ByteSource> {
    fn len(&self) -> u64 {
        (**self).len()
    }
}

/// Bytes in memory, e.g. an inflated member.
impl ByteSource for Cursor<Vec<u8>> {
    fn len(&self) -> u64 {
        self.get_ref().len() as u64
    }
}

/// A file, read through a buffer. Decoders read a few bytes at a time, and readers of a
/// `RangeSource` seek before each read, so a seek within the buffer keeps it.
#[derive(Debug)]
pub struct FileSource {
    file: BufReader<File>,
    len: u64,
    pos: u64,
}

impl FileSource {
    pub fn open(path: &Path) -> io::Result<FileSource> {
        let file = File::open(path)?;
        let metadata = file.metadata()?;
        if metadata.is_dir() {
            return Err(io::ErrorKind::IsADirectory.into());
        }
        Ok(FileSource {
            file: BufReader::new(file),
            len: metadata.len(),
            pos: 0,
        })
    }
}

impl Read for FileSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let read = self.file.read(buf)?;
        self.pos += read as u64;
        Ok(read)
    }
}

impl Seek for FileSource {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let pos = position(to, self.pos, self.len)?;
        self.file.seek_relative(pos.wrapping_sub(self.pos) as i64)?;
        self.pos = pos;
        Ok(pos)
    }
}

impl ByteSource for FileSource {
    fn len(&self) -> u64 {
        self.len
    }
}

/// A byte range of a source that several readers share, each with its own position: an ISO and
/// the members read from it, without copying them. A clone shares the source and starts at the
/// clone's position.
#[derive(Clone)]
pub struct RangeSource {
    shared: Arc<Mutex<Box<dyn ByteSource>>>,
    start: u64,
    len: u64,
    pos: u64,
}

impl RangeSource {
    /// All of `source`.
    pub fn new(source: Box<dyn ByteSource>) -> RangeSource {
        RangeSource {
            len: source.len(),
            shared: Arc::new(Mutex::new(source)),
            start: 0,
            pos: 0,
        }
    }

    /// `len` bytes from `start` of this range, cut to its end, on the same source.
    pub fn range(&self, start: u64, len: u64) -> RangeSource {
        let start = start.min(self.len);
        RangeSource {
            shared: self.shared.clone(),
            start: self.start + start,
            len: len.min(self.len - start),
            pos: 0,
        }
    }
}

impl Read for RangeSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let left = self.len.saturating_sub(self.pos);
        let want = buf.len().min(usize::try_from(left).unwrap_or(usize::MAX));
        if want == 0 {
            return Ok(0);
        }
        let mut source = self
            .shared
            .lock()
            .map_err(|_| io::Error::other("a reader of the shared source panicked"))?;
        source.seek(SeekFrom::Start(self.start + self.pos))?;
        let read = source.read(&mut buf[..want])?;
        self.pos += read as u64;
        Ok(read)
    }
}

impl Seek for RangeSource {
    fn seek(&mut self, to: SeekFrom) -> io::Result<u64> {
        let pos = match to {
            SeekFrom::Start(pos) => Some(pos),
            SeekFrom::End(delta) => self.len.checked_add_signed(delta),
            SeekFrom::Current(delta) => self.pos.checked_add_signed(delta),
        };
        self.pos = pos
            .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before the start"))?;
        Ok(self.pos)
    }
}

impl ByteSource for RangeSource {
    fn len(&self) -> u64 {
        self.len
    }
}

/// The position a seek goes to from `pos` in `len` bytes.
fn position(to: SeekFrom, pos: u64, len: u64) -> io::Result<u64> {
    let to = match to {
        SeekFrom::Start(to) => Some(to),
        SeekFrom::End(delta) => len.checked_add_signed(delta),
        SeekFrom::Current(delta) => pos.checked_add_signed(delta),
    };
    to.ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "seek before the start"))
}

#[cfg(test)]
mod tests {
    use arl_testkit::StickTree;

    use super::*;

    fn numbers() -> Box<dyn ByteSource> {
        Box::new(Cursor::new((0..=255u8).collect::<Vec<u8>>()))
    }

    fn read_all(source: &mut dyn ByteSource) -> Vec<u8> {
        let mut data = Vec::new();
        source.read_to_end(&mut data).unwrap();
        data
    }

    #[test]
    fn range_reads_its_part_only() {
        let all = RangeSource::new(numbers());
        let mut part = all.range(10, 5);
        assert_eq!(part.len(), 5);
        assert_eq!(read_all(&mut part), [10, 11, 12, 13, 14]);
        let mut inner = part.range(2, 100);
        assert_eq!(inner.len(), 3);
        assert_eq!(read_all(&mut inner), [12, 13, 14]);
        assert!(all.range(300, 5).is_empty());
    }

    #[test]
    fn ranges_on_one_source_keep_their_own_position() {
        let all = RangeSource::new(numbers());
        let mut a = all.range(0, 100);
        let mut b = all.range(100, 100);
        let mut byte = [0u8; 1];
        a.read_exact(&mut byte).unwrap();
        b.read_exact(&mut byte).unwrap();
        a.read_exact(&mut byte).unwrap();
        assert_eq!(byte, [1]);
        b.read_exact(&mut byte).unwrap();
        assert_eq!(byte, [101]);
        let mut copy = b.clone();
        copy.read_exact(&mut byte).unwrap();
        assert_eq!(byte, [102]);
        b.read_exact(&mut byte).unwrap();
        assert_eq!(byte, [102]);
    }

    #[test]
    fn range_seeks_from_start_end_and_current() {
        let mut part = RangeSource::new(numbers()).range(50, 10);
        assert_eq!(part.seek(SeekFrom::End(-2)).unwrap(), 8);
        assert_eq!(read_all(&mut part), [58, 59]);
        assert_eq!(part.seek(SeekFrom::Current(-5)).unwrap(), 5);
        assert_eq!(part.seek(SeekFrom::Start(3)).unwrap(), 3);
        assert_eq!(read_all(&mut part).len(), 7);
        assert!(part.seek(SeekFrom::Current(-11)).is_err());
        part.seek(SeekFrom::Start(20)).unwrap();
        assert!(read_all(&mut part).is_empty());
    }

    #[test]
    fn file_source_reads_a_file_and_refuses_a_folder() {
        let stick = StickTree::new();
        let path = stick.add_file("Game.adf", b"disk");
        let mut file = FileSource::open(&path).unwrap();
        assert_eq!(file.len(), 4);
        assert_eq!(read_all(&mut file), b"disk");
        let mut byte = [0u8; 1];
        file.seek(SeekFrom::Start(1)).unwrap();
        file.read_exact(&mut byte).unwrap();
        assert_eq!(byte, *b"i");
        assert_eq!(file.seek(SeekFrom::Current(-2)).unwrap(), 0);
        file.read_exact(&mut byte).unwrap();
        assert_eq!(byte, *b"d");
        assert_eq!(file.seek(SeekFrom::End(-1)).unwrap(), 3);
        assert_eq!(read_all(&mut file), b"k");
        assert!(file.seek(SeekFrom::Current(-5)).is_err());
        let folder = FileSource::open(stick.root()).unwrap_err();
        assert_eq!(folder.kind(), io::ErrorKind::IsADirectory);
    }
}
