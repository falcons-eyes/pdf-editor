//! Seal tests: port of desktop/test/seal.mjs, plus cross-compatibility with the current app
//! (files and stores made by desktop/src/*.js, Electron 45 safeStorage) and, when node is installed,
//! the current JS verifier on files sealed here. Never touches the real store or Keychain item.

use std::path::{Path, PathBuf};
use std::process::Command;
use sw_seal::protect::chromium::MacWithPassword;
use sw_seal::*;

fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../fixtures/seal")
}
fn desktop() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../desktop")
}
fn fx(n: &str) -> Vec<u8> {
    std::fs::read(fixtures().join(n)).unwrap()
}
fn tmp(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sw-seal-test-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    // tests never see the real store
    std::env::set_var("PDFE_HOME_OVERRIDE", &d);
    d
}
fn copy_dir(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        if e.file_type().unwrap().is_dir() {
            copy_dir(&e.path(), &to.join(e.file_name()));
        } else {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}
fn status(b: &[u8]) -> Status {
    verify(b).unwrap().status
}
fn which(cmd: &str) -> bool {
    Command::new(cmd).arg("--version").output().map(|o| o.status.success()).unwrap_or(false)
        || Command::new(cmd).arg("version").output().map(|o| o.status.success()).unwrap_or(false)
}
fn contains(h: &[u8], n: &[u8]) -> bool {
    h.windows(n.len()).any(|w| w == n)
}
fn ok(label: &str, cond: bool, detail: impl std::fmt::Display) {
    println!("{} {label} {detail}", if cond { "ok  " } else { "FAIL" });
    assert!(cond, "{label}: {detail}");
}

/// a classic incremental update: a new /Info object, xref section and trailer with /Prev (seal.mjs `appendUpdate`)
fn append_update(pdf: &[u8]) -> Vec<u8> {
    let s = String::from_utf8_lossy(pdf).into_owned();
    let sx = s.rfind("startxref").unwrap();
    let prev: usize = s[sx + 9..].split_whitespace().next().unwrap().parse().unwrap();
    let doc = lopdf::Document::load_mem(pdf).unwrap();
    let root = doc.trailer.get(b"Root").unwrap().as_reference().unwrap();
    let size = doc.trailer.get(b"Size").unwrap().as_i64().unwrap();
    let head = format!("\n{size} 0 obj\n<< /Producer (edited later) >>\nendobj\n");
    let obj_at = pdf.len() + 1;
    let xref_at = pdf.len() + head.len();
    let tail = format!(
        "xref\n{size} 1\n{obj_at:010} 00000 n \ntrailer\n<< /Size {} /Root {} {} R /Info {size} 0 R /Prev {prev} >>\nstartxref\n{xref_at}\n%%EOF\n",
        size + 1,
        root.0,
        root.1
    );
    [pdf, head.as_bytes(), tail.as_bytes()].concat()
}

const NO_AI_XMP_START: &str = "<?xpacket begin=";

#[test]
fn certificate_and_identity() {
    let id = Identity::create("홍길동", Some("테스트 주식회사"), Some("hong@example.com")).unwrap();
    let d = describe_cert(&id.cert_der).unwrap();
    let years = (d.info.not_after.unwrap() - d.info.not_before.unwrap()) as f64 / (365.25 * 86400e3);
    ok("certificate: subject, self-signed, ours, 10 years", d.info.name == "홍길동" && d.info.org.as_deref() == Some("테스트 주식회사") && d.info.email.as_deref() == Some("hong@example.com") && d.self_signed && d.ours && (years - 10.0).abs() < 0.01, years);
    let k = id.key();
    ok("certificate: RSA-2048", matches!(k, keys::PrivKey::Rsa(r) if rsa::traits::PublicKeyParts::size(r) == 256), "");
    let eku = d.info.extensions.iter().find(|(o, _)| o == "2.5.29.37").map(|(_, v)| v.clone()).unwrap();
    ok("certificate: EKU emailProtection + Adobe document signing", contains(&eku, &sw_seal::der::oid("1.3.6.1.5.5.7.3.4")) && contains(&eku, &sw_seal::der::oid("1.2.840.113583.1.1.5")), "");
    let fp = id.fingerprint();
    ok("fingerprint format", fp.len() == 79 && fp.split(' ').count() == 16 && fp.split(' ').all(|g| g.len() == 4 && g.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase())), fp);
    // openssl reads our certificate, if present
    if which("openssl") {
        let d = tmp("cert");
        std::fs::write(d.join("c.der"), &id.cert_der).unwrap();
        let o = Command::new("openssl").args(["x509", "-inform", "DER", "-in"]).arg(d.join("c.der")).args(["-noout", "-text"]).output().unwrap();
        let t = String::from_utf8_lossy(&o.stdout);
        ok("openssl parses the certificate", o.status.success() && t.contains("Digital Signature, Non Repudiation") && t.contains("CA:FALSE") && t.contains("Sealworks seal"), t.lines().find(|l| l.contains("Subject:")).unwrap_or(""));
        let _ = std::fs::remove_dir_all(d);
    }
}

