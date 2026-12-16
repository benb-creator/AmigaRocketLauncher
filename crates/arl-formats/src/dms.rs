//! DMS archives of floppy disks, decoded to an ADF in memory.
//!
//! A port of xDMS 1.3 by Andre Rodrigues de la Rocha, public domain, from its archive on Aminet:
//! https://aminet.net/util/arc/xDMS.lha (`src/pfile.c` for the file, `u_*.c` for the modes; DEEP
//! follows LZHUF by Haruyasu Yoshizaki, HEAVY the LZH decoder of LHA by Masaru Oki).

/// A DMS archive decoded to the ADF of its disk.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DmsImage {
    adf: Vec<u8>,
}

/// Why a DMS archive could not be decoded.
#[derive(Debug, thiserror::Error)]
pub enum DmsError {
    /// Protected by a password.
    #[error("the DMS archive is encrypted")]
    Encrypted,
    /// An FMS archive: files, not a disk.
    #[error("the DMS archive holds files, not a disk")]
    NotDisk,
    /// Not DMS, cut off, or a CRC or checksum does not match.
    #[error("damaged DMS archive: {0}")]
    Damaged(String),
}

impl DmsImage {
    /// Decodes the disk tracks of a DMS file; banner and FILE_ID.DIZ tracks are skipped.
    pub fn decode(file: &[u8]) -> Result<DmsImage, DmsError> {
        // A DMS track is one cylinder (both sides); an ADF has 80 of them.
        const CYLINDERS: usize = 80;
        // The buffer size of xDMS; real tracks have 11,264 bytes (22,528 on HD disks).
        const MAX_TRACK: usize = 32_000;
        let header = file
            .get(..56)
            .filter(|header| header.starts_with(b"DMS!"))
            .ok_or_else(|| DmsError::Damaged("no DMS header".into()))?;
        if word(header, 54) != crc16(&header[4..54]) {
            return Err(DmsError::Damaged("header CRC does not match".into()));
        }
        if word(header, 10) & 0x02 != 0 {
            return Err(DmsError::Encrypted);
        }
        if word(header, 50) == 7 {
            return Err(DmsError::NotDisk);
        }

        let mut decrunchers = Decrunchers::new();
        let mut adf = Vec::new();
        let mut present = [false; CYLINDERS];
        let mut rest = &file[56..];
        // Some archives end with text or zeros after the last track; xDMS stops there too.
        while let Some(head) = rest.get(..20).filter(|head| head.starts_with(b"TR")) {
            let number = usize::from(word(head, 2));
            if word(head, 18) != crc16(&head[..18]) {
                return Err(DmsError::Damaged(format!(
                    "track {number}: header CRC does not match"
                )));
            }
            // Packed length, length after the first stage, length after run-length decoding.
            let [packed_len, stage_len, len] = [6, 8, 10].map(|at| usize::from(word(head, at)));
            if packed_len.max(stage_len).max(len) > MAX_TRACK {
                return Err(DmsError::Damaged(format!("track {number} is too large")));
            }
            let packed = rest
                .get(20..20 + packed_len)
                .ok_or_else(|| DmsError::Damaged(format!("track {number} is cut off")))?;
            if word(head, 16) != crc16(packed) {
                return Err(DmsError::Damaged(format!(
                    "track {number}: data CRC does not match"
                )));
            }
            rest = &rest[20 + packed_len..];
            // Track 0xFFFF is the banner, 80 is FILE_ID.DIZ, and a track 0 of 1,024 bytes is a
            // fake bootblock with more advertising. xDMS does not unpack them, so they leave the
            // decrunchers' state alone.
            if number >= CYLINDERS || len <= 2048 {
                continue;
            }
            let mode = head[13];
            let track = decrunchers
                .unpack(mode, head[12], packed, stage_len, len)
                .ok_or_else(|| {
                    DmsError::Damaged(format!("track {number} (mode {mode}) does not unpack"))
                })?;
            let sum = track
                .iter()
                .fold(0u16, |sum, &b| sum.wrapping_add(u16::from(b)));
            if word(head, 14) != sum {
                return Err(DmsError::Damaged(format!(
                    "track {number}: checksum does not match"
                )));
            }
            if adf.is_empty() {
                adf = vec![0; CYLINDERS * len];
            }
            if adf.len() != CYLINDERS * len {
                return Err(DmsError::Damaged(format!(
                    "track {number} has {len} bytes, not {}",
                    adf.len() / CYLINDERS
                )));
            }
            adf[number * len..][..len].copy_from_slice(&track);
            present[number] = true;
        }
        if rest.starts_with(b"TR") {
            return Err(DmsError::Damaged("the last track header is cut off".into()));
        }
        if adf.is_empty() {
            return Err(DmsError::Damaged("no disk tracks".into()));
        }
        // The header names the lowest and highest track; tracks outside that range stay empty.
        let last = usize::from(word(header, 18)).min(CYLINDERS - 1);
        if let Some(missing) = (usize::from(word(header, 16))..=last).find(|&n| !present[n]) {
            return Err(DmsError::Damaged(format!("track {missing} is missing")));
        }
        Ok(DmsImage { adf })
    }

