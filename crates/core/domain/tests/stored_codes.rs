use mivia_domain::naming::Language;
use mivia_domain::output::{Format, ProbeResult};
use mivia_domain::report::OmittedReason;

fn assert_codes<T>(codes: &[(T, &str)])
where
    T: Copy + std::fmt::Debug + PartialEq + std::str::FromStr + Into<&'static str>,
{
    for (value, code) in codes {
        assert_eq!((*value).into(), *code);
        assert_eq!(code.parse::<T>().ok(), Some(*value));
    }
    assert!("from-the-future".parse::<T>().is_err());
}

#[test]
fn codes_kept_in_the_database_and_sent_to_the_server_never_change() {
    assert_codes(&[(Language::En, "en"), (Language::De, "de")]);
    assert_codes(&[(Format::Pdf, "pdf"), (Format::Csv, "csv")]);
    assert_codes(&[
        (ProbeResult::Ok, "ok"),
        (ProbeResult::CreateOnly, "create-only"),
        (ProbeResult::Denied, "denied"),
    ]);
    assert_codes(&[
        (OmittedReason::Failed, "FAILED"),
        (OmittedReason::Rejected, "REJECTED"),
        (OmittedReason::Unavailable, "UNAVAILABLE"),
        (OmittedReason::Lost, "LOST"),
        (OmittedReason::Cancelled, "CANCELLED"),
    ]);
}
