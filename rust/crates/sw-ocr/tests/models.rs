#![cfg(feature = "paddle")]
use sw_ocr::paddle::models::{load_dictionary, verify, ModelFiles};
use sw_ocr::Error;

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn pinned_models_verify() {
    verify(&ModelFiles::in_dir(&ModelFiles::default_dir())).unwrap();
}

#[test]
fn truncated_model_is_rejected() {
    let dir = std::env::temp_dir().join(format!("sw-ocr-models-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for f in ["det.onnx", "det.yml", "rec.onnx", "rec.yml"] {
        std::fs::write(dir.join(f), b"not a model").unwrap();
    }
    match verify(&ModelFiles::in_dir(&dir)) {
        Err(Error::ModelMismatch(m)) => assert!(m.contains("det.onnx"), "{m}"),
        other => panic!("expected ModelMismatch, got {other:?}"),
    }
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn missing_model_is_rejected() {
    let dir = std::env::temp_dir().join("sw-ocr-models-none");
    assert!(matches!(verify(&ModelFiles::in_dir(&dir)), Err(Error::ModelMismatch(_))));
}

#[test]
#[ignore = "needs models: run fetch-models.sh"]
fn dictionary_has_all_hangul_and_latin() {
    let d = load_dictionary(&ModelFiles::in_dir(&ModelFiles::default_dir()).rec_yml).unwrap();
    assert_eq!(d.len(), 11_945);
    for c in ["가", "힣", "A", "z", "0", "9", "-", "@"] {
        assert!(d.iter().any(|x| x == c), "{c}");
    }
}

#[test]
fn dictionary_unquotes_yaml() {
    let p = std::env::temp_dir().join(format!("sw-ocr-dict-{}.yml", std::process::id()));
    std::fs::write(&p, "PostProcess:\n  name: CTCLabelDecode\n  character_dict:\n  - a\n  - ''''\n  - \" \"\n  - \"\\\"\"\n  - '#'\nOther: 1\n").unwrap();
    assert_eq!(load_dictionary(&p).unwrap(), vec!["a", "'", " ", "\"", "#"]);
    std::fs::remove_file(&p).ok();
}
