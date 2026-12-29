use super::*;
use rominabox_scratch::Scratch;

fn dvd_fixture(root: &Path) -> Conversion {
    let source = root.join("Example.iso");
    let mut sectors: Vec<u8> = (0..257 * DVD_SECTOR)
        .map(|i| ((i / 19) ^ (i % 251)) as u8)
        .collect();
    sectors[32768..32775].copy_from_slice(b"\x01CD001\x01");
    fs::write(&source, &sectors).unwrap();
    Conversion {
        media: Media::Dvd,
        source,
        bytes: sectors.len() as u64,
        entrypoint: "Example.chd".into(),
    }
}

#[test]
fn require_dvd_size_whole_sectors_and_a_primary_volume_descriptor() {
    let root = Scratch::dir("rominabox-dvd-descriptor");
    let fixture = dvd_fixture(&root);
    let mut file = File::open(fixture.source).unwrap();
    assert!(!dvd_iso(&mut file, fixture.bytes).unwrap());
    assert!(!dvd_iso(&mut file, 2_000_000_001).unwrap());
    assert!(dvd_iso(&mut file, 2 * 1024 * 1024 * 1024).unwrap());
    let missing = root.join("No descriptor.iso");
    fs::write(&missing, [0; 65536]).unwrap();
    assert!(!dvd_iso(&mut File::open(missing).unwrap(), 2 * 1024 * 1024 * 1024).unwrap());
}

#[test]
fn leave_space_for_uncompressible_data() {
    let root = Scratch::dir("rominabox-dvd-estimate");
    let path = root.join("data.iso");
    let mut stream = 42u32;
    let bytes: Vec<_> = (0..DVD_HUNK * 97)
        .map(|_| {
            stream ^= stream << 13;
            stream ^= stream >> 17;
            stream ^= stream << 5;
            stream as u8
        })
        .collect();
    fs::write(&path, &bytes).unwrap();
    let len = bytes.len() as u64;
    let mut input = File::open(&path).unwrap();
    assert!(estimate(&mut input, len, DVD_HUNK).unwrap() >= len);
}

#[test]
#[ignore = "set ROMINABOX_TEST_CHDMAN to the absolute path of chdman"]
fn dvd_conversion_preserves_bytes_including_the_last_partial_hunk() {
    let tool = PathBuf::from(std::env::var_os("ROMINABOX_TEST_CHDMAN").unwrap());
    let root = Scratch::dir("rominabox-dvd-conversion");
    let fixture = dvd_fixture(&root);
    let original = fs::read(&fixture.source).unwrap();
    let limit = fixture.estimated_bytes().unwrap();
    let made = fixture
        .convert(&tool, &root, limit, &AtomicBool::new(false), |_| {})
        .unwrap()
        .unwrap();
    let path = &made.files[0].source;
    let image = chd::Chd::open(File::open(path).unwrap(), None).unwrap();
    assert_eq!(image.header().logical_bytes(), fixture.bytes);
    assert_eq!(image.header().unit_bytes(), 2048);
    let mut bytes = vec![0; original.len()];
    chd::read::ChdReader::new(image)
        .read_exact(&mut bytes)
        .unwrap();
    assert!(bytes == original);
    assert!(fs::read(&fixture.source).unwrap() == original);
    eprintln!(
        "DVD {} bytes, estimate {limit}, actual {}",
        fixture.bytes,
        fs::metadata(path).unwrap().len()
    );
}

#[test]
fn sample_both_kinds_of_data_on_a_disc_with_alternating_hunks() {
    let root = Scratch::dir("rominabox-disc-sampling");
    let path = root.join("Alternating.iso");
    let mut image = File::create(&path).unwrap();
    let mut stream = 42u32;
    let mut data = [0; DVD_HUNK];
    for _ in 0..96 {
        for byte in &mut data {
            stream ^= stream << 13;
            stream ^= stream >> 17;
            stream ^= stream << 5;
            *byte = stream as u8;
        }
        image.write_all(&data).unwrap();
        image.write_all(&[0; DVD_HUNK]).unwrap();
    }
    drop(image);
    let len = (DVD_HUNK * 192) as u64;
    let bound = estimate(&mut File::open(path).unwrap(), len, DVD_HUNK).unwrap();
    assert!(
        bound >= len / 2,
        "estimated {bound} with {} bytes of noise",
        len / 2
    );
}
