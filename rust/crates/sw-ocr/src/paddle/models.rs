//! Model files: where they are, their pinned SHA-256s, and the recognizer's dictionary.

use crate::{Error, Result};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// `(file name, size in bytes, sha256)` of each file `fetch-models.sh` gets from PaddlePaddle on Hugging Face.
pub const PINNED: [(&str, u64, &str); 4] = [
    ("det.onnx", 4_826_518, "a431985659dc921974177a95adcfbb90fd9e51989a5e04d70d0b75f597b6e61d"),
    ("det.yml", 903, "98069072e1b6b37d727fd9d9f11725faa46d6ea0de012f2ed26caea011c37699"),
    ("rec.onnx", 13_418_787, "92f0b7785e64fc9090106a241cf4c1eb97472824558272751b88a2a4476d3a08"),
    ("rec.yml", 96_039, "f757fa1c40e99edcf27e9cce879b93eb2a51fa46f5ef39095689b8c37dd75998"),
];

#[derive(Clone, Debug)]
pub struct ModelFiles {
    pub det: PathBuf,
    pub det_yml: PathBuf,
    pub rec: PathBuf,
    pub rec_yml: PathBuf,
}

impl ModelFiles {
    pub fn in_dir(dir: &Path) -> Self {
        ModelFiles { det: dir.join("det.onnx"), det_yml: dir.join("det.yml"), rec: dir.join("rec.onnx"), rec_yml: dir.join("rec.yml") }
    }

    /// `SW_OCR_MODELS` if set, else this crate's `models/` folder (development).
    pub fn default_dir() -> PathBuf {
        std::env::var_os("SW_OCR_MODELS").map(PathBuf::from).unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("models"))
    }

    fn paths(&self) -> [&Path; 4] {
        [&self.det, &self.det_yml, &self.rec, &self.rec_yml]
    }
}

/// Every file exists with the pinned size and SHA-256; otherwise `ModelMismatch` naming the first bad file.
pub fn verify(files: &ModelFiles) -> Result<()> {
    for (path, (name, size, sum)) in files.paths().into_iter().zip(PINNED) {
        let bytes = std::fs::read(path).map_err(|e| Error::ModelMismatch(format!("{name}: {e}")))?;
        if bytes.len() as u64 != size {
            return Err(Error::ModelMismatch(format!("{name}: {} bytes, expected {size}", bytes.len())));
        }
        let got = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect::<String>();
        if got != sum {
            return Err(Error::ModelMismatch(format!("{name}: sha256 {got}")));
        }
    }
    Ok(())
}

/// The `character_dict` list of a recognizer's `inference.yml`: the `  - ` lines right after it, with YAML
/// single- and double-quoted scalars unquoted. Class `i + 1` of the model is entry `i` (0 is the CTC blank).
pub fn load_dictionary(rec_yml: &Path) -> Result<Vec<String>> {
    let text = std::fs::read_to_string(rec_yml).map_err(|e| Error::ModelMismatch(format!("rec.yml: {e}")))?;
    let mut lines = text.lines().skip_while(|l| l.trim_end() != "  character_dict:");
    if lines.next().is_none() {
        return Err(Error::ModelMismatch("rec.yml: no character_dict".into()));
    }
    let mut out = Vec::new();
    for l in lines {
        let Some(v) = l.strip_prefix("  - ") else { break };
        out.push(unquote(v)?);
    }
    if out.is_empty() {
        return Err(Error::ModelMismatch("rec.yml: empty character_dict".into()));
    }
    Ok(out)
}

fn unquote(v: &str) -> Result<String> {
    let bad = || Error::ModelMismatch(format!("rec.yml: cannot read entry {v:?}"));
    if let Some(s) = v.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')) {
        return Ok(s.replace("''", "'"));
    }
    if let Some(s) = v.strip_prefix('"').and_then(|s| s.strip_suffix('"')) {
        let mut out = String::new();
        let mut it = s.chars();
        while let Some(c) = it.next() {
            if c != '\\' {
                out.push(c);
                continue;
            }
            match it.next().ok_or_else(bad)? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                '0' => out.push('\0'),
                'u' => {
                    let h: String = it.by_ref().take(4).collect();
                    out.push(u32::from_str_radix(&h, 16).ok().and_then(char::from_u32).ok_or_else(bad)?);
                }
                'U' => {
                    let h: String = it.by_ref().take(8).collect();
                    out.push(u32::from_str_radix(&h, 16).ok().and_then(char::from_u32).ok_or_else(bad)?);
                }
                'x' => {
                    let h: String = it.by_ref().take(2).collect();
                    out.push(u32::from_str_radix(&h, 16).ok().and_then(char::from_u32).ok_or_else(bad)?);
                }
                c => out.push(c), // \" \\ \/ and the like
            }
        }
        return Ok(out);
    }
    Ok(v.to_string())
}