    pub fn adf(&self) -> &[u8] {
        &self.adf
    }

    pub fn into_adf(self) -> Vec<u8> {
        self.adf
    }
}

/// What the decrunchers keep from one track to the next unless a track's flag 1 is clear: a
/// text window that all modes share, a position in it per mode, and the tree of DEEP. The codes
/// of HEAVY are kept for the whole file.
struct Decrunchers {
    text: Vec<u8>,
    quick: u16,
    medium: u16,
    deep: u16,
    heavy: u16,
    deep_tree: Option<DeepTree>,
    heavy_codes: HeavyCodes,
}

impl Decrunchers {
    fn new() -> Decrunchers {
        let mut decrunchers = Decrunchers {
            text: vec![0; 0x4000],
            quick: 0,
            medium: 0,
            deep: 0,
            heavy: 0,
            deep_tree: None,
            heavy_codes: HeavyCodes {
                symbols: Huffman::new(510, 12),
                distances: Huffman::new(20, 8),
                last: 0,
            },
        };
        decrunchers.reset();
        decrunchers
    }

    fn reset(&mut self) {
        self.quick = 251;
        self.medium = 0x3fbe;
        self.deep = 0x3fc4;
        self.heavy = 0;
        self.deep_tree = None;
        // xDMS clears only this much of the window.
        self.text[..0x3fc8].fill(0);
    }

    /// Unpacks one track: modes 2 to 6 have a first stage, followed by run-length decoding
    /// (always in modes 2 to 4, by flag 4 in HEAVY). None when the data does not unpack, also
    /// when a stage gives fewer bytes than the next needs (xDMS reads on in its stale buffers).
    fn unpack(
        &mut self,
        mode: u8,
        flags: u8,
        packed: &[u8],
        stage_len: usize,
        len: usize,
    ) -> Option<Vec<u8>> {
        let track = match mode {
            0 => packed.get(..len).map(<[u8]>::to_vec),
            1 => Decrunchers::rle(packed, len),
            2 => Decrunchers::rle(&self.quick(packed, stage_len), len),
            3 => Decrunchers::rle(&self.medium(packed, stage_len), len),
            4 => Decrunchers::rle(&self.deep(packed, stage_len), len),
            5 | 6 => {
                let stage = self.heavy(packed, mode == 6, flags & 2 != 0, stage_len)?;
                if flags & 4 != 0 {
                    Decrunchers::rle(&stage, len)
                } else {
                    stage.get(..len).map(<[u8]>::to_vec)
                }
            }
            _ => None,
        };
        if flags & 1 == 0 {
            self.reset();
        }
        track
    }

    /// SIMPLE: 0x90 n b repeats b n times, 0x90 0xFF b hi lo repeats it hi·256+lo times, 0x90 0
    /// is a single 0x90.
    fn rle(input: &[u8], len: usize) -> Option<Vec<u8>> {
        let mut out = Vec::with_capacity(len);
        let mut input = input.iter().copied();
        while out.len() < len {
            let byte = input.next()?;
            if byte != 0x90 {
                out.push(byte);
                continue;
            }
            let count = input.next()?;
            if count == 0 {
                out.push(0x90);
                continue;
            }
            let byte = input.next()?;
            let count = if count == 0xff {
                usize::from(u16::from_be_bytes([input.next()?, input.next()?]))
            } else {
                usize::from(count)
            };
            if out.len() + count > len {
                return None;
            }
            out.resize(out.len() + count, byte);
        }
        Some(out)
    }

