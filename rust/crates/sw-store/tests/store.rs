//! The store against a made-up store in the Electron app's format (rust/fixtures/store, checked to
//! equal `JSON.stringify(JSON.parse(text))`). Every test works on its own copy in a temp dir.

use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use sw_model::json::to_js_string;
use sw_model::*;
use sw_store::*;

const JSON_FILES: [&str; 5] = [DOCUMENTS, LIBRARY, PREFS, SEAL_LOG, FORMS];

fn fixture() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/store")
}

/// a fresh temp dir (never the real store), removed when dropped
struct Tmp(PathBuf);
impl std::ops::Deref for Tmp {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.0
    }
}
impl Drop for Tmp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}
fn temp(tag: &str) -> Tmp {
    let d = std::env::temp_dir().join(format!("sw-store-test-{tag}-{}", uid()));
    fs::create_dir_all(&d).unwrap();
    Tmp(d)
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for e in fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let t = to.join(e.file_name());
        if e.file_type().unwrap().is_dir() {
            copy_tree(&e.path(), &t);
        } else {
            fs::copy(e.path(), t).unwrap();
        }
    }
}

fn fake_store(tag: &str) -> (Tmp, PathBuf, Store) {
    let t = temp(tag);
    let dir = t.join("Library/Application Support/PDF Editor");
    copy_tree(&fixture(), &dir);
    let s = Store::open(&dir).unwrap();
    (t, dir, s)
}

fn no_temp_files(dir: &Path) {
    for e in fs::read_dir(dir).unwrap() {
        let n = e.unwrap().file_name().to_string_lossy().into_owned();
        assert!(!n.ends_with(".tmp"), "left a temporary file: {n}");
    }
}

#[test]
fn load_and_save_unchanged_is_byte_identical() {
    let (_t, dir, s) = fake_store("same");
    let docs = s.documents().unwrap();
    let lib = s.library().unwrap();
    let prefs = s.prefs().unwrap();
    let log = s.seal_log().unwrap();
    let forms = s.forms().unwrap();
    assert_eq!(docs.len(), 2);
    assert_eq!(lib.len(), 3);
    assert_eq!(log.len(), 2);
    assert_eq!(forms.len(), 1);
    assert_eq!(prefs.lang.as_deref(), Some("ko"));

    s.save_documents(&docs).unwrap();
    s.save_library(&lib).unwrap();
    s.save_prefs(&prefs).unwrap();
    s.save_seal_log(&log).unwrap();
    s.save_forms(&forms).unwrap();
    for f in JSON_FILES {
        let a = fs::read(fixture().join(f)).unwrap();
        let b = fs::read(dir.join(f)).unwrap();
        assert!(a == b, "{f} changed:\n{}\n{}", String::from_utf8_lossy(&a), String::from_utf8_lossy(&b));
    }
    no_temp_files(&dir);
}

