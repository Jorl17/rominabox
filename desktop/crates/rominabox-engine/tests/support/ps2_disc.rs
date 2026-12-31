fn entry(target: &mut [u8], name: &[u8], start: u32, length: u32, dir: bool) -> usize {
    let count = (33 + name.len()).next_multiple_of(2);
    target[0] = count as u8;
    target[2..6].copy_from_slice(&start.to_le_bytes());
    target[10..14].copy_from_slice(&length.to_le_bytes());
    target[25] = if dir { 2 } else { 0 };
    target[32] = name.len() as u8;
    target[33..33 + name.len()].copy_from_slice(name);
    count
}

// A decoy serial, a nested BOOT2 file and a short last sector. Its final
// three bytes and the padding after the file must not affect the checksum.
pub fn image() -> Vec<u8> {
    let mut iso = vec![0; 28 * 2048];
    iso[..11].copy_from_slice(b"SLUS_999.99");
    iso[16 * 2048..16 * 2048 + 7].copy_from_slice(b"\x01CD001\x01");
    entry(&mut iso[16 * 2048 + 156..], &[0], 20, 4096, true);
    let cnf = b"BOOT2 = cdrom0:\\BIN\\sces_123.45;2\r\nVMODE=PAL\r\n";
    entry(
        &mut iso[20 * 2048..],
        b"SYSTEM.CNF;1",
        23,
        cnf.len() as u32,
        false,
    );
    entry(&mut iso[21 * 2048..], b"BIN", 22, 2048, true);
    entry(&mut iso[22 * 2048..], b"SCES_123.45;1", 24, 2055, false);
    iso[23 * 2048..23 * 2048 + cnf.len()].copy_from_slice(cnf);
    iso[24 * 2048..24 * 2048 + 4].copy_from_slice(b"\x7fELF");
    iso[25 * 2048] = 0x71;
    iso[25 * 2048 + 4..26 * 2048].fill(0xff);
    iso
}

pub fn edition(serial: &[u8; 11], crc: u32) -> Vec<u8> {
    let mut disc = image();
    for offset in [22 * 2048 + 33, 23 * 2048 + 20] {
        disc[offset..offset + 11].copy_from_slice(serial);
    }
    disc[24 * 2048 + 4..24 * 2048 + 8].copy_from_slice(&(0x464C450Eu32 ^ crc).to_le_bytes());
    disc
}