    /// QUICK: literals and matches of 2 to 5 bytes in a 256-byte window.
    fn quick(&mut self, packed: &[u8], len: usize) -> Vec<u8> {
        let mut bits = Bits::new(packed);
        let mut window = Window::new(&mut self.text, &mut self.quick, 0xff, len);
        while window.out.len() < len {
            if bits.read(1) == 1 {
                window.literal(bits.read(8) as u8);
            } else {
                let count = bits.read(2) as usize + 2;
                window.copy(bits.read(8) as u16, count);
            }
        }
        let out = window.finish(len);
        self.quick = self.quick.wrapping_add(5) & 0xff;
        out
    }

    /// MEDIUM: literals and matches of 3 to 66 bytes in a 16 KiB window.
    fn medium(&mut self, packed: &[u8], len: usize) -> Vec<u8> {
        let mut bits = Bits::new(packed);
        let mut window = Window::new(&mut self.text, &mut self.medium, 0x3fff, len);
        while window.out.len() < len {
            if bits.read(1) == 1 {
                window.literal(bits.read(8) as u8);
            } else {
                // The low byte of the length code starts the distance code.
                let first = bits.read(8);
                let length = bits.code(first);
                let distance = bits.code(u32::from(length & 0xff));
                window.copy(distance, usize::from(length >> 8) + 3);
            }
        }
        let out = window.finish(len);
        self.medium = self.medium.wrapping_add(66) & 0x3fff;
        out
    }

    /// DEEP: an adaptive Huffman code for literals and match lengths, matches in a 16 KiB window.
    fn deep(&mut self, packed: &[u8], len: usize) -> Vec<u8> {
        let mut bits = Bits::new(packed);
        let tree = self.deep_tree.get_or_insert_with(DeepTree::new);
        let mut window = Window::new(&mut self.text, &mut self.deep, 0x3fff, len);
        while window.out.len() < len {
            let symbol = tree.decode(&mut bits);
            if symbol < 256 {
                window.literal(symbol as u8);
            } else {
                let first = bits.read(8);
                window.copy(bits.code(first), usize::from(symbol) - 253);
            }
        }
        let out = window.finish(len);
        self.deep = self.deep.wrapping_add(60) & 0x3fff;
        out
    }

    /// HEAVY1 and HEAVY2: static Huffman codes for literals and match lengths and for the bit
    /// count of distances, in a 4 or 8 KiB window. A track can keep the codes of the one before.
    fn heavy(
        &mut self,
        packed: &[u8],
        heavy2: bool,
        read_codes: bool,
        len: usize,
    ) -> Option<Vec<u8>> {
        let (distances, mask) = if heavy2 { (15, 0x1fff) } else { (14, 0x0fff) };
        let mut bits = Bits::new(packed);
        let codes = &mut self.heavy_codes;
        if read_codes {
            codes.symbols.read(&mut bits, 510, 9, 5)?;
            codes.distances.read(&mut bits, distances, 5, 4)?;
        }
        let mut window = Window::new(&mut self.text, &mut self.heavy, mask, len);
        while window.out.len() < len {
            let symbol = codes.symbols.decode(&mut bits, 510)?;
            if symbol < 256 {
                window.literal(symbol as u8);
            } else {
                let distance = codes.distance(&mut bits, distances)?;
                window.copy(distance, usize::from(symbol) - 253);
            }
        }
        Some(window.finish(len))
    }
}

/// The output of a first stage, also written to the text window at the mode's position.
struct Window<'a> {
    text: &'a mut [u8],
    at: &'a mut u16,
    mask: u16,
    out: Vec<u8>,
}

