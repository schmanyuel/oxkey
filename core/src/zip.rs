//! Minimal zip reader for 1PUX exports: stored and deflated members, no encryption, no Zip64.
//! Every offset and size comes from the file, so all access is bounds-checked.

use std::io::{Read, Seek, SeekFrom};

use flate2::read::DeflateDecoder;

use crate::error::VaultError;

/// Largest member, or central directory, read into memory.
const MAX_MEMBER: u64 = 256 << 20;

/// The end-of-central-directory record is 22 bytes plus a comment of at most 65 535.
const MAX_EOCD: u64 = 22 + 65_535;

fn fail(message: &str) -> VaultError {
    VaultError::InvalidOperation {
        message: message.into(),
    }
}

fn broken() -> VaultError {
    fail("The file is not a valid zip archive.")
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(
        b.get(at..at.checked_add(2)?)?.try_into().ok()?,
    ))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(
        b.get(at..at.checked_add(4)?)?.try_into().ok()?,
    ))
}

/// Exactly `len` bytes from `at`; the caller has checked that they lie inside the file.
fn read_at<R: Read + Seek>(file: &mut R, at: u64, len: u64) -> Result<Vec<u8>, VaultError> {
    file.seek(SeekFrom::Start(at)).map_err(|_| broken())?;
    let mut out = Vec::new();
    file.take(len).read_to_end(&mut out).map_err(|_| broken())?;
    if out.len() as u64 != len {
        return Err(broken());
    }
    Ok(out)
}

/// The content of the member called `name`, or `None` when the archive has no such member.
/// Reads only the end record, the central directory and the one member, never the whole file.
pub(crate) fn read_member<R: Read + Seek>(
    file: &mut R,
    name: &str,
) -> Result<Option<Vec<u8>>, VaultError> {
    let file_len = file.seek(SeekFrom::End(0)).map_err(|_| broken())?;
    let tail_start = file_len.saturating_sub(MAX_EOCD);
    let tail = read_at(file, tail_start, file_len - tail_start)?;
    let eocd = (0..=tail.len().saturating_sub(22))
        .rev()
        .find(|&i| u32_at(&tail, i) == Some(0x0605_4b50))
        .ok_or_else(broken)?;
    let count = u16_at(&tail, eocd + 10).ok_or_else(broken)?;
    let size = u32_at(&tail, eocd + 12).ok_or_else(broken)?;
    let offset = u32_at(&tail, eocd + 16).ok_or_else(broken)?;
    if count == 0xFFFF || size == 0xFFFF_FFFF || offset == 0xFFFF_FFFF {
        return Err(fail("The export is too large."));
    }
    let (size, offset) = (u64::from(size), u64::from(offset));
    if size > MAX_MEMBER || offset.checked_add(size).is_none_or(|end| end > file_len) {
        return Err(broken());
    }
    let directory = read_at(file, offset, size)?;

    let mut at = 0usize;
    for _ in 0..count {
        let field16 = |o: usize| u16_at(&directory, at + o).ok_or_else(broken);
        let field32 = |o: usize| u32_at(&directory, at + o).ok_or_else(broken);
        if field32(0)? != 0x0201_4b50 {
            return Err(broken());
        }
        let (flags, method) = (field16(8)?, field16(10)?);
        let (compressed, uncompressed) = (u64::from(field32(20)?), u64::from(field32(24)?));
        let (name_len, extra_len, comment_len) = (
            usize::from(field16(28)?),
            usize::from(field16(30)?),
            usize::from(field16(32)?),
        );
        let local = u64::from(field32(42)?);
        let entry_name = directory
            .get(at + 46..at + 46 + name_len)
            .ok_or_else(broken)?;
        at += 46 + name_len + extra_len + comment_len;
        if entry_name != name.as_bytes() {
            continue;
        }

        if flags & 1 != 0 {
            return Err(fail("The export is encrypted."));
        }
        if method != 0 && method != 8 {
            return Err(fail("The export uses an unsupported compression method."));
        }
        if uncompressed > MAX_MEMBER || compressed > MAX_MEMBER {
            return Err(fail("The export is too large."));
        }
        // the local header's name and extra lengths can differ from the central ones
        let header = read_at(file, local, 30)?;
        if u32_at(&header, 0) != Some(0x0403_4b50) {
            return Err(broken());
        }
        let start = u16_at(&header, 26)
            .zip(u16_at(&header, 28))
            .and_then(|(n, e)| local.checked_add(30 + u64::from(n) + u64::from(e)))
            .ok_or_else(broken)?;
        if start
            .checked_add(compressed)
            .is_none_or(|end| end > file_len)
        {
            return Err(broken());
        }
        let data = read_at(file, start, compressed)?;

        let mut out = Vec::new();
        if method == 0 {
            out = data;
        } else {
            DeflateDecoder::new(data.as_slice())
                .take(uncompressed + 1)
                .read_to_end(&mut out)
                .map_err(|_| broken())?;
        }
        // ponytail: no CRC check, inflate and JSON parsing catch corruption; add a crc32fast
        // check if a corrupt export ever slips through
        if out.len() as u64 != uncompressed {
            return Err(broken());
        }
        return Ok(Some(out));
    }
    Ok(None)
}

#[cfg(test)]
pub(crate) struct Member<'a> {
    pub name: &'a str,
    pub data: &'a [u8],
    pub deflate: bool,
    pub flags: u16,
    pub method: Option<u16>,
    pub declared_size: Option<u32>,
    /// Extra field of the local header; the central one stays empty.
    pub local_extra: &'a [u8],
    /// Flag bit 3: local CRC and sizes are 0, a data descriptor follows the data.
    pub descriptor: bool,
}

