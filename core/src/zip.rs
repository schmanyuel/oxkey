//! Minimal zip reader for 1PUX exports: stored and deflated members, no encryption, no Zip64.
//! Every offset and size comes from the file, so all access is bounds-checked.

use std::io::Read;

use flate2::read::DeflateDecoder;

use crate::error::VaultError;

/// Largest member read into memory.
const MAX_MEMBER: u64 = 256 << 20;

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

/// The content of the member called `name`, or `None` when the archive has no such member.
pub(crate) fn read_member(archive: &[u8], name: &str) -> Result<Option<Vec<u8>>, VaultError> {
    let eocd = (archive.len().saturating_sub(22 + 65_535)..=archive.len().saturating_sub(22))
        .rev()
        .find(|&i| u32_at(archive, i) == Some(0x0605_4b50))
        .ok_or_else(broken)?;
    let count = u16_at(archive, eocd + 10).ok_or_else(broken)?;
    let size = u32_at(archive, eocd + 12).ok_or_else(broken)?;
    let offset = u32_at(archive, eocd + 16).ok_or_else(broken)?;
    if count == 0xFFFF || size == 0xFFFF_FFFF || offset == 0xFFFF_FFFF {
        return Err(fail("The export is too large."));
    }
    let directory = (offset as usize)
        .checked_add(size as usize)
        .and_then(|end| archive.get(offset as usize..end))
        .ok_or_else(broken)?;

    let mut at = 0;
    for _ in 0..count {
        let field16 = |o: usize| u16_at(directory, at + o).ok_or_else(broken);
        let field32 = |o: usize| u32_at(directory, at + o).ok_or_else(broken);
        if field32(0)? != 0x0201_4b50 {
            return Err(broken());
        }
        let (flags, method) = (field16(8)?, field16(10)?);
        let (compressed, uncompressed) = (field32(20)?, field32(24)?);
        let (name_len, extra_len, comment_len) = (
            field16(28)? as usize,
            field16(30)? as usize,
            field16(32)? as usize,
        );
        let local = field32(42)? as usize;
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
        if u64::from(uncompressed) > MAX_MEMBER {
            return Err(fail("The export is too large."));
        }
        // the local header's name and extra lengths can differ from the central ones
        if u32_at(archive, local) != Some(0x0403_4b50) {
            return Err(broken());
        }
        let start = u16_at(archive, local + 26)
            .zip(u16_at(archive, local + 28))
            .and_then(|(n, e)| local.checked_add(30 + usize::from(n) + usize::from(e)))
            .ok_or_else(broken)?;
        let data = start
            .checked_add(compressed as usize)
            .and_then(|end| archive.get(start..end))
            .ok_or_else(broken)?;

        let mut out = Vec::new();
        if method == 0 {
            out.extend_from_slice(data);
        } else {
            DeflateDecoder::new(data)
                .take(u64::from(uncompressed) + 1)
                .read_to_end(&mut out)
                .map_err(|_| broken())?;
        }
        // ponytail: no CRC check, inflate and JSON parsing catch corruption; add a crc32fast
        // check if a corrupt export ever slips through
        if out.len() != uncompressed as usize {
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
        let fields = |extra: &[u8]| {
            let mut f = Vec::new();
            f.extend(m.flags.to_le_bytes());
            f.extend(method.to_le_bytes());
            f.extend([0u8; 4]); // time, date
            f.extend([0u8; 4]); // crc
            f.extend((packed.len() as u32).to_le_bytes());
            f.extend(size.to_le_bytes());
            f.extend((m.name.len() as u16).to_le_bytes());
            f.extend(extra);
            f
        };
        let offset = out.len() as u32;
        out.extend(0x0403_4b50u32.to_le_bytes());
        out.extend([20, 0]);
        out.extend(fields(&[0, 0]));
        out.extend(m.name.as_bytes());
        out.extend(&packed);

        directory.extend(0x0201_4b50u32.to_le_bytes());
        directory.extend([20, 0, 20, 0]);
        directory.extend(fields(&[0, 0, 0, 0, 0, 0])); // extra, comment, disk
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
    use super::*;

    #[test]
    fn reads_stored_and_deflated_members() {
        let zip = archive(&[
            ("files/a.png", &[1, 2, 3], false),
            ("export.data", b"{\"x\":1}", true),
        ]);
        assert_eq!(
            read_member(&zip, "export.data").unwrap(),
            Some(b"{\"x\":1}".to_vec())
        );
        assert_eq!(
            read_member(&zip, "files/a.png").unwrap(),
            Some(vec![1, 2, 3])
        );
        assert_eq!(read_member(&zip, "missing").unwrap(), None);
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
                    read_member(zip, "m"),
                    Err(VaultError::InvalidOperation { .. })
                ),
                "case {i}"
            );
        }
        assert!(read_member(&good, "m").is_ok());
    }
}