impl<'a> Window<'a> {
    fn new(text: &'a mut [u8], at: &'a mut u16, mask: u16, len: usize) -> Window<'a> {
        // The last match may run up to 256 bytes past the end.
        let out = Vec::with_capacity(len + 256);
        Window {
            text,
            at,
            mask,
            out,
        }
    }

    fn literal(&mut self, byte: u8) {
        self.text[usize::from(*self.at & self.mask)] = byte;
        *self.at = self.at.wrapping_add(1);
        self.out.push(byte);
    }

    /// Repeats `count` bytes from `distance + 1` bytes back.
    fn copy(&mut self, distance: u16, count: usize) {
        let mut from = self.at.wrapping_sub(distance).wrapping_sub(1);
        for _ in 0..count {
            let byte = self.text[usize::from(from & self.mask)];
            self.literal(byte);
            from = from.wrapping_add(1);
        }
    }

    /// The output without what the last match wrote past `len`; the window keeps it, as in xDMS.
    fn finish(self, len: usize) -> Vec<u8> {
        let mut out = self.out;
        out.truncate(len);
        out
    }
}

/// Bits of a packed track, from the most significant bit of each byte. Past the end it reads
/// zeros: the decoders look ahead further than a track's last code.
struct Bits<'a> {
    input: &'a [u8],
    buffer: u64,
    count: u32,
}

impl<'a> Bits<'a> {
    fn new(input: &'a [u8]) -> Bits<'a> {
        Bits {
            input,
            buffer: 0,
            count: 0,
        }
    }

    /// The next `n` bits (at most 32), not consumed.
    fn peek(&mut self, n: u32) -> u32 {
        while self.count < 48 {
            let (&byte, rest) = self.input.split_first().unwrap_or((&0, &[]));
            self.input = rest;
            self.buffer = self.buffer << 8 | u64::from(byte);
            self.count += 8;
        }
        ((self.buffer >> (self.count - n)) & ((1 << n) - 1)) as u32
    }

    fn read(&mut self, n: u32) -> u32 {
        let bits = self.peek(n);
        self.count -= n;
        bits
    }

    /// A position code of MEDIUM and DEEP: the byte `first` selects the high byte and how many
    /// more bits complete the low byte.
    fn code(&mut self, first: u32) -> u16 {
        // xDMS's d_code and d_len (from LZHUF), built from their groups: (extra bits, codes);
        // a code with n extra bits takes 2^(8-n) entries.
        const CODES: [(u8, u32); 256] = {
            let groups = [(3, 1), (4, 3), (5, 8), (6, 12), (7, 24), (8, 16)];
            let mut table = [(0, 0); 256];
            let (mut group, mut code, mut at) = (0, 0, 0);
            while group < groups.len() {
                let (extra, count) = groups[group];
                let end = code + count;
                while code < end {
                    let mut n = 0;
                    while n < 1 << (8 - extra) {
                        table[at] = (code, extra);
                        at += 1;
                        n += 1;
                    }
                    code += 1;
                }
                group += 1;
            }
            table
        };
        let (high, extra) = CODES[first as usize];
        let low = ((first << extra) | self.read(extra)) & 0xff;
        u16::from(high) << 8 | low as u16
    }
}

/// The adaptive Huffman tree of DEEP (LZHUF): 256 literals and 58 match lengths, ordered by
/// how often they occurred so far.
struct DeepTree {
    freq: Vec<u16>,
    /// Parents of nodes, then positions of the symbols' leaves.
    parent: Vec<u16>,
    /// First child of a node (the second follows it), or symbol + `NODES` for a leaf.
    son: Vec<u16>,
}

impl DeepTree {
    const SYMBOLS: usize = 314;
    const NODES: usize = 2 * DeepTree::SYMBOLS - 1;
    const ROOT: usize = DeepTree::NODES - 1;

    fn new() -> DeepTree {
        const SYMBOLS: usize = DeepTree::SYMBOLS;
        const NODES: usize = DeepTree::NODES;
        let mut freq = vec![0; NODES + 1];
        let mut parent = vec![0; NODES + SYMBOLS];
        let mut son = vec![0; NODES];
        for symbol in 0..SYMBOLS {
            freq[symbol] = 1;
            son[symbol] = (symbol + NODES) as u16;
            parent[symbol + NODES] = symbol as u16;
        }
        for (node, child) in (SYMBOLS..NODES).zip((0..).step_by(2)) {
            freq[node] = freq[child] + freq[child + 1];
            son[node] = child as u16;
            parent[child] = node as u16;
            parent[child + 1] = node as u16;
        }
        // A sentinel that ends the search in `update`.
        freq[NODES] = 0xffff;
        parent[DeepTree::ROOT] = 0;
        DeepTree { freq, parent, son }
    }