#[test]
fn seal_and_verify_statuses() {
    let id = Identity::create("홍길동", Some("테스트 주식회사"), None).unwrap();
    let plain = fx("plain.pdf");
    let o = SealOptions { name: Some("홍길동".into()), reason: Some("계약서 (최종)".into()), location: Some("Seoul".into()), ..Default::default() };
    let sealed = seal_pdf(&plain, id.key(), &id.cert_der, &[], &o).unwrap();
    let v = verify_pdf(&sealed, &VerifyOptions { my_fingerprint: Some(id.fingerprint().into()), trusted: vec![] }).unwrap();
    let s0 = &v.signatures[0];
    ok("sealed: intact, mine, certify", v.status == Status::Intact && v.signatures.len() == 1 && s0.mine && s0.certify && s0.doc_mdp == Some(1) && s0.digest_ok && s0.signature_ok && s0.covers_whole_file && s0.self_signed, format!("{s0:?}"));
    ok("sealed: name, org, reason, location, time", s0.name == "홍길동" && s0.org.as_deref() == Some("테스트 주식회사") && s0.reason.as_deref() == Some("계약서 (최종)") && s0.location.as_deref() == Some("Seoul") && s0.signed_at.unwrap() > 0, "");
    ok("sealed: incremental (original bytes kept)", sealed.starts_with(&plain), "");
    ok(
        "sealed: PAdES subfilter, DocMDP P=1, /Perms, ESIC",
        contains(&sealed, b"/SubFilter /ETSI.CAdES.detached") && contains(&sealed, b"/TransformMethod /DocMDP") && contains(&sealed, b"/P 1") && contains(&sealed, b"/Perms <</DocMDP") && contains(&sealed, b"/ESIC"),
        "",
    );
    let re = lopdf::Document::load_mem(&sealed).unwrap();
    ok("sealed: still a PDF with the same pages", re.get_pages().len() == 2, "");
    ok("verify without an identity: not mine", !verify(&sealed).unwrap().signatures[0].mine, "");
    let tv = verify_pdf(&sealed, &VerifyOptions { my_fingerprint: None, trusted: vec![(id.fingerprint().replace(' ', "").to_lowercase(), "Hong".into())] }).unwrap();
    ok("trusted fingerprint -> label", tv.signatures[0].trusted.as_deref() == Some("Hong"), "");

    let mut flipped = sealed.clone();
    flipped[30] ^= 1;
    ok("one byte flipped inside the covered range -> invalid", status(&flipped) == Status::Invalid, "");
    // change a byte of the RSA signature value (the last bytes of the DER before the zero padding)
    let br_at = sealed.windows(14).position(|w| w == b"/ByteRange [0 ").unwrap() + 14;
    let head = String::from_utf8(sealed[br_at..br_at + 40].to_vec()).unwrap();
    let nums: Vec<usize> = head.split([' ', ']']).take(2).map(|x| x.parse().unwrap()).collect();
    let cms_hex = String::from_utf8(sealed[nums[0] + 1..nums[1] - 1].to_vec()).unwrap();
    let cms_len = 4 + usize::from_str_radix(&cms_hex[4..8], 16).unwrap();
    let at = nums[0] + 1 + (cms_len - 10) * 2;
    let mut in_gap = sealed.clone();
    in_gap[at] = if in_gap[at] == b'0' { b'1' } else { b'0' };
    ok("signature value changed -> invalid", cms_hex.starts_with("3082") && status(&in_gap) == Status::Invalid, "");
    let updated = append_update(&sealed);
    ok("incremental update appended -> modified", status(&updated) == Status::Modified, "");
    ok("trailing newline only -> still intact", status(&[&sealed[..], b"\r\n"].concat()) == Status::Intact, "");
    ok("unsigned PDF -> none", status(&plain) == Status::None, "");
    let rnd: Vec<u8> = (0..4096u32).map(|i| (i.wrapping_mul(2654435761) >> 13) as u8).collect();
    ok("random bytes -> none", status(&rnd) == Status::None, "");
    ok("empty input -> none", status(&[]) == Status::None, "");
    let junk = b"%PDF-1.7\n1 0 obj\n<< /Type /Sig /ByteRange [0 10 20 30] /Contents <00ff> >>\nendobj\n%%EOF\n";
    ok("bogus signature dictionary -> invalid (no throw)", status(junk) == Status::Invalid, "");
    ok("truncated sealed file -> invalid", status(&sealed[..sealed.len() - 200]) == Status::Invalid, "");
    let resealed = seal_pdf(&sealed, id.key(), &id.cert_der, &[], &SealOptions::default()).unwrap();
    let rv = verify(&resealed).unwrap();
    ok("re-sealing replaces the old seal", rv.status == Status::Intact && rv.signatures.len() == 1, format!("{:?} {}", rv.status, rv.signatures.len()));
    let e = seal_pdf(b"not a pdf", id.key(), &id.cert_der, &[], &SealOptions::default()).unwrap_err();
    ok("sealing garbage -> EINVAL", e.code() == Code::EINVAL, &e);

    // xref-stream input (object streams, as the page saves) -> xref-stream update
    let objstm = fx("plain-objstm.pdf");
    let so = seal_pdf(&objstm, id.key(), &id.cert_der, &[], &SealOptions::default()).unwrap();
    ok("object-stream PDF: sealed intact, update is an xref stream", status(&so) == Status::Intact && contains(&so[objstm.len()..], b"/Type /XRef"), "");
    ok("object-stream PDF: lopdf reads the update", lopdf::Document::load_mem(&so).unwrap().get_pages().len() == 2, "");
}

