//! Each type: JSON as the page writes it -> Rust -> JSON gives the same bytes (key order as declared
//! here, which follows the page's object literals; unknown keys kept in place at the end).
use sw_model::json::to_js_string;
use sw_model::*;

fn same<T: serde::de::DeserializeOwned + serde::Serialize>(text: &str) -> T {
    let v: T = serde_json::from_str(text).unwrap();
    assert_eq!(to_js_string(&v).unwrap(), text);
    v
}

#[test]
fn item_shapes() {
    let it: Item = same(r##"{"id":"k3j2h1g0lmno","assetId":"a1b2c3d4ef01","page":0,"x":72.5,"y":100,"w":120,"h":40.25,"rot":-15,"opacity":0.8,"fx":{"removeBg":true,"ink":null}}"##);
    assert_eq!(it.fx.ink(), None);
    assert!(it.fx.ink.is_null());
    same::<Item>(r##"{"id":"c1","cover":"black","page":1,"x":0,"y":0,"w":10,"h":10,"rot":0,"opacity":1,"fx":{}}"##);
    same::<Item>(r##"{"id":"s1","slot":{"kind":"sign","label":"고객 서명","required":true},"page":0,"x":1,"y":2,"w":3,"h":4,"rot":0,"opacity":1,"fx":{},"sel":true}"##);
    same::<Item>(r##"{"id":"g1","assetId":"a","page":2,"x":560.2,"y":300,"w":30,"h":60,"rot":0,"opacity":1,"fx":{"removeBg":false,"ink":"#c62a22"},"gan":{"g":"grp","side":"l"}}"##);
    // a form item: no id; unknown keys kept in order, nested too
    let f: Item = same(r##"{"assetId":"a","page":0,"x":1,"y":2,"w":3,"h":4,"rot":0,"opacity":1,"fx":{"removeBg":false,"ink":null,"future":[1,2.5]},"zNew":{"b":1,"a":2},"aOld":"x"}"##);
    assert!(f.id.is_empty());
    assert_eq!(f.extra.keys().collect::<Vec<_>>(), ["zNew", "aOld"]);
}

#[test]
fn doc_shapes() {
    let d: Doc = same(r##"{"id":"d1","name":"계약서.pdf","pages":3,"size":12345,"addedAt":1732791234567,"openedAt":1732791234567,"editedAt":null,"overlays":[],"source":null,"copy":false,"copyHash":"00112233445566778899aabbccddeeff","export":null,"exportedOverlays":null,"exportLog":[]}"##);
    assert!(d.edited_at.is_null() && d.source.is_null());
    same::<Doc>(r##"{"id":"d2","name":"a.pdf","pages":1,"size":10,"addedAt":1,"openedAt":2,"editedAt":3,"overlays":[],"source":{"path":"~/Documents/a.pdf","size":10,"mtime":1732791234567.123,"hash":"ab"},"copy":true,"copyHash":"ab","export":{"path":"~/Desktop/a_서명.pdf","size":20,"mtime":1732791239999.5,"hash":"cd","name":"a_서명.pdf","at":5,"sealed":{"at":4,"fingerprint":"AB12 CD34","name":"홍길동"}},"exportedOverlays":[],"exportLog":[{"name":"a_서명.pdf","path":"~/Desktop/a_서명.pdf","at":5,"sealed":true},{"name":"p.pdf","path":null,"at":6,"part":true,"textFree":true}],"fields":{"이름":"김하늘"},"edit":{"at":7}}"##);
}

#[test]
fn migrate_old_record() {
    let mut d: Doc = serde_json::from_str(r##"{"id":"o","name":"x.pdf","pages":1,"size":1,"overlays":[],"copy":true,"path":"~/x.pdf","savedPath":"~/y.pdf","savedName":"y.pdf","savedAt":9,"savedOverlays":[]}"##).unwrap();
    assert!(d.migrate());
    assert_eq!(to_js_string(&d).unwrap(), r##"{"id":"o","name":"x.pdf","pages":1,"size":1,"overlays":[],"source":{"path":"~/x.pdf"},"copy":true,"export":{"path":"~/y.pdf","name":"y.pdf","at":9},"exportedOverlays":[],"exportLog":[{"name":"y.pdf","path":"~/y.pdf","at":9}]}"##);
}

#[test]
fn asset_form_prefs_log() {
    let a: Asset = same(r##"{"id":"a1","kind":"draw","name":"서명 11. 28.","mime":"image/png","w":600,"h":200,"hasAlpha":true,"autoRemoveBg":false,"created":1732791234567,"sample":false,"lastW":120.5,"lastUsed":1732791239999,"logUse":true}"##);
    assert_eq!(a.file_name(), "a1.png");
    same::<Asset>(r##"{"id":"t1","kind":"text","name":"{이름} 칸","mime":"image/png","w":300,"h":80,"hasAlpha":true,"autoRemoveBg":false,"created":1,"sample":false,"tpl":{"look":"plain","text":"{이름}","sub":"","font":"sans","color":"#111318"}}"##);
    let f: Form = same(r##"{"v":1,"id":"f1","name":"동의서","created":1,"updated":2,"docId":null,"docName":"동의서.pdf","pages":[{"w":595.28,"h":841.89}],"fp":{"text":null,"sizes":"595x842"},"items":[{"assetId":"a1","page":0,"x":1,"y":2,"w":3,"h":4,"rot":0,"opacity":1,"fx":{"removeBg":false,"ink":null}}],"fields":["이름"],"kiosk":{"pattern":"{이름}_동의서","ask":["이름"],"fixed":{}}}"##);
    assert!(f.fp.as_ref().unwrap().matches(&FormPrint { text: Maybe::Null, sizes: "595x842".into(), extra: Extra::new() }));
    let p: Prefs = same(r##"{"lastDir":{"save":"~/Desktop"},"recentDirs":["~/Desktop"],"railHidden":false,"openAfterSave":false,"homeSide":false,"editorSide":true,"lang":"ko","sealOnSave":true,"trusted":[{"fingerprint":"ab12 cd34","label":"박","addedAt":3}]}"##);
    assert_eq!(p.last_dir("save"), Some("~/Desktop"));
    assert!(p.trusted_of("AB12CD34").is_some());
    assert_eq!(to_js_string(&Prefs::default()).unwrap(), r##"{"lastDir":{},"recentDirs":[],"railHidden":false,"openAfterSave":false,"homeSide":false,"editorSide":true}"##);
    same::<SealLogRecord>(r##"{"at":1,"file":"a.pdf","path":"~/a.pdf","size":5,"sha256":"00","sealed":true,"sealer":{"name":"홍길동","org":null,"fingerprint":"AB"},"doc":"a.pdf","items":[{"name":"도장","kind":"seal"}]}"##);
    same::<SealLogRecord>(r##"{"at":1,"file":"a.pdf","path":null,"size":5,"sha256":null,"sealed":false,"sealer":null,"doc":null,"items":[]}"##);
}
