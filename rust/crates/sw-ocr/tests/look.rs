use image::{Rgb, RgbImage};
use sw_ocr::look::{apply, Look};
fn one(px: [u8; 3], look: Look, b: i8, c: i8) -> [u8; 3] { let mut i = RgbImage::from_pixel(1, 1, Rgb(px)); apply(&mut i, look, b, c); i.get_pixel(0, 0).0 }
fn near(a: [u8; 3], e: [u8; 3]) { for k in 0..3 { assert!((a[k] as i16 - e[k] as i16).abs() <= 1, "{a:?} vs {e:?}"); } }

#[test] fn orig_at_zero_changes_nothing() { near(one([12, 130, 250], Look::Orig, 0, 0), [12, 130, 250]); }
#[test] fn brightness_multiplies() { near(one([100, 100, 100], Look::Orig, 50, 0), [150, 150, 150]); }
#[test] fn contrast_pivots_on_half() { near(one([64, 191, 128], Look::Orig, 0, 50), [32, 223, 128]); }
#[test] fn gray_uses_filter_effects_luminance() { near(one([255, 0, 0], Look::Gray, 0, 0), [43, 43, 43]); }
#[test] fn color_whitens_paper() { near(one([228, 226, 220], Look::Color, 0, 0), [255, 255, 255]); }
#[test] fn color_keeps_red_ink_red() { let p = one([180, 40, 40], Look::Color, 0, 0); assert!(p[0] > 200 && p[1] < 30 && p[2] < 30, "{p:?}"); }
#[test] fn bw_is_left_to_clean_scan() { near(one([12, 130, 250], Look::Bw, 30, 30), [12, 130, 250]); }
#[test] fn codes_round_trip() { assert_eq!(Look::from_code(1), Some(Look::Color)); assert_eq!(Look::from_code(4), None); }
