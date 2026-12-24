//! The icon of viberdb.exe (Explorer, the task bar, the Task Manager): a resource file (`.res`) made from
//! an `.ico` with the icon group 1 and one icon resource per image. build.rs writes it for an MSVC
//! target and hands it to the linker, which takes `.res` files itself: no resource compiler, no crate.
//! The format: an empty first entry, then per resource a header (size of the data, size of the header,
//! the type and the name as ordinals, the flags and the language) and the data, both on 4 bytes.

/// RT_ICON and RT_GROUP_ICON.
const RT_ICON: u16 = 3;
const RT_GROUP_ICON: u16 = 14;
/// MOVEABLE | PURE | DISCARDABLE, as resource compilers write for icons.
const FLAGS: u16 = 0x1030;
/// English (United States), the language of the resources.
const LANGUAGE: u16 = 0x0409;

fn entry(out: &mut Vec<u8>, kind: u16, id: u16, data: &[u8]) {
    let header = [
        u32::try_from(data.len()).unwrap_or(u32::MAX).to_le_bytes(),
        32u32.to_le_bytes(),
        [0xFF, 0xFF, kind.to_le_bytes()[0], kind.to_le_bytes()[1]],
        [0xFF, 0xFF, id.to_le_bytes()[0], id.to_le_bytes()[1]],
        0u32.to_le_bytes(),
        [FLAGS.to_le_bytes()[0], FLAGS.to_le_bytes()[1], LANGUAGE.to_le_bytes()[0], LANGUAGE.to_le_bytes()[1]],
        0u32.to_le_bytes(),
        0u32.to_le_bytes(),
    ];
    out.extend(header.iter().flatten());
    out.extend_from_slice(data);
    while !out.len().is_multiple_of(4) {
        out.push(0);
    }
}

fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes([*b.get(at)?, *b.get(at + 1)?]))
}

fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes([*b.get(at)?, *b.get(at + 1)?, *b.get(at + 2)?, *b.get(at + 3)?]))
}

/// The `.res` of an `.ico` file; None when it is not one.
pub fn res_of_ico(ico: &[u8]) -> Option<Vec<u8>> {
    if u16_at(ico, 0)? != 0 || u16_at(ico, 2)? != 1 {
        return None;
    }
    let count = u16_at(ico, 4)?;
    let mut out = Vec::new();
    // the empty entry every .res starts with
    out.extend_from_slice(&[0, 0, 0, 0, 32, 0, 0, 0, 0xFF, 0xFF, 0, 0, 0xFF, 0xFF, 0, 0]);
    out.extend_from_slice(&[0; 16]);
    let mut group = Vec::new();
    group.extend_from_slice(&[0, 0, 1, 0]);
    group.extend_from_slice(&count.to_le_bytes());
    for i in 0..count {
        let at = 6 + 16 * usize::from(i);
        let dir = ico.get(at..at + 16)?;
        let size = u32_at(dir, 8)?;
        let offset = usize::try_from(u32_at(dir, 12)?).ok()?;
        let image = ico.get(offset..offset + usize::try_from(size).ok()?)?;
        let id = i + 1;
        entry(&mut out, RT_ICON, id, image);
        // a directory entry of the group: the first 12 bytes of the .ico entry, then the id
        group.extend_from_slice(&dir[..12]);
        group.extend_from_slice(&id.to_le_bytes());
    }
    entry(&mut out, RT_GROUP_ICON, 1, &group);
    Some(out)
}
