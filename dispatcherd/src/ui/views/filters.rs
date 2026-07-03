use askama::Values;
use humansize::{BINARY, format_size};

#[askama::filter_fn]
pub fn human_bytes(bytes: i64, _env: &dyn Values) -> askama::Result<String> {
    Ok(format_size(bytes.max(0) as u64, BINARY))
}

#[askama::filter_fn]
pub fn human_mib(mib: i32, _env: &dyn Values) -> askama::Result<String> {
    Ok(format_size((mib.max(0) as u64) << 20, BINARY))
}

#[askama::filter_fn]
pub fn human_duration_ms(ms: i64, _env: &dyn Values) -> askama::Result<String> {
    let ms_val = ms.max(0) as u64;
    let d = if ms_val >= 60_000 {
        // Drop sub-second precision for anything over a minute
        std::time::Duration::from_secs(ms_val / 1000)
    } else {
        std::time::Duration::from_millis(ms_val)
    };
    Ok(humantime::format_duration(d).to_string())
}

#[askama::filter_fn]
pub fn human_duration_m(m: i32, _env: &dyn Values) -> askama::Result<String> {
    let m_val = m.max(0) as u64;
    let d = std::time::Duration::from_mins(m_val);
    Ok(humantime::format_duration(d).to_string())
}

#[askama::filter_fn]
pub fn iso_timestamp(
    dt: &chrono::DateTime<chrono::Utc>,
    _env: &dyn Values,
) -> askama::Result<String> {
    Ok(dt.to_rfc3339())
}

#[askama::filter_fn]
pub fn human_timestamp(
    dt: &chrono::DateTime<chrono::Utc>,
    _env: &dyn Values,
) -> askama::Result<String> {
    Ok(dt.format("%b %-d, %Y %H:%M:%S").to_string())
}

#[askama::filter_fn]
pub fn time_ago(dt: &chrono::DateTime<chrono::Utc>, _env: &dyn Values) -> askama::Result<String> {
    let delta = chrono::Utc::now() - *dt;
    let secs = delta.num_seconds();
    let result = if secs < 60 {
        "Just now".to_string()
    } else if secs < 3600 {
        format!("{}m ago", secs / 60)
    } else if secs < 86400 {
        format!("{}h ago", secs / 3600)
    } else {
        dt.format("%b %-d, %Y %H:%M:%S").to_string()
    };
    Ok(result)
}

#[askama::filter_fn]
pub fn commas(val: &impl std::fmt::Display, _env: &dyn Values) -> askama::Result<String> {
    let s = val.to_string();
    let (int_part, dec_part) = match s.split_once('.') {
        Some((i, d)) => (i, Some(d)),
        None => (s.as_str(), None),
    };

    let formatted: String = int_part
        .as_bytes()
        .rchunks(3)
        .rev()
        .map(|chunk| std::str::from_utf8(chunk).unwrap())
        .collect::<Vec<_>>()
        .join(",");

    match dec_part {
        Some(d) => Ok(format!("{formatted}.{d}")),
        None => Ok(formatted),
    }
}

#[askama::filter_fn]
pub fn heartbeat_status_bg(
    last: &chrono::DateTime<chrono::Utc>,
    _env: &dyn Values,
) -> askama::Result<&'static str> {
    let age = chrono::Utc::now() - *last;
    Ok(if age < chrono::Duration::minutes(2) {
        "bg-green-600/10"
    } else if age < chrono::Duration::minutes(4) {
        "bg-yellow-600/10"
    } else {
        "bg-gray-600/10"
    })
}

#[askama::filter_fn]
pub fn heartbeat_status_fg(
    last: &chrono::DateTime<chrono::Utc>,
    _env: &dyn Values,
) -> askama::Result<&'static str> {
    let age = chrono::Utc::now() - *last;
    Ok(if age < chrono::Duration::minutes(2) {
        "text-green-600"
    } else if age < chrono::Duration::minutes(4) {
        "text-yellow-600"
    } else {
        "text-gray-600"
    })
}
