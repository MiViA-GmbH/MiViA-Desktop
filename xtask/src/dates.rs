use jiff::Timestamp;
use jiff::civil::Date;
use jiff::tz::Offset;

pub(crate) fn today() -> Date {
    Offset::UTC.to_datetime(Timestamp::now()).date()
}

pub(crate) fn date(text: &str) -> Option<Date> {
    text.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::date;

    #[test]
    fn only_days_of_the_calendar_are_dates() {
        assert_eq!(date("2026-10-12"), Some(jiff::civil::date(2026, 10, 12)));
        for text in ["2026-02-31", "2026-13-01", "soon", ""] {
            assert_eq!(date(text), None, "{text}");
        }
    }
}
