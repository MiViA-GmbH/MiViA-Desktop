use std::io;

use prost::Message;
use tonic::Status;

use crate::app::AppError;
use crate::v1::{Problem, ProblemKind, Text};

#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum CallError {
    #[error("unknown method")]
    UnknownMethod,
    #[error("{0}")]
    InvalidPayload(String),
    #[error("{}", .0.shown("en"))]
    Failed(Problem),
}

impl CallError {
    pub fn failed(kind: ProblemKind, text: impl Into<Text>) -> Self {
        Self::Failed(Problem::new(kind, text))
    }
}

impl From<AppError> for CallError {
    fn from(error: AppError) -> Self {
        let kind = match error {
            AppError::Gone | AppError::Offline(_) => ProblemKind::Connection,
            AppError::NotAllowed(_) | AppError::NotFound(_) | AppError::Refused(_) => {
                ProblemKind::Other
            }
        };
        Self::failed(kind, error.to_string())
    }
}

impl From<io::Error> for CallError {
    fn from(error: io::Error) -> Self {
        Self::failed(ProblemKind::Other, error.to_string())
    }
}

impl From<CallError> for Status {
    fn from(error: CallError) -> Self {
        let message = error.to_string();
        match error {
            CallError::UnknownMethod => Self::unimplemented(message),
            CallError::InvalidPayload(_) => Self::invalid_argument(message),
            CallError::Failed(problem) => Self::with_details(
                tonic::Code::FailedPrecondition,
                message,
                problem.encode_to_vec().into(),
            ),
        }
    }
}

pub fn problem_of(status: &Status) -> Problem {
    let sent = Problem::decode(status.details()).ok();
    sent.filter(|problem| problem.text.is_some())
        .unwrap_or_else(|| Problem::new(ProblemKind::Other, status.message()))
}

#[cfg(test)]
mod tests {
    use super::{CallError, Problem, ProblemKind, Status, Text, problem_of};

    #[test]
    fn a_problem_keeps_its_kind_and_both_languages() {
        let text = Text::new("No license", "Keine Lizenz");
        let sent = Problem::new(ProblemKind::License, text);
        let status = Status::from(CallError::Failed(sent.clone()));
        assert_eq!(status.message(), "No license");
        assert_eq!(problem_of(&status), sent);
        assert_eq!(sent.shown("de"), "Keine Lizenz");

        let plain = problem_of(&Status::internal("broken"));
        assert_eq!(plain.kind(), ProblemKind::Other);
        assert_eq!(plain.shown("de"), "broken");
    }
}
