//! Seal a single disc resource without keeping the disc in memory.

use rominabox_engine::mach_o::bundle::{sign_app, AppSeal};
use rominabox_engine::mach_o::entitlements::Entitlements;
use rominabox_scratch::Scratch;
use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::fs;
use std::io::Write;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Measure;

#[global_allocator]
static ALLOCATOR: Measure = Measure;
static LARGEST: AtomicUsize = AtomicUsize::new(0);

// Count requests only in this test binary. Forward every allocation and
// deallocation to System with the original layout and pointer.
unsafe impl GlobalAlloc for Measure {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        LARGEST.fetch_max(layout.size(), Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}

fn app() -> Scratch {
    let root = Scratch::dir("rominabox-sign-disc");
    let contents = root.join("Contents");
    fs::create_dir_all(contents.join("Resources/content")).unwrap();
    fs::create_dir(contents.join("MacOS")).unwrap();
    fs::write(contents.join("Info.plist"), "<plist><dict/></plist>").unwrap();

    // A minimal 64-bit Mach-O for signing on every platform, with room
    // after its two segment commands for the signature command.
    let mut code = [0u8; 256];
    for (word, value) in [0xfeed_facfu32, 0x0100_000c, 0, 2, 2, 144]
        .into_iter()
        .enumerate()
    {
        code[word * 4..word * 4 + 4].copy_from_slice(&value.to_le_bytes());
    }
    for (at, name) in [(32, "__TEXT"), (104, "__LINKEDIT")] {
        code[at..at + 4].copy_from_slice(&0x19u32.to_le_bytes());
        code[at + 4..at + 8].copy_from_slice(&72u32.to_le_bytes());
        code[at + 8..at + 8 + name.len()].copy_from_slice(name.as_bytes());
    }
    code[104 + 40..104 + 48].copy_from_slice(&256u64.to_le_bytes());
    fs::write(contents.join("MacOS/game"), code).unwrap();

    let mut file = fs::File::create(contents.join("Resources/content/disc.iso")).unwrap();
    let chunk = (0..=255u8).cycle().take(64 * 1024).collect::<Vec<_>>();
    for _ in 0..32 {
        file.write_all(&chunk).unwrap();
    }
    file.write_all(b"last short read").unwrap();
    root
}

fn seal(app: &Path, cancelled: &dyn Fn() -> bool) -> Result<(), String> {
    sign_app(
        &AppSeal {
            app,
            executable: &app.join("Contents/MacOS/game"),
            identifier: "app.rominabox.test.disc",
            entitlements: &Entitlements::default(),
            nested: &[],
        },
        cancelled,
    )
}

#[test]
fn seal_both_hashes_without_a_disc_sized_allocation() {
    let app = app();
    LARGEST.store(0, Ordering::Relaxed);
    seal(&app, &|| false).unwrap();
    let largest = LARGEST.load(Ordering::Relaxed);
    let list = fs::read_to_string(app.join("Contents/_CodeSignature/CodeResources")).unwrap();
    assert!(list.contains("N+XLMpJxRKZ0vTbcSnFX7F5pEkQ="));
    assert!(list.contains("tqwvb4NC5VDElw7iaWkedZHLRtST5gYcC4rgtDls5fs="));
    assert!(
        largest <= 1024 * 1024,
        "allocated {largest} bytes while sealing a disc"
    );
}

#[test]
fn cancel_during_a_single_disc_before_writing_either_signature() {
    let app = app();
    let executable = app.join("Contents/MacOS/game");
    let original = fs::read(&executable).unwrap();
    let checks = Cell::new(0);
    // More checks than files in the app, so polling between files alone
    // would leave the player waiting for the entire disc.
    let result = seal(&app, &|| {
        checks.set(checks.get() + 1);
        checks.get() == 12
    });
    assert_eq!(result, Err("cancelled".into()));
    assert!(!app.join("Contents/_CodeSignature/CodeResources").exists());
    assert_eq!(fs::read(executable).unwrap(), original);
}