#[test]
fn no_ai_notice() {
    let id = Identity::create("Kim", None, None).unwrap();
    let noai = fx("noai.pdf");
    let v0 = verify(&noai).unwrap();
    ok("No AI notice, unsealed -> Unsealed", v0.status == Status::None && v0.ai_notice == Some(AiNotice::Unsealed), format!("{:?}", v0.ai_notice));
    let sealed = seal(noai.clone(), &id, "Sealed with Sealworks").unwrap();
    let v = verify(&sealed).unwrap();
    let md = sw_seal::xmp::metadata_of(&lopdf::Document::load_mem(&sealed).unwrap()).unwrap();
    let md0 = sw_seal::xmp::metadata_of(&lopdf::Document::load_mem(&noai).unwrap()).unwrap();
    ok("No AI notice: /Metadata survives sealing, byte for byte", md == md0 && md.starts_with(NO_AI_XMP_START), "");
    ok("No AI notice: sealed -> intact, Covered", v.status == Status::Intact && v.signatures[0].covers_whole_file && v.ai_notice == Some(AiNotice::Covered), "");
    ok("No AI notice: changed after sealing -> Changed", verify(&append_update(&sealed)).unwrap().ai_notice == Some(AiNotice::Changed), "");
    ok("no notice -> None", verify(&seal(fx("plain.pdf"), &id, "x").unwrap()).unwrap().ai_notice.is_none(), "");
    // the current app's sealed No AI file
    let js = verify(&fx("js-sealed-noai.pdf")).unwrap();
    ok("JS-sealed No AI file -> intact, Covered", js.status == Status::Intact && js.ai_notice == Some(AiNotice::Covered), "");
}

#[test]
fn other_tools_and_multiple_signatures() {
    let f = std::fs::read(desktop().join("test/fixtures/pyhanko-certified-plus-approval.pdf")).unwrap();
    let fv = verify(&f).unwrap();
    let s = &fv.signatures;
    ok(
        "pyHanko: certification + approval -> intact",
        fv.status == Status::Intact && s.len() == 2 && s[0].certify && !s[0].covers_whole_file && !s[1].certify && s[1].covers_whole_file && s.iter().all(|x| x.digest_ok && x.signature_ok),
        s.iter().map(|x| format!("{}{} ", x.name, if x.certify { " (certify)" } else { "" })).collect::<String>(),
    );
    let mut ff = f.clone();
    ff[200] ^= 1;
    ok("pyHanko: tampered -> invalid", status(&ff) == Status::Invalid, "");
    let later = verify(&std::fs::read(desktop().join("test/fixtures/p1-sealed-plus-later-signature.pdf")).unwrap()).unwrap();
    ok(
        "P=1 seal + a later signature -> modified",
        later.status == Status::Modified && later.signatures.len() == 2 && later.signatures[0].certify && later.signatures[0].doc_mdp == Some(1) && later.signatures.iter().all(|x| x.digest_ok && x.signature_ok),
        format!("{:?}", later.status),
    );
    // the same, but the later update also drops the catalog's /Perms (made by desktop/test/seal.mjs's
    // stripPermsAndSign): the seal's own /Reference still says "no changes"
    let stripped = verify(&std::fs::read(desktop().join("test/fixtures/p1-sealed-perms-removed-plus-later-signature.pdf")).unwrap()).unwrap();
    let s = &stripped.signatures;
    ok(
        "P=1 seal + /Perms removed + a later signature over everything -> modified",
        stripped.status == Status::Modified && s.len() == 2 && s.iter().all(|x| x.digest_ok && x.signature_ok) && !s[0].covers_whole_file && s[1].covers_whole_file,
        format!("{:?} {}", stripped.status, s.iter().map(|x| format!("{} certify={} ", x.name, x.certify)).collect::<String>()),
    );
}

#[test]
fn files_sealed_by_the_current_app_verify() {
    let fp = String::from_utf8(fx("js-fingerprint.txt")).unwrap().trim().to_string();
    let v = verify_pdf(&fx("js-sealed.pdf"), &VerifyOptions { my_fingerprint: Some(fp.clone()), trusted: vec![] }).unwrap();
    let s = &v.signatures[0];
    ok(
        "JS-sealed (pdf-lib + @signpdf, node crypto) -> intact in Rust",
        v.status == Status::Intact && v.signatures.len() == 1 && s.mine && s.certify && s.name == "홍길동" && s.org.as_deref() == Some("테스트 주식회사") && s.reason.as_deref() == Some("계약서 (최종)") && s.location.as_deref() == Some("Seoul") && s.fingerprint == fp,
        format!("{s:?}"),
    );
    // and Rust can re-seal it (the old seal is replaced)
    let id = Identity::create("Lee", None, None).unwrap();
    let r = verify(&seal(fx("js-sealed.pdf"), &id, "again").unwrap()).unwrap();
    ok("re-seal a JS-sealed file in Rust -> intact, one seal", r.status == Status::Intact && r.signatures.len() == 1 && r.signatures[0].name == "Lee", "");
}