    fn decode(&mut self, bits: &mut Bits) -> u16 {
        let mut node = usize::from(self.son[DeepTree::ROOT]);
        while node < DeepTree::NODES {
            node = usize::from(self.son[node + bits.read(1) as usize]);
        }
        let symbol = node - DeepTree::NODES;
        self.update(symbol);
        symbol as u16
    }

    /// Counts the symbol and moves nodes whose count passes the next ones up the order.
    fn update(&mut self, symbol: usize) {
        const NODES: usize = DeepTree::NODES;
        if self.freq[DeepTree::ROOT] == 0x8000 {
            self.rebuild();
        }
        let mut node = usize::from(self.parent[symbol + NODES]);
        loop {
            self.freq[node] += 1;
            let count = self.freq[node];
            if count > self.freq[node + 1] {
                let mut swap = node + 1;
                while count > self.freq[swap + 1] {
                    swap += 1;
                }
                self.freq[node] = self.freq[swap];
                self.freq[swap] = count;
                let child = usize::from(self.son[node]);
                self.parent[child] = swap as u16;
                if child < NODES {
                    self.parent[child + 1] = swap as u16;
                }
                let other = usize::from(self.son[swap]);
                self.son[swap] = child as u16;
                self.parent[other] = node as u16;
                if other < NODES {
                    self.parent[other + 1] = node as u16;
                }
                self.son[node] = other as u16;
                node = swap;
            }
            node = usize::from(self.parent[node]);
            if node == 0 {
                break;
            }
        }
    }

    /// Halves the counts and builds the tree anew from the leaves.
    fn rebuild(&mut self) {
        const NODES: usize = DeepTree::NODES;
        let mut leaves = 0;
        for node in 0..NODES {
            if usize::from(self.son[node]) >= NODES {
                self.freq[leaves] = self.freq[node].div_ceil(2);
                self.son[leaves] = self.son[node];
                leaves += 1;
            }
        }
        for (node, child) in (DeepTree::SYMBOLS..NODES).zip((0..).step_by(2)) {
            let count = self.freq[child] + self.freq[child + 1];
            self.freq[node] = count;
            let mut at = node - 1;
            while count < self.freq[at] {
                at -= 1;
            }
            at += 1;
            self.freq.copy_within(at..node, at + 1);
            self.freq[at] = count;
            self.son.copy_within(at..node, at + 1);
            self.son[at] = child as u16;
        }
        for node in 0..NODES {
            let child = usize::from(self.son[node]);
            self.parent[child] = node as u16;
            if child < NODES {
                self.parent[child + 1] = node as u16;
            }
        }
    }
}

/// The codes of HEAVY and the last distance, which a code can repeat.
struct HeavyCodes {
    symbols: Huffman,
    distances: Huffman,
    last: u16,
}

impl HeavyCodes {
    /// A match distance: a code for its bit count, then the bits below the leading 1. The last
    /// code repeats the previous distance.
    fn distance(&mut self, bits: &mut Bits, distances: usize) -> Option<u16> {
        let code = self.distances.decode(bits, distances)?;
        if usize::from(code) != distances - 1 {
            self.last = if code > 0 {
                let n = u32::from(code) - 1;
                (bits.read(n) | 1 << n) as u16
            } else {
                0
            };
        }
        Some(self.last)
    }
}

/// A static Huffman code of HEAVY: code lengths, a table for codes up to `bits` bits and a
/// tree below the table for longer ones.
struct Huffman {
    lens: Vec<u8>,
    table: Vec<u16>,
    left: Vec<u16>,
    right: Vec<u16>,
    bits: u32,
}

impl Huffman {
    fn new(symbols: usize, bits: u32) -> Huffman {
        Huffman {
            lens: vec![0; symbols],
            table: vec![0; 1 << bits],
            left: vec![0; 2 * symbols - 1],
            right: vec![0; 2 * symbols - 1],
            bits,
        }
    }