#[test]
fn types_read_the_fields() {
    let (_t, _dir, s) = fake_store("fields");
    let docs = s.documents().unwrap();
    let d = &docs[0];
    assert_eq!(d.name, "서비스 계약서.pdf");
    assert_eq!(d.overlays.len(), 4);
    let it = &d.overlays[0];
    assert_eq!((it.asset_id.as_deref(), it.page, it.x, it.y, it.w, it.h, it.rot, it.opacity), (Some("a7k2m9q1x0b3"), 0, 380.5, 702.25, 150.0, 50.0, -3.5, 0.95));
    assert!(it.fx.remove_bg() && it.fx.ink() == Some("#1d3fb8"));
    assert!(d.overlays[1].is_cover() && d.overlays[2].is_slot() && d.overlays[3].gan_side() == Some("l"));
    assert_eq!(d.source.get().unwrap().mtime.get(), Some(&1732700000123.456));
    let e = d.export.get().unwrap();
    assert_eq!(e.sealed.as_ref().unwrap().fingerprint.get().map(String::as_str), Some("3F2A 9C1B 77D0 E4A5"));
    assert_eq!(d.export_log.as_ref().unwrap()[1].text_free, Some(true));
    assert_eq!(d.fields.as_ref().unwrap()["메모"], "줄1\n줄2 \u{1} \"따옴표\" / U+2028:\u{2028}끝");
    let d2 = &docs[1];
    assert!(d2.edited_at.is_null() && d2.source.is_null() && d2.exported_overlays.is_null());
    assert!(d2.export.get().unwrap().path.is_null());
    // the app's copy and its fingerprint
    let pdf = s.copy(&d.id).unwrap().unwrap();
    assert_eq!(content_hash(&pdf), *d.copy_hash.get().unwrap());
    assert!(s.thumb(&d.id).unwrap().unwrap().starts_with(&[0xFF, 0xD8]));
    assert!(s.copy(&d2.id).unwrap().is_none());
    // Library images by mime
    let lib = s.library().unwrap();
    assert!(s.asset_image(&lib[0]).unwrap().starts_with(b"\x89PNG"));
    assert_eq!(s.asset_path(&lib[1]).unwrap().file_name().unwrap(), "p3h6j9k2l5m8.jpg");
    assert!(s.asset_image(&lib[1]).unwrap().starts_with(&[0xFF, 0xD8]));
    assert_eq!(lib[2].tpl.as_ref().unwrap().look, "box");
    assert!(lib[1].is_hidden() && lib[0].logs_use());
    let prefs = s.prefs().unwrap();
    assert_eq!(prefs.last_dir("log"), Some("~/Documents/기록"));
    assert_eq!(prefs.sheet_per, Some(4));
    assert!(prefs.trusted_of("8d1e22f0ab34c9d7").is_some());
    let forms = s.forms().unwrap();
    assert!(forms[0].items[0].id.is_empty());
    assert_eq!(forms[0].kiosk.as_ref().unwrap().pattern.as_deref(), Some("{이름}_계약서"));
}

/// every unknown key, at every level, with its exact JSON text
fn unknown_fields(text: &str) -> Vec<(String, String)> {
    let v: Value = serde_json::from_str(text).unwrap();
    let known = [
        "id", "assetId", "asset", "cover", "slot", "page", "x", "y", "w", "h", "rot", "opacity", "fx", "gan", "sel", "removeBg", "ink", "g", "side",
        "kind", "label", "required", "name", "pages", "size", "addedAt", "openedAt", "editedAt", "overlays", "source", "copy", "copyHash",
        "export", "exportedOverlays", "exportLog", "fields", "edit", "path", "mtime", "hash", "at", "sealed", "fingerprint", "part", "textFree",
        "src", "mime", "hasAlpha", "autoRemoveBg", "created", "sample", "tpl", "lastW", "lastUsed", "hidden", "logUse", "look", "text", "sub",
        "font", "color", "lastDir", "recentDirs", "railHidden", "openAfterSave", "homeSide", "editorSide", "lang", "sealOnSave", "aiNotice",
        "aiLine", "coverFill", "sheetPer", "trusted", "examplesOpen", "file", "sha256", "sealer", "org", "doc", "items", "v", "updated", "docId",
        "docName", "fp", "sizes", "kiosk", "pattern", "ask", "fixed",
    ];
    // objects whose keys are data, not fields
    let free = ["fields", "lastDir", "fixed"];
    let mut out = Vec::new();
    fn walk(v: &Value, at: &str, known: &[&str], free: &[&str], out: &mut Vec<(String, String)>) {
        match v {
            Value::Object(m) => {
                for (k, x) in m {
                    let p = format!("{at}.{k}");
                    if !known.contains(&k.as_str()) {
                        out.push((p.clone(), to_js_string(x).unwrap()));
                    } else if !free.contains(&k.as_str()) {
                        walk(x, &p, known, free, out);
                    }
                }
            }
            Value::Array(a) => {
                for (i, x) in a.iter().enumerate() {
                    walk(x, &format!("{at}[{i}]"), known, free, out);
                }
            }
            _ => {}
        }
    }
    walk(&v, "", &known, &free, &mut out);
    out
}