#[test]
fn stores_made_by_the_current_app_open() {
    // file protection (PDFEK1F + key.secret), as the JS app writes without a keyring
    let d = tmp("jsstore");
    copy_dir(&fixtures().join("js-store"), &d.join("store"));
    let st = IdentityStore::new(d.join("store/seal"), None);
    let pi = st.identity().unwrap();
    let fp = String::from_utf8(fx("js-fingerprint.txt")).unwrap().trim().to_string();
    ok("JS store (file): identity", pi.fingerprint == fp && pi.name == "홍길동" && pi.protected.as_deref() == Some("file") && !pi.imported, format!("{pi:?}"));
    let sv = st.verify(&st.sign(&fx("plain.pdf"), None, None, "en").unwrap(), vec![]).unwrap();
    ok("JS store (file): Rust seals with the JS-made key -> intact, mine", sv.status == Status::Intact && sv.signatures[0].mine && sv.signatures[0].reason.as_deref() == Some("Sealed with Sealworks"), "");

    // Electron 45 safeStorage ("os", macOS format) made with Chromium's mock keychain ("mock_password")
    let raw = fx("electron45-safestorage-mac-mockkeychain.bin");
    let s = SafeStorage::decrypt_string(&MacWithPassword(b"mock_password".to_vec()), &raw).unwrap();
    ok("Electron 45 safeStorage blob (macOS v10) decrypts", s == "SGVsbG8gZnJvbSBFbGVjdHJvbiBzYWZlU3RvcmFnZQ==", &s);
    copy_dir(&fixtures().join("electron-os-store"), &d.join("os"));
    let os = IdentityStore::new(d.join("os/seal"), Some(Box::new(OsProtector(MacWithPassword(b"mock_password".to_vec())))));
    let id = os.unlock().unwrap();
    ok("Electron store (os, macOS): key opens, matches the certificate", id.public.protected.as_deref() == Some("os") && id.public.name == "Kim Minji", format!("{:?}", id.public));
    let v = os.verify(&os.sign(&fx("plain.pdf"), Some("migrated"), None, "ko").unwrap(), vec![]).unwrap();
    ok("Electron store (os): Rust seals -> intact, mine", v.status == Status::Intact && v.signatures[0].mine, "");
    let wrong = IdentityStore::new(d.join("os/seal"), Some(Box::new(OsProtector(MacWithPassword(b"other".to_vec())))));
    let e = wrong.unlock().unwrap_err();
    ok("wrong keychain password -> EIO", e.code() == Code::EIO && e.localized("en") == "EIO: the sealer key can't be unlocked", &e);
    let none = IdentityStore::new(d.join("os/seal"), None);
    ok("os-protected key without OS protection -> EIO", none.unlock().unwrap_err().code() == Code::EIO, "");
    // a new key written by Rust in the Electron format, read back
    let blob = OsProtector(MacWithPassword(b"mock_password".to_vec())).wrap(b"\x30\x03\x02\x01\x00").unwrap();
    ok("Rust writes PDFEK1O v10 blobs", blob.starts_with(b"PDFEK1Ov10") || blob.starts_with(b"PDFEK1O\nv10"), "");
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn p12_import_export() {
    let fp = String::from_utf8(fx("js-fingerprint.txt")).unwrap().trim().to_string();
    let c = import_p12(&fx("js-backup.p12"), "pw-테스트").unwrap();
    ok("import the current app's .p12 backup (forge, 3DES, SHA-1 MAC)", fingerprint_of(&c.cert_der) == fp, "");
    ok("import: wrong password -> EPASSWORD", import_p12(&fx("js-backup.p12"), "x").unwrap_err().code() == Code::EPASSWORD, "");
    ok("import garbage -> EINVAL", import_p12(&[0x30, 0x03, 1, 2, 3], "x").unwrap_err().code() == Code::EINVAL, "");
    let id = Identity::create("Park", None, Some("park@example.com")).unwrap();
    let b = export_p12(&id.key_pkcs8(), &id.cert_der, &[], "pw-테스트", "Park (Sealworks)").unwrap();
    let back = import_p12(&b, "pw-테스트").unwrap();
    ok("export -> import: same certificate and key", back.cert_der == id.cert_der && back.key_der == id.key_pkcs8(), "");
    ok("export without password -> EINVAL", export_p12(&id.key_pkcs8(), &id.cert_der, &[], "", "x").unwrap_err().code() == Code::EINVAL, "");

    if !which("openssl") {
        println!("note: openssl not found, openssl interop checks skipped");
        return;
    }
    let d = tmp("p12");
    let run = |args: &[&str]| -> std::process::Output { Command::new("openssl").args(args).current_dir(&d).output().unwrap() };
    let r1 = run(&["req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", "rsa.key", "-out", "rsa.crt", "-days", "365", "-subj", "/O=OpenSSL Test/CN=OpenSSL Signer"]);
    let r2 = run(&["req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:P-256", "-nodes", "-keyout", "ec.key", "-out", "ec.crt", "-days", "365", "-subj", "/CN=OpenSSL EC"]);
    assert!(r1.status.success() && r2.status.success());
    let der_of = |f: &str| {
        let o = run(&["x509", "-in", f, "-outform", "DER"]);
        o.stdout
    };
    let ofp = fingerprint_of(&der_of("rsa.crt"));
    let p12 = |name: &str, extra: &[&str], pass: &str| -> Option<Vec<u8>> {
        let mut a = vec!["pkcs12", "-export"];
        a.extend_from_slice(extra);
        let po = format!("pass:{pass}");
        a.extend_from_slice(&["-out", name, "-passout", &po]);
        let o = run(&a);
        if !o.status.success() {
            println!("note: openssl pkcs12 {extra:?} failed: {}", String::from_utf8_lossy(&o.stderr).lines().next().unwrap_or(""));
            return None;
        }
        Some(std::fs::read(d.join(name)).unwrap())
    };
    let mut cases = vec![
        ("modern (PBES2/AES-256, default MAC)", p12("m.p12", &["-inkey", "rsa.key", "-in", "rsa.crt"], "secret"), "secret", ofp.clone()),
        ("empty password", p12("e.p12", &["-inkey", "rsa.key", "-in", "rsa.crt"], ""), "", ofp.clone()),
        ("non-ASCII password", p12("k.p12", &["-inkey", "rsa.key", "-in", "rsa.crt"], "비밀번호"), "비밀번호", ofp.clone()),
        ("EC P-256", p12("ec.p12", &["-inkey", "ec.key", "-in", "ec.crt"], "secret"), "secret", fingerprint_of(&der_of("ec.crt"))),
        ("legacy (RC2-40/3DES, SHA-1 MAC)", p12("l.p12", &["-legacy", "-inkey", "rsa.key", "-in", "rsa.crt"], "secret"), "secret", ofp.clone()),
        ("PBMAC1 (RFC 9579)", p12("pb.p12", &["-pbmac1_pbkdf2", "-inkey", "rsa.key", "-in", "rsa.crt"], "secret"), "secret", ofp.clone()),
        ("SHA-512 MAC, AES-128", p12("s5.p12", &["-macalg", "sha512", "-keypbe", "AES-128-CBC", "-certpbe", "AES-128-CBC", "-inkey", "rsa.key", "-in", "rsa.crt"], "secret"), "secret", ofp.clone()),
    ];
    for (label, file, pass, want) in cases.drain(..) {
        let Some(file) = file else { continue };
        let got = import_p12(&file, pass);
        ok(&format!("import openssl .p12: {label}"), got.as_ref().map(|g| fingerprint_of(&g.cert_der) == want).unwrap_or(false), got.err().map(|e| e.to_string()).unwrap_or_default());
    }
    ok("import openssl .p12: wrong password -> EPASSWORD", import_p12(&std::fs::read(d.join("m.p12")).unwrap(), "nope").unwrap_err().code() == Code::EPASSWORD, "");
    // EC key seals too
    let ec = import_p12(&std::fs::read(d.join("ec.p12")).unwrap(), "secret").unwrap();
    let eci = Identity::from_parts(&ec.key_der, &ec.cert_der, vec![]).unwrap();
    let ec_sealed = seal(fx("plain.pdf"), &eci, "ec").unwrap();
    ok("EC key from a .p12 seals -> intact", status(&ec_sealed) == Status::Intact, "");
    std::fs::write(d.join("ec-sealed.pdf"), &ec_sealed).unwrap();
    // our export reads back in openssl
    std::fs::write(d.join("ours.p12"), export_p12(&id.key_pkcs8(), &id.cert_der, &[], "backup password", "Sealworks seal").unwrap()).unwrap();
    let mut info = run(&["pkcs12", "-in", "ours.p12", "-info", "-nokeys", "-passin", "pass:backup password"]);
    if !info.status.success() {
        info = run(&["pkcs12", "-legacy", "-in", "ours.p12", "-info", "-nokeys", "-passin", "pass:backup password"]);
    }
    let t = String::from_utf8_lossy(&info.stdout).into_owned() + &String::from_utf8_lossy(&info.stderr);
    ok("our .p12 opens in openssl (3DES key bag, SHA-1 MAC)", t.contains("BEGIN CERTIFICATE") && t.contains("friendlyName: Sealworks seal"), t.lines().next().unwrap_or(""));
    let k = run(&["pkcs12", "-legacy", "-in", "ours.p12", "-nocerts", "-nodes", "-passin", "pass:backup password"]);
    ok("openssl decrypts our key bag", String::from_utf8_lossy(&k.stdout).contains("PRIVATE KEY"), "");

    // openssl cms signatures (DER detached and BER -stream attached) verify, like pdfsig.js tests
    for stream in [false, true] {
        let mut sign = |covered: &[&[u8]]| -> Result<Vec<u8>> {
            std::fs::write(d.join("covered.bin"), covered.concat()).unwrap();
            let mut a = vec!["cms", "-sign", "-binary"];
            if stream {
                a.push("-stream");
            }
            a.extend_from_slice(&["-outform", "DER", "-md", "sha256", "-signer", "rsa.crt", "-inkey", "rsa.key", "-in", "covered.bin", "-out", "cms.der"]);
            let o = run(&a);
            assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
            Ok(std::fs::read(d.join("cms.der")).unwrap())
        };
        let out = sw_seal::sign::seal_pdf_with(&fx("plain.pdf"), 8192, &SealOptions::default(), &mut sign).unwrap();
        let v = verify(&out).unwrap();
        ok(
            &format!("openssl cms {} signature -> intact", if stream { "(BER, -stream, attached content)" } else { "(DER, detached)" }),
            v.status == Status::Intact && v.signatures[0].name == "OpenSSL Signer" && v.signatures[0].org.as_deref() == Some("OpenSSL Test") && v.signatures[0].signed_at.unwrap_or(0) > 0,
            v.signatures[0].error.clone().unwrap_or_default(),
        );
    }
    let _ = std::fs::remove_dir_all(d);
}

#[test]
fn identity_store() {
    let d = tmp("store");
    let dir = d.join("store/seal");
    let st = IdentityStore::new(&dir, None);
    let plain = fx("plain.pdf");
    ok("store: no identity yet", st.identity().is_none(), "");
    ok("store: sign without identity -> ENOENT", st.sign(&plain, None, None, "en").unwrap_err().localized("en") == "ENOENT: there is no sealer identity yet", "");
    ok("store: export without identity -> ENOENT", st.export_identity("x").unwrap_err().code() == Code::ENOENT, "");
    let sid = st.create_identity("  Kim  ", None, Some("kim@example.com"), false).unwrap();
    ok("store: createIdentity", sid.name == "Kim" && sid.email.as_deref() == Some("kim@example.com") && !sid.imported && sid.protected.as_deref() == Some("file") && sid.not_after.unwrap() > sw_seal::time::now_ms(), format!("{sid:?}"));
    let meta: serde_json::Value = serde_json::from_slice(&std::fs::read(dir.join("identity.json")).unwrap()).unwrap();
    let keys: Vec<&String> = meta.as_object().unwrap().keys().collect();
    ok("store: identity.json as the app writes it", meta["version"] == 1 && meta["protected"] == "file" && meta["createdAt"].is_i64(), format!("{keys:?}"));
    ok("store: not a PDF -> EINVAL", st.sign(b"not a pdf", None, None, "en").unwrap_err().localized("en") == "EINVAL: not a readable PDF", "");
    ok("store: second create -> EEXIST", st.create_identity("x", None, None, false).unwrap_err().code() == Code::EEXIST, "");
    ok("store: empty name -> EINVAL", st.create_identity("  ", None, None, true).unwrap_err().code() == Code::EINVAL, "");
    ok("store: bad e-mail -> EINVAL", st.create_identity("x", None, Some("nope"), true).unwrap_err().localized("en") == "EINVAL: not a valid e-mail address", "");
    let key_bin = std::fs::read(dir.join("key.bin")).unwrap();
    ok("store: key is not stored in the clear", !contains(&key_bin, b"PRIVATE") && key_bin.starts_with(b"PDFEK1F\n"), "");
    let ss = st.sign(&plain, None, None, "en").unwrap();
    let sv = st.verify(&ss, vec![]).unwrap();
    ok("store: sign -> verify intact + mine", sv.status == Status::Intact && sv.signatures[0].mine && sv.signatures[0].reason.as_deref() == Some("Sealed with Sealworks"), "");
    let ko = st.verify(&st.sign(&plain, None, None, "ko").unwrap(), vec![]).unwrap();
    ok("store: Korean default reason", ko.signatures[0].reason.as_deref() == Some("Sealworks로 봉인함"), "");
    let bk = st.export_identity("pw").unwrap();
    ok("store: export without password -> EINVAL", st.export_identity("").unwrap_err().code() == Code::EINVAL, "");
    st.remove_identity().unwrap();
    ok("store: removed", st.identity().is_none() && !st.verify(&ss, vec![]).unwrap().signatures[0].mine, "");
    let e = st.import_identity(&bk, "nope").unwrap_err();
    ok("store: import wrong password -> EPASSWORD (ko)", e.localized("ko") == "EPASSWORD: 비밀번호가 맞지 않습니다", e.localized("ko"));
    ok("store: messages follow the language", st.sign(b"x", None, None, "ko").unwrap_err().localized("ko") == "ENOENT: 봉인하는 사람 정보가 아직 없습니다", "");
    let rid = st.import_identity(&bk, "pw").unwrap();
    ok("store: import own backup -> same fingerprint, not 'imported'", rid.fingerprint == sid.fingerprint && !rid.imported && rid.name == "Kim", format!("{rid:?}"));
    ok("store: restored key seals", st.verify(&st.sign(&plain, None, None, "en").unwrap(), vec![]).unwrap().signatures[0].mine, "");
    // the JS app reads a store written here? (its createSeal on the same folder) -> checked in js_cross
    let _ = std::fs::remove_dir_all(d);
}

/// Files sealed here verify with the current JS verifier (desktop/src/pdfsig.js), and a store written
/// here opens in the JS seal code (file protection). Skipped without node or desktop/node_modules.
#[test]
fn js_verifier_accepts_rust_seals() {
    if !which("node") || !desktop().join("node_modules/pdf-lib").exists() {
        println!("note: node or desktop/node_modules missing, JS cross-check skipped");
        return;
    }
    let d = tmp("jscross");
    let id = Identity::create("홍길동", Some("테스트 주식회사"), Some("hong@example.com")).unwrap();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("plain", seal(fx("plain.pdf"), &id, "계약서 (최종)").unwrap()),
        ("objstm", seal(fx("plain-objstm.pdf"), &id, "Sealed with Sealworks").unwrap()),
        ("noai", seal(fx("noai.pdf"), &id, "Sealed with Sealworks").unwrap()),
        ("resealed-js", seal(fx("js-sealed.pdf"), &id, "again").unwrap()),
    ];
    for (n, b) in &cases {
        std::fs::write(d.join(format!("{n}.pdf")), b).unwrap();
    }
    // a store written by Rust, opened by seal.js
    let st = IdentityStore::new(d.join("store/seal"), None);
    let pi = st.create_identity("Rust Sealer", Some("Example Co."), None, false).unwrap();
    let script = r#"
const path = require("node:path"), fs = require("node:fs");
const [desktop, dir, names, fp] = process.argv.slice(1);
const sig = require(path.join(desktop, "src", "pdfsig.js"));
const { createSeal } = require(path.join(desktop, "src", "seal.js"));
const { PDFDocument } = require(path.join(desktop, "node_modules", "pdf-lib"));
(async () => {
  const out = {};
  for (const n of names.split(",")) {
    const b = fs.readFileSync(path.join(dir, n + ".pdf"));
    const v = await sig.verifyPdf(b);
    const pages = (await PDFDocument.load(b)).getPageCount();
    out[n] = { status: v.status, n: v.signatures.length, certify: v.signatures[0]?.certify, docMdp: v.signatures[0]?.docMdp, name: v.signatures[0]?.name, error: v.signatures[0]?.error, pages };
  }
  const store = createSeal({ dir: path.join(dir, "store", "seal"), useOs: false });
  const id = await store.identity();
  const plain = fs.readFileSync(path.join(dir, "plain.pdf"));
  const sv = await store.verify(await store.sign(plain, { lang: "en" }));
  out.store = { fp: id.fingerprint === fp, name: id.name, protected: id.protected, sealed: sv.status, mine: sv.signatures[0].mine };
  console.log(JSON.stringify(out));
})().catch((e) => { console.error(e); process.exit(1); });
"#;
    let names = cases.iter().map(|c| c.0).collect::<Vec<_>>().join(",");
    let o = Command::new("node").arg("-e").arg(script).arg(desktop()).arg(&d).arg(&names).arg(&pi.fingerprint).output().unwrap();
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let r: serde_json::Value = serde_json::from_slice(&o.stdout).unwrap();
    println!("{r}");
    for (n, _) in &cases {
        let x = &r[n];
        ok(&format!("JS verifier: Rust-sealed {n} -> intact, 1 certification (P=1), pdf-lib opens"), x["status"] == "intact" && x["n"] == 1 && x["certify"] == true && x["docMdp"] == 1 && x["pages"] == 2, x);
    }
    ok("JS seal.js opens a Rust-written store and seals with it", r["store"]["fp"] == true && r["store"]["name"] == "Rust Sealer" && r["store"]["sealed"] == "intact" && r["store"]["mine"] == true, &r["store"]);
    // keep the outputs for pyhanko (validate_pyhanko.py) when asked
    if let Ok(keep) = std::env::var("SW_SEAL_KEEP") {
        let k = PathBuf::from(keep);
        std::fs::create_dir_all(&k).unwrap();
        for (n, b) in &cases {
            std::fs::write(k.join(format!("rust-{n}.pdf")), b).unwrap();
        }
        std::fs::write(k.join("rust-cert.pem"), sw_seal::cert::pem_of(&id.cert_der)).unwrap();
        // an "os"-protected store in the Electron macOS format (mock keychain password), for the Electron probe
        let _ = std::fs::remove_dir_all(k.join("os-store"));
        let os = IdentityStore::new(k.join("os-store/seal"), Some(Box::new(OsProtector(MacWithPassword(b"mock_password".to_vec())))));
        os.create_identity("Rust Os Sealer", None, None, false).unwrap();
    }
    let _ = std::fs::remove_dir_all(d);
}

