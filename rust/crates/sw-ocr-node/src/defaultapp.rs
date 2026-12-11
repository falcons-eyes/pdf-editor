//! The default PDF app (desktop/src/defaultapp.js): `pdfHandler()` and `setPdfHandler(appPath)`.
//! macOS: NSWorkspace for the PDF content type. Elsewhere `pdfHandler` is null and `setPdfHandler` rejects "unsupported".

use napi::{Env, JsObject, Result};
use napi_derive::napi;

/// The path of the app that opens PDFs (e.g. "/Applications/Sealworks.app"), or null when there is none.
#[napi]
pub fn pdf_handler() -> Option<String> {
    imp::pdf_handler()
}

/// Makes the app at `appPath` the default for PDFs; rejects with the system's error text.
#[napi(ts_return_type = "Promise<void>")]
pub fn set_pdf_handler(env: Env, app_path: String) -> Result<JsObject> {
    imp::set_pdf_handler(env, app_path)
}

#[cfg(target_os = "macos")]
mod imp {
    use block2::RcBlock;
    use napi::{Env, JsObject, Result};
    use napi::{Error, Status};
    use objc2::rc::Retained;
    use objc2::{sel, runtime::NSObjectProtocol};
    use objc2_app_kit::NSWorkspace;
    use objc2_foundation::{NSError, NSString, NSURL};
    use objc2_uniform_type_identifiers::UTType;
    use std::sync::mpsc;

    // Apple's linker on macOS 27 (ld 27106) writes the LINKEDIT string pool 4-byte aligned when the indirect symbol
    // table has an odd length, and dyld then refuses the addon ("mis-aligned LINKEDIT string pool"). Touching one
    // more libSystem data symbol adds one table entry. desktop/scripts/build-ocr.mjs checks the result, so if
    // another dependency change flips the parity again, the build fails there instead of at app start.
    extern "C" {
        static __stdoutp: *mut std::ffi::c_void;
    }
    pub fn pdf_handler() -> Option<String> {
        if unsafe { std::ptr::read_volatile(&raw const __stdoutp) }.is_null() {
            return None;
        }
        let ws = NSWorkspace::sharedWorkspace();
        let pdf = UTType::typeWithIdentifier(&NSString::from_str("com.adobe.pdf"))?;
        let url = ws.URLForApplicationToOpenContentType(&pdf)?;
        url.path().map(|p| p.to_string()).filter(|p| !p.is_empty())
    }

    pub fn set_pdf_handler(env: Env, app_path: String) -> Result<JsObject> {
        let (deferred, promise) = env.create_deferred::<(), _>()?;
        let (tx, rx) = mpsc::channel::<std::result::Result<(), String>>();
        let started = start(&app_path, tx);
        std::thread::spawn(move || {
            let outcome = match started {
                Err(e) => Err(e),
                Ok(()) => rx.recv().unwrap_or_else(|_| Err("no answer from the system".into())),
            };
            match outcome {
                Ok(()) => deferred.resolve(|_| Ok(())),
                Err(e) => deferred.reject(Error::new(Status::GenericFailure, e)),
            }
        });
        Ok(promise)
    }

    fn start(app_path: &str, tx: mpsc::Sender<std::result::Result<(), String>>) -> std::result::Result<(), String> {
        let ws = NSWorkspace::sharedWorkspace();
        let responds = ws.respondsToSelector(sel!(setDefaultApplicationAtURL:toOpenContentType:completionHandler:));
        if !responds {
            return Err("unsupported: this macOS cannot change the default app from here".into());
        }
        let pdf = UTType::typeWithIdentifier(&NSString::from_str("com.adobe.pdf"))
            .ok_or_else(|| "the PDF content type is unknown".to_string())?;
        let url: Retained<NSURL> = NSURL::fileURLWithPath(&NSString::from_str(app_path));
        let block = RcBlock::new(move |err: *mut NSError| {
            let r = if err.is_null() {
                Ok(())
            } else {
                Err(unsafe { &*err }.localizedDescription().to_string())
            };
            let _ = tx.send(r);
        });
        ws.setDefaultApplicationAtURL_toOpenContentType_completionHandler(&url, &pdf, Some(&block));
        Ok(())
    }
}

#[cfg(not(target_os = "macos"))]
mod imp {
    use napi::{Env, JsObject, Result};
    use napi::{Error, Status};

    pub fn pdf_handler() -> Option<String> {
        None
    }

    pub fn set_pdf_handler(env: Env, _app_path: String) -> Result<JsObject> {
        // never resolved, so the resolver type can't be inferred: name it
        let (deferred, promise) = env.create_deferred::<(), fn(Env) -> Result<()>>()?;
        deferred.reject(Error::new(Status::GenericFailure, "unsupported"));
        Ok(promise)
    }
}
