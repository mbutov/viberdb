//! The resource file of the icon of viberdb.exe (build-support/winres.rs), checked anywhere: Windows
//! shows the icon group 1, its images are the images of assets/viberdb.ico.

#[path = "../build-support/winres.rs"]
mod winres;

fn u16_at(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}

fn u32_at(b: &[u8], at: usize) -> usize {
    u32::from_le_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]]) as usize
}

/// (type, id, data) of every entry of a .res file after the empty first one.
fn entries(res: &[u8]) -> Vec<(u16, u16, Vec<u8>)> {
    let mut out = Vec::new();
    let mut at = 32;
    while at < res.len() {
        let (size, header) = (u32_at(res, at), u32_at(res, at + 4));
        assert_eq!(header, 32, "ordinal type and name");
        assert_eq!((u16_at(res, at + 8), u16_at(res, at + 12)), (0xFFFF, 0xFFFF));
        out.push((u16_at(res, at + 10), u16_at(res, at + 14), res[at + 32..at + 32 + size].to_vec()));
        at += (32 + size).div_ceil(4) * 4;
    }
    out
}

#[test]
fn the_icon_resource_holds_every_image_of_the_icon() {
    let ico = std::fs::read(concat!(env!("CARGO_MANIFEST_DIR"), "/assets/viberdb.ico")).unwrap();
    let res = winres::res_of_ico(&ico).unwrap();
    assert_eq!(&res[..8], &[0, 0, 0, 0, 32, 0, 0, 0], "the empty first entry");
    let count = usize::from(u16_at(&ico, 4));
    assert!(count >= 4, "several sizes");
    let e = entries(&res);
    assert_eq!(e.len(), count + 1);
    for (i, (kind, id, data)) in e[..count].iter().enumerate() {
        let off = u32_at(&ico, 6 + 16 * i + 12);
        assert_eq!((*kind, usize::from(*id)), (3, i + 1));
        assert_eq!(data[..], ico[off..off + data.len()], "image {i}");
        assert_eq!(&data[1..4], b"PNG");
    }
    let (kind, id, group) = &e[count];
    assert_eq!((*kind, *id), (14, 1), "the icon group 1: the icon Explorer shows");
    assert_eq!(usize::from(u16_at(group, 4)), count);
    assert_eq!(u16_at(group, 6 + 12), 1, "the first image is icon 1");
    assert_eq!(group.len(), 6 + 14 * count);
    assert!(winres::res_of_ico(b"not an icon").is_none());
}