    /// Reads the code: the number of lengths (`count_bits`), then each length (`len_bits`);
    /// a number of 0 is followed by the one symbol that every code means.
    fn read(
        &mut self,
        bits: &mut Bits,
        symbols: usize,
        count_bits: u32,
        len_bits: u32,
    ) -> Option<()> {
        let count = bits.read(count_bits) as usize;
        if count > 0 {
            for len in self.lens.get_mut(..count)? {
                *len = bits.read(len_bits) as u8;
            }
            self.lens[count.min(symbols)..symbols].fill(0);
            return self.build(symbols);
        }
        let symbol = bits.read(count_bits);
        if symbol as usize >= symbols {
            return None;
        }
        self.lens[..symbols].fill(0);
        self.table.fill(symbol as u16);
        Some(())
    }

    /// Builds table and tree from the lengths; None when they are not a complete code.
    fn build(&mut self, symbols: usize) -> Option<()> {
        let size = self.table.len();
        let mut walk = TableWalk {
            lens: &self.lens[..symbols],
            table: &mut self.table,
            left: &mut self.left,
            right: &mut self.right,
            nodes: symbols,
            next: 0,
            len: 1,
            depth: 1,
            max_depth: self.bits + 1,
            step: size / 2,
            filled: 0,
        };
        walk.node()?;
        walk.node()?;
        (walk.filled == size).then_some(())
    }

    /// The next symbol, below `symbols`.
    fn decode(&self, bits: &mut Bits, symbols: usize) -> Option<u16> {
        let mut symbol = self.table[bits.peek(self.bits) as usize];
        if usize::from(symbol) < symbols {
            bits.read(u32::from(self.lens[usize::from(symbol)]));
            return Some(symbol);
        }
        bits.read(self.bits);
        let path = bits.peek(16);
        let mut mask = 0x8000;
        // No code is longer than 32 bits; a longer path means tables of two builds were mixed.
        for _ in self.bits..32 {
            let node = usize::from(symbol);
            symbol = if path & mask != 0 {
                self.right[node]
            } else {
                self.left[node]
            };
            mask >>= 1;
            if usize::from(symbol) < symbols {
                let len = u32::from(self.lens[usize::from(symbol)]);
                bits.read(len.saturating_sub(self.bits));
                return Some(symbol);
            }
        }
        None
    }
}

/// LHA's make_table as xDMS has it: a depth-first walk of the code tree that gives codes in the
/// order of length, then symbol. Codes up to the table's bits fill table entries; longer ones get
/// tree nodes below an entry.
struct TableWalk<'a> {
    lens: &'a [u8],
    table: &'a mut [u16],
    left: &'a mut [u16],
    right: &'a mut [u16],
    /// The next free node; nodes are numbered after the symbols.
    nodes: usize,
    /// The next symbol to look at for a code of length `len`.
    next: usize,
    len: u32,
    depth: u32,
    max_depth: u32,
    /// Table entries a code of length `len` takes.
    step: usize,
    filled: usize,
}

impl TableWalk<'_> {
    /// The subtree at the current depth: a symbol or a node; None when the lengths are not a
    /// complete code.
    fn node(&mut self) -> Option<u16> {
        if self.len == self.depth {
            while let Some(&len) = self.lens.get(self.next) {
                let symbol = self.next;
                self.next += 1;
                if u32::from(len) == self.len {
                    let start = self.filled;
                    self.filled += self.step;
                    self.table.get_mut(start..self.filled)?.fill(symbol as u16);
                    return Some(symbol as u16);
                }
            }
            self.next = 0;
            self.len += 1;
            self.step >>= 1;
        }
        self.depth += 1;
        let mut node = 0;
        if self.depth < self.max_depth {
            self.node()?;
            self.node()?;
        } else if self.depth > 32 {
            return None;
        } else {
            node = self.nodes;
            self.nodes += 1;
            if node >= 2 * self.lens.len() - 1 {
                return None;
            }
            self.left[node] = self.node()?;
            self.right[node] = self.node()?;
            if self.depth == self.max_depth {
                *self.table.get_mut(self.filled)? = node as u16;
                self.filled += 1;
            }
        }
        self.depth -= 1;
        Some(node as u16)
    }
}

