//! Exercise disc selection through collection and the export staging API.
//! For the conversion checks, set ROMINABOX_TEST_CHDMAN to an absolute
//! path to chdman and run with --include-ignored.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use rominabox_engine::chd_disc;
use rominabox_engine::content::conversion::{Conversion, DiscFormat};
use rominabox_engine::content::{collect_for, ContentSet, Staging};
use rominabox_engine::export_error::ErrorStage;
use rominabox_scratch::Scratch;

fn collect_disc(root: &Path, track: &str) -> ContentSet {
    let cue = root.join("Demo.cue");
    let sectors: Vec<_> = (0..301 * 2352)
        .map(|i| ((i / 11) ^ (i % 239)) as u8)
        .collect();
    fs::write(root.join("Game track.bin"), sectors).unwrap();
    fs::write(
        &cue,
        format!("FILE \"Game track.bin\" BINARY\n  TRACK 01 {track}\n    INDEX 01 00:00:00\n"),
    )
    .unwrap();
    collect_for(&cue, Some("ps1")).unwrap()
}

fn eligible(content: &ContentSet) -> Option<Conversion> {
    Conversion::plan(content, &[DiscFormat::CdCue]).unwrap()
}

#[test]
fn disc_conversion_requires_opt_in_and_a_plain_single_track() {
    let root = Scratch::dir("rominabox-disc-eligibility");
    let mut content = collect_disc(&root, "MODE1/2352");
    assert!(eligible(&content).is_some());
    assert!(Conversion::plan(&content, &[]).unwrap().is_none());
    assert!(Conversion::plan(&content, &[DiscFormat::DvdIso])
        .unwrap()
        .is_none());
    content.files[1].staging = Staging::Patched(vec!["Patch.ips".into()]);
    assert!(eligible(&content).is_none());
    fs::write(root.join("Demo.sbi"), b"companion").unwrap();
    let with_companion = collect_for(&root.join("Demo.cue"), Some("ps1")).unwrap();
    assert!(eligible(&with_companion).is_none());
    for kind in [
        "AUDIO",
        "MODE1/2048",
        "MODE2/2352\n  PREGAP 00:02:00",
        "MODE2/2352\n  TRACK 02 AUDIO",
    ] {
        let root = Scratch::dir("rominabox-disc-layout");
        assert!(eligible(&collect_disc(&root, kind)).is_none(), "{kind}");
    }
}

#[test]
fn disc_conversion_never_starts_an_unqualified_tool() {
    let root = Scratch::dir("rominabox-disc-tool");
    let plan = eligible(&collect_disc(&root, "MODE1/2352")).unwrap();
    let error = plan
        .convert(
            Path::new("chdman"),
            &root,
            u64::MAX,
            &AtomicBool::new(false),
            |_| {},
        )
        .unwrap_err();
    assert_eq!(error.stage, ErrorStage::Missing);
    assert!(!root.join("disc-conversion").exists());
}

fn chdman() -> PathBuf {
    PathBuf::from(std::env::var_os("ROMINABOX_TEST_CHDMAN").unwrap())
}

#[test]
#[ignore = "requires ROMINABOX_TEST_CHDMAN"]
fn disc_conversion_preserves_each_sector_and_uses_the_original_game_name() {
    for mode in ["MODE1/2352", "MODE2/2352"] {
        let root = Scratch::dir("rominabox-disc-roundtrip");
        let content = collect_disc(&root, mode);
        let source = &content.files[1].source;
        let original = fs::read(source).unwrap();
        let plan = eligible(&content).unwrap();
        let limit = plan.estimated_bytes().unwrap();
        let mut progress = Vec::new();
        let result = plan
            .convert(&chdman(), &root, limit, &AtomicBool::new(false), |p| {
                progress.push(p)
            })
            .unwrap()
            .unwrap();
        assert_eq!(progress.first(), Some(&0.));
        assert_eq!(progress.last(), Some(&1.));
        assert!(progress.windows(2).all(|pair| pair[0] <= pair[1]));
        assert_eq!(result.entrypoint, Path::new("Demo.chd"));
        assert_eq!(result.files.len(), 1);
        assert_eq!(result.files[0].relative, result.entrypoint);
        let image = &result.files[0].source;
        let disc = chd_disc::read(image, "Demo").unwrap();
        assert_eq!(disc.tracks.len(), 1);
        assert_eq!(disc.tracks[0].frames, 301);
        let mut extracted = Vec::new();
        chd_disc::write_track(image, &disc.tracks[0], &mut extracted).unwrap();
        assert!(extracted == original);
        assert!(fs::read(source).unwrap() == original);
        eprintln!(
            "{mode} {} bytes, estimate {limit}, actual {}",
            original.len(),
            fs::metadata(image).unwrap().len()
        );
    }
}

#[test]
#[ignore = "requires ROMINABOX_TEST_CHDMAN"]
fn disc_conversion_leaves_no_partial_files_on_cancellation_or_overflow() {
    let root = Scratch::dir("rominabox-disc-cancel");
    let plan = eligible(&collect_disc(&root, "MODE2/2352")).unwrap();
    let cancelled = AtomicBool::new(false);
    let tool = chdman();
    let result = plan.convert(&tool, &root, 50, &cancelled, |_| {}).unwrap();
    assert!(result.is_none());
    assert!(!root.join("disc-conversion").exists());

    let error = plan
        .convert(&tool, &root, u64::MAX, &cancelled, |p| {
            if p >= 0.8 {
                cancelled.store(true, Ordering::Relaxed)
            }
        })
        .unwrap_err();
    assert_eq!(error.stage, ErrorStage::Cancelled);
    assert!(!root.join("disc-conversion").exists());
    assert!(root.join("Game track.bin").is_file());
    assert!(root.join("Demo.cue").is_file());
}