/// macOS Keychain protector with a throwaway item (never the real "Sealworks Safe Storage").
/// Opt-in: SW_SEAL_KEYCHAIN_TEST=1 (it adds and removes an item in the login keychain).
#[cfg(target_os = "macos")]
#[test]
fn macos_keychain_throwaway_item() {
    if std::env::var("SW_SEAL_KEYCHAIN_TEST").as_deref() != Ok("1") {
        println!("note: set SW_SEAL_KEYCHAIN_TEST=1 to run the Keychain test");
        return;
    }
    use sw_seal::protect::macos::MacKeychain;
    let service = format!("sw-seal-test-{} Safe Storage", std::process::id());
    let kc = MacKeychain::with_item(&service, "sw-seal-test");
    let p = OsProtector(kc);
    let key = Identity::create("Keychain Test", None, None).unwrap().key_pkcs8();
    let blob = p.wrap(&key).unwrap();
    ok("Keychain (throwaway item): wrap -> PDFEK1O v10", blob.starts_with(b"PDFEK1O\nv10"), "");
    ok("Keychain (throwaway item): unwrap", p.unwrap(&blob).unwrap() == key, "");
    // a fresh protector reads the stored password back
    let p2 = OsProtector(MacKeychain::with_item(&service, "sw-seal-test"));
    ok("Keychain (throwaway item): another instance unwraps", p2.unwrap(&blob).unwrap() == key, "");
    p2.0.delete_item().unwrap();
    let p3 = OsProtector(MacKeychain::with_item(&service, "sw-seal-test"));
    ok("Keychain item removed -> EIO", p3.unwrap(&blob).unwrap_err().code() == Code::EIO, "");
}