fn word(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]])
}

/// CRC-16 (polynomial 0xA001 reflected, start 0) of DMS headers and packed tracks.
fn crc16(bytes: &[u8]) -> u16 {
    const TABLE: [u16; 256] = {
        let mut table = [0; 256];
        let mut byte = 0;
        while byte < 256 {
            let mut crc = byte as u16;
            let mut bit = 0;
            while bit < 8 {
                crc = if crc & 1 != 0 {
                    crc >> 1 ^ 0xA001
                } else {
                    crc >> 1
                };
                bit += 1;
            }
            table[byte] = crc;
            byte += 1;
        }
        table
    };
    bytes.iter().fold(0, |crc, &b| {
        TABLE[usize::from((crc ^ u16::from(b)) & 0xff)] ^ crc >> 8
    })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use arl_testkit::{AdfBuilder, DmsBuilder};
    use sha1::{Digest, Sha1};

    use super::*;

    const TRACK: usize = 11_264;

    /// A DD disk with 40 empty and 40 noisy cylinders, so the builder writes SIMPLE and NOCOMP
    /// tracks.
    fn mixed_disk() -> Vec<u8> {
        let mut adf = AdfBuilder::new().trackloader().seed(4).build();
        let empty = AdfBuilder::new().bootable().volume("Mixed").build();
        adf[..TRACK * 40].copy_from_slice(&empty[..TRACK * 40]);
        adf
    }

    fn decode(file: &[u8]) -> Result<Vec<u8>, DmsError> {
        DmsImage::decode(file).map(DmsImage::into_adf)
    }

    #[test]
    fn builder_archives_decode_to_the_same_adf() {
        let adf = mixed_disk();
        assert!(decode(&DmsBuilder::new(&adf).build()).unwrap() == adf);
        assert!(decode(&DmsBuilder::new(&adf).stored().build()).unwrap() == adf);

        let hd = AdfBuilder::new().hd().seed(9).build();
        let file = DmsBuilder::new(&hd)
            .banner("Packed by nobody\n")
            .file_id("A synthetic disk\n")
            .build();
        assert!(decode(&file).unwrap() == hd);
    }

    #[test]
    fn runs_of_every_length_and_0x90_bytes_survive() {
        let mut adf = AdfBuilder::new().seed(2).build();
        let mut at = 0;
        for run in [1, 2, 3, 4, 5, 253, 254, 255, 256, 1000, TRACK] {
            for byte in [0x90, 0x41] {
                adf[at..at + run].fill(byte);
                at += run;
            }
        }
        assert!(decode(&DmsBuilder::new(&adf).build()).unwrap() == adf);
    }

    #[test]
    fn encrypted_archive_is_refused() {
        let adf = AdfBuilder::new().bootable().build();
        let file = DmsBuilder::new(&adf).password("amiga").build();
        assert!(matches!(decode(&file), Err(DmsError::Encrypted)));
    }

    #[test]
    fn fms_archive_is_not_a_disk() {
        let mut file = DmsBuilder::new(&AdfBuilder::new().build()).build();
        file[50..52].copy_from_slice(&7u16.to_be_bytes());
        let crc = crc16(&file[4..54]);
        file[54..56].copy_from_slice(&crc.to_be_bytes());
        assert!(matches!(decode(&file), Err(DmsError::NotDisk)));
    }

    #[test]
    fn damaged_archives_are_refused() {
        let file = DmsBuilder::new(&mixed_disk()).stored().build();
        let first = 56;
        let second = first + 20 + TRACK;
        let mut header_crc = file.clone();
        header_crc[12] ^= 1;
        let mut track_header_crc = file.clone();
        track_header_crc[first + 10] ^= 1;
        let mut data_crc = file.clone();
        data_crc[second + 20 + 100] ^= 1;
        // The checksum of the unpacked data is wrong, the CRCs are right.
        let mut checksum = file.clone();
        checksum[second + 14] ^= 1;
        let crc = crc16(&checksum[second..second + 18]);
        checksum[second + 18..second + 20].copy_from_slice(&crc.to_be_bytes());
        let cases = [
            (
                "not DMS",
                b"PK\x03\x04 not a DMS file at all, but long enough".repeat(2),
            ),
            ("header CRC", header_crc),
            ("track header CRC", track_header_crc),
            ("data CRC", data_crc),
            ("checksum", checksum),
            ("cut in a track", file[..second + 20 + 500].to_vec()),
            ("cut in a track header", file[..second + 10].to_vec()),
            ("tracks missing", file[..second + 20 + TRACK].to_vec()),
            ("no tracks", file[..56].to_vec()),
        ];
        for (case, file) in cases {
            assert!(matches!(decode(&file), Err(DmsError::Damaged(_))), "{case}");
        }
    }

    #[test]
    fn text_after_the_last_track_is_ignored() {
        let adf = mixed_disk();
        let mut file = DmsBuilder::new(&adf).build();
        file.extend_from_slice(b"Uploaded to a mailbox in 1994\0\0\0\0");
        assert!(decode(&file).unwrap() == adf);
    }

    #[test]
    fn position_codes_are_those_of_xdms() {
        // Entries of d_code and d_len in xDMS's tables.c at the edges of each group.
        let cases = [
            (0x00, 0x00, 3),
            (0x1F, 0x00, 3),
            (0x20, 0x01, 4),
            (0x4F, 0x03, 4),
            (0x50, 0x04, 5),
            (0x8F, 0x0B, 5),
            (0x90, 0x0C, 6),
            (0xBF, 0x17, 6),
            (0xC0, 0x18, 7),
            (0xEF, 0x2F, 7),
            (0xF0, 0x30, 8),
            (0xFF, 0x3F, 8),
        ];
        for (first, high, extra) in cases {
            // Extra bits all 1: the low byte is `first` shifted left, filled with ones.
            let mut bits = Bits::new(&[0xFF; 4]);
            let low = ((first << extra) | ((1 << extra) - 1)) & 0xFF;
            assert_eq!(bits.code(first), high << 8 | low as u16, "{first:#x}");
            assert_eq!(bits.read(32 - extra), (1 << (32 - extra)) - 1);
        }
    }

    /// DMS files of the `ancient` project (BSD-2-Clause; https://github.com/temisu/ancient,
    /// `testing/test_files`): one disk with "Alice in Wonderland" (public domain) in every mode,
    /// made with DMS 1.02 to 1.51. Each file is skipped when absent.
    #[test]
    fn real_archives_decode_as_xdms_does() {
        let folder = std::env::var_os("ARL_FIXTURES")
            .map_or_else(
                || PathBuf::from("/workspace/arl-cache/fixtures"),
                PathBuf::from,
            )
            .join("dms");
        let read = |name: &str| std::fs::read(folder.join(name)).ok();
        let Some(adf) = read("test_C1.adf") else {
            eprintln!("skipped: no DMS fixtures in {}", folder.display());
            return;
        };
        for mode in [
            "none", "simple", "quick", "medium", "deep", "heavy1", "heavy2",
        ] {
            if let Some(file) = read(&format!("test_C1_{mode}.dms")) {
                let image =
                    DmsImage::decode(&file).unwrap_or_else(|error| panic!("{mode}: {error}"));
                assert!(image.adf() == adf, "{mode} decodes to another ADF");
            }
        }
        // An HD disk in HEAVY2 whose tracks keep the codes and window of the track before; the
        // SHA-1 of what xDMS 1.3 writes.
        if let Some(file) = read("test_C1_ext.dms") {
            let image = DmsImage::decode(&file).unwrap();
            assert_eq!(image.adf().len(), 1_802_240);
            let sha1 = Sha1::digest(image.adf());
            let hex: String = sha1.iter().map(|b| format!("{b:02x}")).collect();
            assert_eq!(hex, "03d660c055b1c6d9f34b2ed92720875180dd393b");
        }
        if let Some(file) = read("test_C1_heavy2_pwd.dms") {
            assert!(matches!(DmsImage::decode(&file), Err(DmsError::Encrypted)));
        }
    }
}
