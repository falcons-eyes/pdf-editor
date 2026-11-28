//! Local time without a time-zone crate (libc's localtime_r, or localtime_s on Windows).

pub struct Local {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub hour: u32,
    pub min: u32,
}

pub fn local_from_ms(ms: i64) -> Local {
    let t: libc::time_t = (ms / 1000) as libc::time_t;
    let mut tm: libc::tm = unsafe { std::mem::zeroed() };
    #[cfg(not(windows))]
    unsafe { libc::localtime_r(&t, &mut tm) };
    #[cfg(windows)]
    unsafe { libc::localtime_s(&mut tm, &t) };
    Local { year: tm.tm_year + 1900, month: (tm.tm_mon + 1) as u32, day: tm.tm_mday as u32, hour: tm.tm_hour as u32, min: tm.tm_min as u32 }
}

pub fn now_local() -> Local {
    local_from_ms(sw_model::now_ms())
}

/// "11. 28." / "11/28" (the signature's default name: `toLocaleDateString({ month: "numeric", day: "numeric" })`)
pub fn short_date(lang: sw_i18n::Lang) -> String {
    let l = now_local();
    match lang {
        sw_i18n::Lang::Ko => format!("{}. {}.", l.month, l.day),
        sw_i18n::Lang::En => format!("{}/{}", l.month, l.day),
    }
}

/// Today as the date stamp writes it.
pub fn today_text(lang: sw_i18n::Lang) -> String {
    let l = now_local();
    sw_pdf::stamp::day_text(lang == sw_i18n::Lang::Ko, l.year, l.month, l.day)
}

/// "2026. 11. 28. 14:05" / "Nov 28, 2026, 14:05"
pub fn date_time(lang: sw_i18n::Lang, ms: i64) -> String {
    let l = local_from_ms(ms);
    format!("{} {:02}:{:02}", sw_pdf::stamp::day_text(lang == sw_i18n::Lang::Ko, l.year, l.month, l.day), l.hour, l.min)
}

pub fn human_size(n: u64) -> String {
    if n >= 1 << 20 {
        format!("{:.1} MB", n as f64 / (1u64 << 20) as f64)
    } else {
        format!("{} KB", (n + 1023) / 1024)
    }
}
