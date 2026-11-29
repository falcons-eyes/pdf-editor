//! A models folder without the model files: every read is "models" (its own test binary, so no other read
//! shares the engine it makes).

#[path = "../../sw-ocr/tests/common/mod.rs"]
mod common;

#[cfg(not(target_vendor = "apple"))]
#[test]
fn empty_models_dir_is_models() {
    let dir = std::env::temp_dir().join(format!("sw-ocr-bridge-empty-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    sw_ocr_bridge::init(Some(dir));
    let img = common::white(400, 200);
    let mut out = std::io::Cursor::new(Vec::new());
    img.write_to(&mut out, image::ImageFormat::Png).unwrap();
    assert_eq!(sw_ocr_bridge::read_png(&out.into_inner(), &[]).unwrap_err().code(), "models");
}