/// A zip archive of `(name, bytes, deflate)` members. CRCs are 0; the reader does not check them.
#[cfg(test)]
pub(crate) fn archive(members: &[(&str, &[u8], bool)]) -> Vec<u8> {
    let members: Vec<_> = members
        .iter()
        .map(|&(name, data, deflate)| Member {
            name,
            data,
            deflate,
            flags: 0,
            method: None,
            declared_size: None,
            local_extra: &[],
            descriptor: false,
        })
        .collect();
    archive_with(&members)
}

/// Like `archive`, with the header fields tests need to get wrong.
#[cfg(test)]
pub(crate) fn archive_with(members: &[Member]) -> Vec<u8> {
    use flate2::{write::DeflateEncoder, Compression};
    use std::io::Write;

    let mut out = Vec::new();
    let mut directory = Vec::new();
    for m in members {
        let packed = if m.deflate {
            let mut e = DeflateEncoder::new(Vec::new(), Compression::default());
            e.write_all(m.data).unwrap();
            e.finish().unwrap()
        } else {
            m.data.to_vec()
        };
        let method = m.method.unwrap_or(if m.deflate { 8 } else { 0 });
        let size = m.declared_size.unwrap_or(m.data.len() as u32);
        let flags = m.flags | if m.descriptor { 8 } else { 0 };
        let fields = |extra: &[u8], local: bool| {
            let sizes_in_descriptor = local && m.descriptor;
            let mut f = Vec::new();
            f.extend(flags.to_le_bytes());
            f.extend(method.to_le_bytes());
            f.extend([0u8; 4]); // time, date
            f.extend([0u8; 4]); // crc
            let (packed_len, size) = if sizes_in_descriptor {
                (0, 0)
            } else {
                (packed.len() as u32, size)
            };
            f.extend(packed_len.to_le_bytes());
            f.extend(size.to_le_bytes());
            f.extend((m.name.len() as u16).to_le_bytes());
            f.extend(extra);
            f
        };
        let offset = out.len() as u32;
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend([20, 0]);
        out.extend(fields(&(m.local_extra.len() as u16).to_le_bytes(), true));
        out.extend(m.name.as_bytes());
        out.extend(m.local_extra);
        out.extend(&packed);
        if m.descriptor {
            out.extend(0x0807_4b50u32.to_le_bytes());
            out.extend([0u8; 4]); // crc
            out.extend((packed.len() as u32).to_le_bytes());
            out.extend(size.to_le_bytes());
        }

        directory.extend(0x0201_4b50u32.to_le_bytes());
        directory.extend([20, 0, 20, 0]);
        directory.extend(fields(&[0, 0, 0, 0, 0, 0], false)); // extra, comment, disk
        directory.extend([0u8; 6]); // internal and external attributes
        directory.extend(offset.to_le_bytes());
        directory.extend(m.name.as_bytes());
    }
    let dir_offset = out.len() as u32;
    out.extend(&directory);
    out.extend(0x0605_4b50u32.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend((members.len() as u16).to_le_bytes());
    out.extend((members.len() as u16).to_le_bytes());
    out.extend((directory.len() as u32).to_le_bytes());
    out.extend(dir_offset.to_le_bytes());
    out.extend([0u8; 2]);
    out
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use super::*;

    #[test]
    fn reads_stored_and_deflated_members() {
        let zip = archive(&[
            ("files/a.png", &[1, 2, 3], false),
            ("export.data", b"{\"x\":1}", true),
        ]);
        assert_eq!(
            read_member(&mut Cursor::new(&zip), "export.data").unwrap(),
            Some(b"{\"x\":1}".to_vec())
        );
        assert_eq!(
            read_member(&mut Cursor::new(&zip), "files/a.png").unwrap(),
            Some(vec![1, 2, 3])
        );
        assert_eq!(
            read_member(&mut Cursor::new(&zip), "missing").unwrap(),
            None
        );
    }

    #[test]
    fn rejects_broken_archives() {
        let member = |flags, method, declared_size| Member {
            name: "m",
            data: b"hello world",
            deflate: true,
            flags,
            method,
            declared_size,
            local_extra: &[],
            descriptor: false,
        };
        let good = archive(&[("m", b"hello world", true)]);
        let cases = [
            vec![],
            b"PK\x03\x04garbage".to_vec(),
            good[..good.len() - 10].to_vec(),
            archive_with(&[member(1, None, None)]),
            archive_with(&[member(0, Some(12), None)]),
            archive_with(&[member(0, None, Some(3))]),
        ];
        for (i, zip) in cases.iter().enumerate() {
            assert!(
                matches!(
                    read_member(&mut Cursor::new(zip), "m"),
                    Err(VaultError::InvalidOperation { .. })
                ),
                "case {i}"
            );
        }
        assert!(read_member(&mut Cursor::new(&good), "m").is_ok());
    }

    #[test]
    fn reads_members_with_real_world_headers() {
        let member = |deflate, local_extra, descriptor| Member {
            name: "m",
            data: b"hello world",
            deflate,
            flags: 0,
            method: None,
            declared_size: None,
            local_extra,
            descriptor,
        };
        let wanted = Some(b"hello world".to_vec());
        for (i, m) in [
            member(true, b"UT\x05\x00\x01\x02\x03\x04\x05", false),
            member(false, b"xxxxxxxx", false),
            member(true, &[], true),
            member(false, &[], true),
        ]
        .iter()
        .enumerate()
        {
            let zip = archive_with(std::slice::from_ref(m));
            assert_eq!(
                read_member(&mut Cursor::new(&zip), "m").unwrap(),
                wanted,
                "case {i}"
            );
        }
    }
}
