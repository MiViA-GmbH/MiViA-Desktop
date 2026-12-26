use mivia_plugin_host::Status;
use mivia_plugin_sdk::v1::{Series, WaitReason, WorkState};
use mivia_ports::ipc::error::AppError;
use mivia_ports::ipc::history::HistoryCursor;
use mivia_ports::ipc::screens::HoldKind;
use mivia_ports::ipc::views::{BatchItem, BatchSummary, OriginView};
use mivia_ports::store::StoreError;

pub(super) const SITE: &str = "plugin";
const MAX_NOTICE: usize = 300;

pub(super) fn refused(error: AppError) -> Status {
    Status::failed_precondition(error.code.unwrap_or(error.message))
}

pub(super) fn unread(error: &StoreError) -> Status {
    Status::internal(format!("{error:?}"))
}

pub(super) fn missing(what: &str) -> Status {
    Status::not_found(format!("{what} not found"))
}

pub(super) const fn waiting(kind: HoldKind) -> WaitReason {
    match kind {
        HoldKind::Offline => WaitReason::Offline,
        HoldKind::ServiceUnavailable => WaitReason::ServiceUnavailable,
        HoldKind::NetworkBlocked => WaitReason::NetworkBlocked,
        HoldKind::AccessKey
        | HoldKind::AccountBlocked
        | HoldKind::AdminScope
        | HoldKind::MissingScopes => WaitReason::SignIn,
        HoldKind::License => WaitReason::License,
        HoldKind::ClientTooOld => WaitReason::AppTooOld,
    }
}

pub(super) fn series(summary: BatchSummary) -> Series {
    Series {
        folder_id: match summary.origin {
            OriginView::Folder { folder_id } => Some(folder_id),
            OriginView::OneOff => None,
        },
        id: summary.id,
        name: summary.label,
        open: summary.open,
        opened_at: summary.opened_at,
        closed_at: summary.closed_at,
        images: summary.counts.files,
        images_failed: summary.counts.failed,
        images_active: summary.counts.active,
    }
}

pub(super) fn image_state(item: &BatchItem) -> WorkState {
    let has = |states: &[&str]| {
        item.computations
            .iter()
            .any(|computation| states.contains(&computation.state.as_str()))
    };
    if has(&["queued", "submitting", "computing"]) {
        WorkState::Active
    } else if has(&["done"]) || matches!(item.state.as_str(), "known_file" | "copy_in_batch") {
        WorkState::Done
    } else if item.reason.is_some() || !item.computations.is_empty() || item.state == "vanished" {
        WorkState::Failed
    } else {
        WorkState::Active
    }
}

pub(super) fn part_state(state: &str) -> WorkState {
    match state {
        "saved" => WorkState::Done,
        "requested" => WorkState::Active,
        _ => WorkState::Failed,
    }
}

pub(super) fn image_id(series: &str, item: &str) -> String {
    format!("{series}-{item}")
}

pub(super) fn split_image(id: &str) -> Result<(&str, &str), Status> {
    id.split_once('-').ok_or_else(|| missing("image"))
}

pub(super) fn page(token: &str) -> Result<Option<HistoryCursor>, Status> {
    if token.is_empty() {
        return Ok(None);
    }
    let (id, key) = token
        .split_once(':')
        .ok_or_else(|| Status::invalid_argument("the page token is not valid"))?;
    Ok(Some(HistoryCursor {
        key: key.to_owned(),
        id: id.to_owned(),
    }))
}

pub(super) fn capped(text: &str) -> String {
    text.chars().take(MAX_NOTICE).collect()
}

#[cfg(test)]
mod tests {
    use mivia_ports::ipc::views::ComputationItem;

    use super::{BatchItem, WorkState, image_state};

    #[test]
    fn an_image_is_active_only_while_something_is_left_to_do() {
        let state = |state: &str, computations: &[&str]| {
            let computation = |state: &&str| ComputationItem {
                id: "1".to_owned(),
                model_choice_key: "m".to_owned(),
                state: (*state).to_owned(),
                reason: None,
            };
            image_state(&BatchItem {
                id: "1".to_owned(),
                label: "a.png".to_owned(),
                state: state.to_owned(),
                reason: None,
                computations: computations.iter().map(computation).collect(),
            })
        };
        assert_eq!(state("detected", &[]), WorkState::Active);
        assert_eq!(state("known_content", &[]), WorkState::Active);
        assert_eq!(state("uploaded", &["done", "queued"]), WorkState::Active);
        assert_eq!(state("known_file", &[]), WorkState::Done);
        assert_eq!(state("copy_in_batch", &[]), WorkState::Done);
        assert_eq!(state("vanished", &["done"]), WorkState::Done);
        assert_eq!(state("vanished", &[]), WorkState::Failed);
        assert_eq!(state("known_content", &["failed"]), WorkState::Failed);
    }
}
