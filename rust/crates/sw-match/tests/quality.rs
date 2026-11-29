mod common;
use common::*;
use sw_match::quality::assess;
use sw_match::validate::{account_len_ok, invoice_sum_ok, rrn_date_ok};

#[test]
fn blur_is_measured() {
    let sharp = photo(&page(LEASE), 0.0, 0.0, 95);
    let blurred = photo(&page(LEASE), 0.0, 3.0, 95);
    let (a, b) = (assess(&sharp), assess(&blurred));
    assert!(a.blur > 2.0 * b.blur, "{} vs {}", a.blur, b.blur);
    assert!(b.retake && !a.retake, "{a:?} {b:?}");
}

#[test]
fn glare_is_measured() {
    let mut img = photo(&page(LEASE), 0.0, 0.0, 95);
    let (w, h) = (img.width() as f32, img.height() as f32);
    for (x, y, p) in img.enumerate_pixels_mut() {
        if ((x as f32 - w / 2.0) / 300.0).powi(2) + ((y as f32 - h / 2.0) / 250.0).powi(2) < 1.0 {
            *p = image::Rgba([255, 255, 255, 255]);
        }
    }
    // the paper itself is white too, so glare counts only blown-out pixels *with no texture around them* is
    // not attempted; what is measured is the share of pure-white pixels on a photo whose paper is not pure white
    let mut grey_paper = page(LEASE);
    grey_paper.pixels_mut().for_each(|p| if p[0] > 240 { *p = image::Rgba([232, 230, 224, 255]) });
    let mut shot = photo(&grey_paper, 0.0, 0.0, 95);
    let (w2, h2) = (shot.width() as f32, shot.height() as f32);
    for (x, y, p) in shot.enumerate_pixels_mut() {
        if ((x as f32 - w2 / 2.0) / 300.0).powi(2) + ((y as f32 - h2 / 2.0) / 250.0).powi(2) < 1.0 {
            *p = image::Rgba([255, 255, 255, 255]);
        }
    }
    let q = assess(&shot);
    assert!(q.glare > 0.08 && q.retake, "{q:?}");
    let _ = img;
}

#[test]
fn cut_page_is_measured() {
    let full = photo(&page(LEASE), 0.0, 0.0, 95);
    let cut = image::imageops::crop_imm(&full, 0, 0, full.width() - 200, full.height()).to_image();
    assert!(assess(&cut).cut, "{:?}", assess(&cut));
    assert!(!assess(&full).cut, "{:?}", assess(&full));
}

#[test]
fn validators() {
    assert!(rrn_date_ok("900101-1234567"));
    assert!(!rrn_date_ok("991332-1234567"));
    assert!(rrn_date_ok("040229-3234567")); // 2004 leap day
    assert!(!rrn_date_ok("050229-3234567"));
    assert!(account_len_ok("한빛은행", "110234567890"));
    assert!(!account_len_ok("한빛은행", "11023456789"));
    assert!(account_len_ok("모르는은행", "123")); // unknown bank: no check
    assert!(invoice_sum_ok(&[3, 4], 7));
    assert!(!invoice_sum_ok(&[3, 4], 8));
}
