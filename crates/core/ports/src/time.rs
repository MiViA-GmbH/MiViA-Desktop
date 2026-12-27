use jiff::civil::DateTime;
use jiff::tz::Offset;
use mivia_domain::ids::Timestamp;
use mivia_domain::naming::Stamp;

fn instant(at: Timestamp) -> jiff::Timestamp {
    let nearest = if at.0 < 0 {
        jiff::Timestamp::MIN
    } else {
        jiff::Timestamp::MAX
    };
    jiff::Timestamp::from_millisecond(at.0).unwrap_or(nearest)
}

fn utc(at: Timestamp) -> DateTime {
    Offset::UTC.to_datetime(instant(at))
}

fn date_time(stamp: Stamp) -> Option<DateTime> {
    DateTime::new(
        stamp.year.cast_signed(),
        stamp.month.cast_signed(),
        stamp.day.cast_signed(),
        stamp.hour.cast_signed(),
        stamp.minute.cast_signed(),
        0,
        0,
    )
    .ok()
}

pub fn iso_utc(at: Timestamp) -> String {
    format!("{:.3}", instant(at))
}

pub fn utc_date(at: Timestamp) -> String {
    utc(at).date().to_string()
}

pub fn utc_stamp(at: Timestamp) -> Stamp {
    let utc = utc(at);
    Stamp {
        year: utc.year().cast_unsigned(),
        month: utc.month().cast_unsigned(),
        day: utc.day().cast_unsigned(),
        hour: utc.hour().cast_unsigned(),
        minute: utc.minute().cast_unsigned(),
    }
}

pub fn parse_iso_utc(text: &str) -> Option<Timestamp> {
    let at: jiff::Timestamp = text.parse().ok()?;
    Some(Timestamp(at.as_millisecond()))
}

pub fn offset_minutes(local: Stamp, utc: Stamp) -> i64 {
    date_time(local)
        .zip(date_time(utc))
        .map_or(0, |(local, utc)| local.duration_since(utc).as_mins())
}

pub fn iso_with_offset(at: Timestamp, offset_minutes: i64) -> String {
    let offset = i32::try_from(offset_minutes * 60)
        .ok()
        .and_then(|seconds| Offset::from_seconds(seconds).ok())
        .unwrap_or(Offset::UTC);
    format!("{:.0}", instant(at).display_with_offset(offset))
}
