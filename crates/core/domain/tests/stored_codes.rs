use mivia_domain::batch::ClosureReason;
use mivia_domain::label::LabelRule;
use mivia_domain::naming::Language;
use mivia_domain::output::{Format, ProbeResult};
use mivia_domain::report::{OmittedReason, SaveProblem};

fn assert_codes<T>(codes: &[(T, &str)])
where
    T: std::fmt::Debug + std::fmt::Display + PartialEq + std::str::FromStr,
{
    for (value, code) in codes {
        assert_eq!(value.to_string(), *code);
        assert_eq!(code.parse::<T>().ok().as_ref(), Some(value));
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
    assert_codes(&[
        (LabelRule::Auto, "auto"),
        (LabelRule::Range, "range"),
        (LabelRule::Folder, "folder"),
    ]);
}

#[test]
fn codes_only_written_to_the_database_never_change() {
    let closed = [
        (ClosureReason::QuietPeriod, "quiet_period"),
        (ClosureReason::Cap, "cap"),
        (ClosureReason::Manual, "manual"),
        (ClosureReason::Restart, "restart"),
        (ClosureReason::AccountSwitch, "account_switch"),
        (ClosureReason::OneOff, "one_off"),
    ];
    for (reason, code) in closed {
        assert_eq!(reason.to_string(), code);
    }
    let problems = [
        (SaveProblem::Unreachable, "unreachable"),
        (SaveProblem::Denied, "denied"),
        (SaveProblem::DiskFull, "disk_full"),
        (SaveProblem::Busy, "busy"),
        (SaveProblem::Moved, "moved"),
    ];
    for (problem, code) in problems {
        assert_eq!(problem.to_string(), code);
    }
}