#[test]
fn unknown_fields_survive_edits_byte_for_byte() {
    let (_t, dir, s) = fake_store("edit");
    let before: Vec<_> = JSON_FILES.iter().map(|f| unknown_fields(&fs::read_to_string(dir.join(f)).unwrap())).collect();
    assert!(before.iter().map(Vec::len).sum::<usize>() >= 10, "fixture has unknown fields");
    assert!(before[0].contains(&("[0].future".into(), r#"{"tiny":1e-7,"small":0.000001,"big":1e+21,"neg":-0.5,"int":42,"list":[1,2.25,null,true,"x"]}"#.into())));

    // edit every file the way the app would
    let mut docs = s.documents().unwrap();
    docs[0].name = "서비스 계약서 (수정).pdf".into();
    docs[0].overlays[0].x += 10.0;
    docs[0].overlays.push(Item::new("a7k2m9q1x0b3", 0, 100.0, 120.0, 90.0, 30.0));
    docs[1].edited_at = Maybe::Some(now_ms());
    let mut fresh = Doc::new("새 문서.pdf", 3, 1234, Some("00".repeat(16)), now_ms());
    fresh.overlays.push(Item::new("t5n8r2w4c6d1", 2, 1.0, 2.0, 3.0, 4.0));
    docs.insert(0, fresh);
    s.save_documents(&docs).unwrap();
    let mut lib = s.library().unwrap();
    lib[0].last_used = Some(now_ms());
    lib.swap(1, 2);
    s.save_library(&lib).unwrap();
    let mut prefs = s.prefs().unwrap();
    prefs.push_recent_dir("~/Downloads");
    prefs.lang = Some("en".into());
    s.save_prefs(&prefs).unwrap();
    s.append_seal_log(SealLogRecord {
        at: now_ms(),
        file: "새 문서_봉인.pdf".into(),
        path: Maybe::Some("~/Desktop/새 문서_봉인.pdf".into()),
        size: 10,
        sha256: Maybe::Some(sha256_hex(b"x")),
        sealed: true,
        sealer: Maybe::Some(Sealer { name: Maybe::Some("김데모".into()), org: Maybe::Null, fingerprint: Maybe::Some("3F2A".into()), extra: Extra::new() }),
        doc: Maybe::Some("새 문서.pdf".into()),
        items: vec![],
        extra: Extra::new(),
    })
    .unwrap();
    let mut forms = s.forms().unwrap();
    forms[0].updated = Some(now_ms());
    s.save_forms(&forms).unwrap();

    let after: Vec<_> = JSON_FILES.iter().map(|f| unknown_fields(&fs::read_to_string(dir.join(f)).unwrap())).collect();
    for (i, f) in JSON_FILES.iter().enumerate() {
        // documents: one record was put in front, so the paths moved by one
        let want: Vec<_> = if *f == DOCUMENTS {
            before[i].iter().map(|(p, t)| (shift(p, |n| n + 1), t.clone())).collect()
        } else if *f == LIBRARY {
            before[i].iter().map(|(p, t)| (shift(p, |n| [0, 2, 1][n]), t.clone())).collect()
        } else {
            before[i].clone()
        };
        let mut want = want;
        let mut got = after[i].clone();
        want.sort();
        got.sort();
        assert_eq!(got, want, "{f}");
    }
    // the unknown key in the middle of a record stays in place
    let text = fs::read_to_string(dir.join(DOCUMENTS)).unwrap();
    assert!(text.contains(r#""name":"서비스 계약서 (수정).pdf","tags":["계약","데모"],"pages":1"#));
    assert!(fs::read_to_string(dir.join(LIBRARY)).unwrap().contains(r#""sample":false,"folder":"회사","hidden":true"#));
    // a new record is written the way the page writes one
    assert!(text.starts_with(r#"[{"id":""#));
    assert!(text.contains(r#""editedAt":null,"overlays":[{"id":""#));
    assert!(text.contains(r#""rot":0,"opacity":1,"fx":{"removeBg":false,"ink":null}}],"source":null,"copy":false,"copyHash":"00000000000000000000000000000000","export":null,"exportedOverlays":null,"exportLog":[]}"#));
    no_temp_files(&dir);
    // and it all loads again
    assert_eq!(s.documents().unwrap().len(), 3);
    assert_eq!(s.seal_log().unwrap().len(), 3);
}

#[test]
fn a_file_of_another_shape_is_never_saved_over() {
    let (_t, dir, s) = fake_store("blocked");
    let odd = r#"[{"id":"x","name":"a.pdf","pages":"three"}]"#;
    fs::write(dir.join(DOCUMENTS), odd).unwrap();
    assert!(matches!(s.documents(), Err(Error::Blocked { .. })));
    assert!(s.is_blocked(DOCUMENTS));
    assert!(matches!(s.save_documents(&[]), Err(Error::Blocked { .. })));
    assert_eq!(fs::read_to_string(dir.join(DOCUMENTS)).unwrap(), odd);
    // other files are unaffected
    s.save_forms(&s.forms().unwrap()).unwrap();
}

#[test]
fn damaged_json_is_kept_aside_and_loads_empty() {
    let (_t, dir, s) = fake_store("damaged");
    fs::write(dir.join(FORMS), "[{\"v\":1,").unwrap();
    assert!(s.forms().unwrap().is_empty());
    let kept: Vec<_> = fs::read_dir(&dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n.starts_with("forms.json.damaged-")).collect();
    assert_eq!(kept.len(), 1);
    assert_eq!(fs::read_to_string(dir.join(&kept[0])).unwrap(), "[{\"v\":1,");
    // prefs: missing or null -> defaults
    fs::write(dir.join(PREFS), "null").unwrap();
    assert_eq!(s.prefs().unwrap(), Prefs::default());
    fs::remove_file(dir.join(PREFS)).unwrap();
    assert_eq!(s.prefs().unwrap(), Prefs::default());
    s.save_prefs(&Prefs::default()).unwrap();
    assert_eq!(fs::read_to_string(dir.join(PREFS)).unwrap(), r#"{"lastDir":{},"recentDirs":[],"railHidden":false,"openAfterSave":false,"homeSide":false,"editorSide":true}"#);
    // a list file holding something else loads as empty
    fs::write(dir.join(SEAL_LOG), "{}").unwrap();
    assert!(s.seal_log().unwrap().is_empty());
}

#[test]
fn empty_store_is_created_like_use_disk() {
    let t = temp("new");
    let dir = t.join("PDF Editor");
    let s = Store::open(&dir).unwrap();
    for sub in ["docs", "thumbs", "library"] {
        assert!(dir.join(sub).is_dir());
    }
    assert!(s.documents().unwrap().is_empty() && s.library().unwrap().is_empty() && s.forms().unwrap().is_empty());
    let doc = Doc::new("a.pdf", 1, 3, Some(content_hash(b"pdf")), 1);
    s.put_copy(&doc.id, b"pdf").unwrap();
    s.put_thumb(&doc.id, &[0xFF, 0xD8, 0xFF]).unwrap();
    assert_eq!(s.copy(&doc.id).unwrap().unwrap(), b"pdf");
    s.drop_doc(&doc.id).unwrap();
    s.drop_doc(&doc.id).unwrap(); // already gone: fine
    assert!(s.copy(&doc.id).unwrap().is_none() && s.thumb(&doc.id).unwrap().is_none());
    assert!(s.copy_path("../escape").is_err() && s.thumb_path("a/b").is_err() && s.copy_path("").is_err());
    // the seal log keeps the newest 1,000
    let rec = |at| SealLogRecord { at, file: "f.pdf".into(), path: Maybe::Null, size: 1, sha256: Maybe::Null, sealed: true, sealer: Maybe::Null, doc: Maybe::Null, items: vec![], extra: Extra::new() };
    s.save_seal_log(&(0..LOG_MAX as i64).map(rec).collect::<Vec<_>>()).unwrap();
    let log = s.append_seal_log(rec(5000)).unwrap();
    assert_eq!((log.len(), log[0].at, log[LOG_MAX - 1].at), (LOG_MAX, 1, 5000));
    // samples are not saved; src never is
    let mut a: Asset = serde_json::from_str(r#"{"id":"s","kind":"draw","name":"x","src":"data:image/png;base64,AA==","mime":"image/png","w":1,"h":1,"sample":false}"#).unwrap();
    let mut b = a.clone();
    b.id = "ex".into();
    b.sample = Some(true);
    s.save_library(&[a.clone(), b]).unwrap();
    assert_eq!(fs::read_to_string(dir.join(LIBRARY)).unwrap(), r#"[{"id":"s","kind":"draw","name":"x","mime":"image/png","w":1,"h":1,"sample":false}]"#);
    a.src = None;
    assert_eq!(s.library().unwrap(), vec![a]);
}

#[test]
fn default_location_honours_home_override() {
    let home = temp("home");
    // the only test that touches the environment
    std::env::set_var(HOME_OVERRIDE_ENV, &*home);
    let s = Store::open_default().unwrap();
    let want = fs::canonicalize(&*home).unwrap().join("Library/Application Support/PDF Editor");
    assert_eq!(s.dir(), want);
    assert!(want.join("docs").is_dir());
    let m = PathMapper::for_this_process().unwrap();
    assert_eq!(m.to_os(STORE_PAGE_PATH).unwrap(), want);
    assert_eq!(m.to_page(&want.join("docs/a.pdf")).unwrap(), "~/Library/Application Support/PDF Editor/docs/a.pdf");
    assert_eq!(android_store_dir(Path::new("/data/x/files")), want);
}

#[test]
fn change_detection() {
    let dir = temp("stamp");
    let f = dir.join("a.pdf");
    fs::write(&f, b"%PDF-1.7 one").unwrap();
    let fp = fingerprint("~/a.pdf", &f, b"%PDF-1.7 one");
    assert_eq!(fp.size, Some(12));
    assert_eq!(fp.hash.get().unwrap().len(), 32);
    assert!(fp.mtime.get().unwrap() > &1.0e12);
    assert_eq!(file_state(&fp, Some(&f)), FileState::Same);
    // touched (mtime moved) but the same bytes: still the same, by hash
    let mut old = fp.clone();
    old.mtime = Maybe::Some(fp.mtime.get().unwrap() - 60_000.0);
    assert_eq!(file_state(&old, Some(&f)), FileState::Same);
    // same size, other bytes
    fs::write(&f, b"%PDF-1.7 two").unwrap();
    assert_eq!(file_state(&old, Some(&f)), FileState::Changed);
    // other size
    fs::write(&f, b"%PDF-1.7 three").unwrap();
    assert_eq!(file_state(&fp, Some(&f)), FileState::Changed);
    // no size/mtime recorded: exists is enough
    let bare = FileStamp { path: Maybe::Some("~/a.pdf".into()), ..FileStamp::default() };
    assert_eq!(file_state(&bare, Some(&f)), FileState::Same);
    fs::remove_file(&f).unwrap();
    assert_eq!(file_state(&fp, Some(&f)), FileState::Missing);
    assert_eq!(file_state(&fp, Some(&dir.join("a.pdf/inside"))), FileState::Missing);
    assert_eq!(file_state(&fp, None), FileState::Unknown);
}

#[test]
fn write_guard() {
    let t = temp("guard");
    let base = fs::canonicalize(&*t).unwrap();
    let store = base.join("PDF Editor");
    let s = Store::open(&store).unwrap();
    let mut g = s.write_guard();
    let outside = base.join("Documents");
    fs::create_dir_all(&outside).unwrap();

    // the store: anything inside, never the store itself (except mkdir), never seal/
    assert_eq!(g.check(&store.join("documents.json"), WriteOp::Write).unwrap().via, Via::AppData);
    assert_eq!(g.check(&store.join("docs/new/x.pdf"), WriteOp::Write).unwrap().via, Via::AppData);
    assert!(g.check(&store, WriteOp::Mkdir).is_ok());
    assert!(g.check(&store, WriteOp::Remove).is_err());
    assert!(g.check(&store.join("seal/key.bin"), WriteOp::Write).is_err());
    assert!(g.check(&store.join("seal"), WriteOp::Mkdir).is_err());
    // elsewhere: refused until chosen
    let picked = outside.join("contract.pdf");
    fs::write(&picked, b"%PDF").unwrap();
    let err = g.check(&picked, WriteOp::Write).unwrap_err();
    assert!(err.is_permission());
    // a file opened from the OS: that file, and a NEW .pdf next to it
    g.grant_file(&picked, true);
    assert_eq!(g.check(&picked, WriteOp::Write).unwrap(), Allowed { exclusive: false, via: Via::File });
    let next = outside.join("contract_signed.pdf");
    assert_eq!(g.check(&next, WriteOp::Write).unwrap(), Allowed { exclusive: true, via: Via::NextToOpened });
    assert!(g.check(&outside.join("notes.txt"), WriteOp::Write).is_err());
    assert!(g.check(&next, WriteOp::Remove).is_err());
    g.write(&next, b"%PDF signed").unwrap();
    assert!(matches!(g.write(&outside.join("contract_signed.pdf"), b"again"), Ok(Allowed { via: Via::File, .. })), "made this session: may be saved again");
    fs::write(outside.join("other.pdf"), b"theirs").unwrap();
    assert!(g.write(&outside.join("other.pdf"), b"mine").is_err(), "never replaces an existing file without a panel");
    assert_eq!(fs::read(outside.join("other.pdf")).unwrap(), b"theirs");
    // another spelling of a granted file (case, NFD) is the same file on macOS
    if cfg!(target_os = "macos") {
        assert!(g.check(&outside.join("CONTRACT.pdf"), WriteOp::Write).is_ok());
        let nfc = outside.join("계약.pdf");
        g.grant_file(&nfc, false);
        let nfd: String = "계약.pdf".chars().flat_map(decompose).collect();
        assert!(g.check(&outside.join(nfd), WriteOp::Write).is_ok());
    }
    // a picked folder: anything inside
    let folder = base.join("Out");
    fs::create_dir_all(&folder).unwrap();
    g.grant_folder(&folder);
    assert_eq!(g.check(&folder.join("a/b.pdf"), WriteOp::Write).unwrap().via, Via::Folder);
    assert!(g.check(&folder, WriteOp::Remove).is_err());
    // no way out through .. or a symlink
    assert!(g.check(&folder.join("../Documents/x.pdf"), WriteOp::Write).is_err());
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(&outside, folder.join("link")).unwrap();
        assert!(g.check(&folder.join("link/x.txt"), WriteOp::Write).is_err());
        std::os::unix::fs::symlink(base.join("nowhere"), folder.join("dangling")).unwrap();
        assert!(g.check(&folder.join("dangling"), WriteOp::Write).is_err());
        std::os::unix::fs::symlink(store.join("seal"), folder.join("sneak")).unwrap();
        assert!(g.check(&folder.join("sneak/key.bin"), WriteOp::Write).is_err());
    }
    // replacing or removing a folder that holds the key folder
    assert!(g.check(&store, WriteOp::Replace).is_err());
    let (files, folders, siblings) = g.granted();
    assert_eq!((files.len() >= 2, folders.len(), siblings.len()), (true, 1, 1));
}

/// "[n]rest" -> "[f(n)]rest" (only the leading index)
fn shift(p: &str, f: impl Fn(usize) -> usize) -> String {
    let end = p.find(']').unwrap();
    format!("[{}{}", f(p[1..end].parse().unwrap()), &p[end..])
}

/// Hangul syllable -> conjoining jamo (NFD), enough for the test
fn decompose(c: char) -> Vec<char> {
    let s = c as u32;
    if !(0xAC00..=0xD7A3).contains(&s) {
        return vec![c];
    }
    let i = s - 0xAC00;
    let (l, v, t) = (0x1100 + i / 588, 0x1161 + (i % 588) / 28, i % 28);
    let mut out = vec![char::from_u32(l).unwrap(), char::from_u32(v).unwrap()];
    if t > 0 {
        out.push(char::from_u32(0x11A7 + t).unwrap());
    }
    out
}
