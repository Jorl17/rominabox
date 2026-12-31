use super::{disc_game, export_game, unpack, workspace, AtomicBool};
use rominabox_engine::{
    content::split_drop,
    enhancements::{import, Query},
    projects::{open_project, save_project, ProjectOpenRequest, ProjectSaveRequest},
};
use serde_json::{from_value, json, to_value};
use std::fs;
#[path = "ps2_disc.rs"]
mod ps2_disc;

const ID: &str = "SCUS-97481_2F123FD8";
const FILE: &str =
    "[First]\npatch=1,EE,00000020,word,00000000\n[Second]\npatch=1,EE,00000024,word,00000000\n";

#[test]
fn import_external_sections_reopen_and_ship_only_selected_patches() {
    let root = workspace();
    let mut req = disc_game(&root);
    let rom = req.game.rom.clone();
    fs::write(&rom, ps2_disc::edition(b"SCUS_974.81", 0x2F123FD8)).unwrap();
    let patch = root.join(format!("custom/{ID}-camera.pnach"));
    for dir in ["inis", "gamesettings", "custom"] {
        fs::create_dir(root.join(dir)).unwrap();
    }
    fs::write(&patch, FILE).unwrap();
    fs::write(
        root.join("custom/SCUS-97481_77777777.pnach"),
        "another edition",
    )
    .unwrap();
    fs::write(
        root.join("inis/PCSX2.ini"),
        "[Folders]\nPatches=custom\n[EmuCore]\nEnableWideScreenPatches=true",
    )
    .unwrap();
    fs::write(
        root.join(format!("gamesettings/{ID}.ini")),
        "[Patches]\nEnable = Second\nDisable = First\nEnable = Skip Cutscenes\n",
    )
    .unwrap();
    let dropped = split_drop(&[patch.clone(), rom.clone()]).unwrap();
    assert_eq!(dropped.patch_files, vec![patch.clone()]);
    assert_eq!(dropped.rom, Some(rom.clone()));
    let q: Query =
        from_value(json!({"system":"ps2","target":"windows","rom":rom,"patchFiles":[patch]}))
            .unwrap();
    let available = to_value(q.check().unwrap()).unwrap();
    assert_eq!(available["defaultPatches"], json!(["High-Res Mode"]));
    assert_eq!(
        available["patchFiles"][0]["groups"],
        json!(["First", "Second"])
    );
    let lookup = |scope: Option<&str>| {
        let r: import::Request = from_value(json!({
            "system":"ps2","target":"windows","scope":scope,
            "source":{"kind":"installation","folder":root.path(),"rom":rom}
        }))
        .unwrap();
        to_value(r.review().unwrap()).unwrap()
    };
    let wide = root.join(format!("custom/{ID}-wide.pnach"));
    fs::write(
        &wide,
        "[Widescreen 16:9]\npatch=1,EE,00000088,word,00000000\n",
    )
    .unwrap();
    let with_global = lookup(None);
    assert_eq!(
        with_global["patchFiles"][1]["enabled"],
        json!(["Widescreen 16:9"])
    );
    fs::remove_file(wide).unwrap();
    for scope in ["picture", "textures"] {
        assert!(lookup(Some(scope)).get("patchFiles").is_none(), "{scope}");
    }
    let review = lookup(None);
    assert_eq!(review["patchFiles"].as_array().unwrap().len(), 1);
    assert_eq!(review["patchFiles"][0]["enabled"], json!(["Second"]));
    assert_eq!(review["skipped"].as_array().unwrap().len(), 1);
    assert_eq!(review["skipped"][0]["key"], "Other settings");
    assert!(!review.to_string().contains("Patches=custom"));
    req.game.enhancements=from_value(json!({"patchFiles":review["patchFiles"],"imported":review["imported"],"onlyPatchFiles":true})).unwrap();
    let archive_path = root.join("game.rominabox");
    save_project(&ProjectSaveRequest {
        archive_path: archive_path.clone(),
        settings: req.game.clone(),
    })
    .unwrap();
    fs::remove_file(patch).unwrap();
    req.game = open_project(&ProjectOpenRequest {
        archive_path,
        extraction_dir: root.join("open"),
    })
    .unwrap()
    .settings;
    let export = export_game(&req, &AtomicBool::new(false), |_| {}).unwrap();
    unpack(&export.app_path, &root.join("out1"));
    let res = root.join("out1/Resources");
    let payload =
        fs::read_to_string(res.join(format!("defaults/pcsx2/patches/{ID}-0.pnach"))).unwrap();
    assert!(payload.starts_with("[Second]"));
    assert!(!payload.contains("First"));
    let recipe = fs::read_to_string(res.join("Recipe/recipe.json")).unwrap();
    assert!(!recipe.contains("00000020,word"));
    assert!(recipe.contains("00000024,word"));
    assert!(!res
        .join(format!("defaults/pcsx2/gamesettings/{ID}.ini"))
        .exists());
    let opt = fs::read_to_string(res.join("core-options/PCEE2/PCEE2.opt")).unwrap();
    assert!(opt.contains("pcsx2_widescreen_patches = \"disabled\""));
    req.output_dir = root.join("combined");
    req.game.enhancements.only_patch_files = false;
    let export = export_game(&req, &AtomicBool::new(false), |_| {}).unwrap();
    unpack(&export.app_path, &root.join("out2"));
    let settings = root.join(format!(
        "out2/Resources/defaults/pcsx2/gamesettings/{ID}.ini"
    ));
    assert_eq!(
        fs::read_to_string(settings).unwrap(),
        "[Patches]\nEnable = Skip Cutscenes\n"
    );
    req.output_dir = root.join("defaults");
    req.game.enhancements = Default::default();
    let export = export_game(&req, &AtomicBool::new(false), |_| {}).unwrap();
    unpack(&export.app_path, &root.join("out3"));
    let res = root.join("out3/Resources");
    assert_eq!(
        fs::read_to_string(res.join(format!("defaults/pcsx2/gamesettings/{ID}.ini"))).unwrap(),
        "[Patches]\nEnable = High-Res Mode\n"
    );
    assert!(fs::read_to_string(res.join("core-options/PCEE2/PCEE2.opt"))
        .unwrap()
        .contains("pcsx2_widescreen_patches = \"enabled\""));
}
