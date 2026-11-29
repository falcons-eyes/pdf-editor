mod common;
use common::*;

#[cfg(feature = "paddle-rec")]
mod with_models {
    use super::*;
    use sw_match::ink::InkKind;
    use sw_match::print::build_print;
    use sw_match::roundtrip::{check_returned, Original, Verdict};

    fn original() -> Original {
        let pdf = image_pdf(&page(LEASE));
        Original { print: build_print(&pdf, &paddle()).unwrap(), pdf: Some(pdf) }
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn signature_and_red_stamp_found() {
        let e = paddle();
        let mut signed = page(LEASE);
        pen(&mut signed, 700.0, 1500.0);
        stamp(&mut signed, 1050.0, 1520.0);
        let rt = check_returned(&e, &e, &[original()], &[photo(&signed, 1.5, 0.5, 85)], None).unwrap();
        let ink = &rt.pages[0].ink;
        assert_eq!(ink.iter().filter(|i| i.kind == InkKind::Pen).count(), 1, "{:?}", ink.iter().map(|i| (i.kind, i.box_orig)).collect::<Vec<_>>());
        assert_eq!(ink.iter().filter(|i| i.kind == InkKind::Stamp).count(), 1);
        let st = ink.iter().find(|i| i.kind == InkKind::Stamp).unwrap();
        // stamp centre 1050,1520 px at 150 dpi → 504, 729.6 pt
        let (cx, cy) = ((st.box_orig[0] + st.box_orig[2]) / 2.0, (st.box_orig[1] + st.box_orig[3]) / 2.0);
        assert!((cx - 504.0).abs() < 10.0 && (cy - 729.6).abs() < 10.0, "{cx},{cy}");
        assert_eq!(rt.verdict, Verdict::InkOnly);
        assert!(rt.ink_checked);
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn clean_scan_has_no_ink() {
        let e = paddle();
        let rt = check_returned(&e, &e, &[original()], &[photo(&page(LEASE), 1.5, 0.6, 80)], None).unwrap();
        assert!(rt.pages[0].ink.is_empty(), "{:?}", rt.pages[0].ink.iter().map(|i| (i.kind, i.box_orig)).collect::<Vec<_>>());
    }

    #[test]
    #[ignore = "needs models: run fetch-models.sh"]
    fn print_only_means_ink_not_checked() {
        let e = paddle();
        let o = Original { pdf: None, ..original() };
        let rt = check_returned(&e, &e, &[o], &[photo(&page(LEASE), 1.0, 0.5, 85)], None).unwrap();
        assert!(!rt.ink_checked);
    }
}