/// Seals every PDF in the folders named by SW_SEAL_CORPUS (comma-separated) and checks each verifies
/// intact; with SW_SEAL_KEEP the sealed files are written there (for the JS verifier and pyHanko).
#[test]
fn corpus() {
    let Ok(dirs) = std::env::var("SW_SEAL_CORPUS") else { return };
    let id = Identity::create("Corpus Sealer", Some("Example Co."), None).unwrap();
    let keep = std::env::var("SW_SEAL_KEEP").ok().map(PathBuf::from);
    if let Some(k) = &keep {
        std::fs::create_dir_all(k.join("corpus")).unwrap();
        std::fs::write(k.join("corpus-cert.pem"), sw_seal::cert::pem_of(&id.cert_der)).unwrap();
    }
    let (mut n, mut bad) = (0, 0);
    for dir in dirs.split(',') {
        for e in std::fs::read_dir(dir).unwrap() {
            let p = e.unwrap().path();
            if p.extension().map(|x| x != "pdf").unwrap_or(true) {
                continue;
            }
            let b = std::fs::read(&p).unwrap();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            let before = verify(&b).map(|v| v.status);
            match seal(b.clone(), &id, "corpus") {
                Ok(s) => {
                    let v = verify(&s).unwrap();
                    let pages_in = lopdf::Document::load_mem(&b).map(|d| d.get_pages().len()).unwrap_or(0);
                    let pages_out = lopdf::Document::load_mem(&s).map(|d| d.get_pages().len()).unwrap_or(0);
                    let incremental = s.starts_with(&b);
                    let good = v.status == Status::Intact && v.signatures.len() == 1 && pages_in == pages_out;
                    println!("{} {name}: before {before:?}, {} -> {:?}, {} sig(s), pages {pages_in}->{pages_out}", if good { "ok  " } else { "FAIL" }, if incremental { "incremental" } else { "rewritten" }, v.status, v.signatures.len());
                    if !good {
                        bad += 1;
                    }
                    if let Some(k) = &keep {
                        std::fs::write(k.join("corpus").join(&name), &s).unwrap();
                    }
                }
                Err(e) => println!("note {name}: not sealed ({e})"),
            }
            n += 1;
        }
    }
    println!("{n} files, {bad} failed");
    assert_eq!(bad, 0);
}

