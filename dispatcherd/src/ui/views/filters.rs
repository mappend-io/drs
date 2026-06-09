use askama::Values;
use humansize::{BINARY, format_size};

#[askama::filter_fn]
pub fn human_bytes(bytes: i64, _env: &dyn Values) -> askama::Result<String> {
    Ok(format_size(bytes as u64, BINARY))
}

#[askama::filter_fn]
pub fn human_duration_ms(ms: i64, _env: &dyn Values) -> askama::Result<String> {
    let ms_val = ms as u64;
    let d = if ms_val >= 60_000 {
        // Drop sub-second precision for anything over a minute
        std::time::Duration::from_secs(ms_val / 1000)
    } else {
        std::time::Duration::from_millis(ms_val)
    };
    Ok(humantime::format_duration(d).to_string())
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