/// Mutated and truncated sealed files never panic the verifier or the sealer.
#[test]
fn hostile_input_does_not_panic() {
    let id = Identity::create("Fuzz", None, None).unwrap();
    let base = seal(fx("plain-objstm.pdf"), &id, "x").unwrap();
    let mut s: u64 = 0x9e3779b97f4a7c15;
    let mut rnd = || {
        s ^= s << 13;
        s ^= s >> 7;
        s ^= s << 17;
        s
    };
    let mut statuses = std::collections::HashMap::new();
    for i in 0..600 {
        let mut b = base.clone();
        match i % 3 {
            0 => {
                for _ in 0..1 + rnd() % 4 {
                    let at = (rnd() as usize) % b.len();
                    b[at] = rnd() as u8;
                }
            }
            1 => b.truncate((rnd() as usize) % b.len()),
            _ => {
                let at = (rnd() as usize) % b.len();
                let n = (rnd() as usize % 64).min(b.len() - at);
                b.drain(at..at + n);
            }
        }
        let v = verify(&b).unwrap();
        *statuses.entry(v.status.as_str()).or_insert(0) += 1;
        if i % 10 == 0 {
            let _ = seal(b, &id, "x");
        }
    }
    println!("mutations: {statuses:?}");
    assert!(statuses.get("intact").copied().unwrap_or(0) < 600);
}
