use std::collections::BTreeMap;

use async_trait::async_trait;
use mivia_domain::ids::BatchId;
use mivia_ports::export::{ExportRequest, ExportSink};
use mivia_ports::ipc::history::{
    CustomReportsPage, HistoryCursor, HistoryEventsPage, HistoryFilter, HistoryPage,
};
use mivia_ports::ipc::screens::{AccountView, HoldsView, SeriesReportsView};
use mivia_ports::ipc::views::{
    BatchItem, BatchItemsPage, BatchView, ComputationItem, FoldersView, NeedsAttentionView,
};
use mivia_ports::queries::Queries;
use mivia_ports::store::{AccountScope, SettingsScope, StoreError};
use rusqlite::{Transaction, params};
use serde::Deserialize;
use serde_json::json;

use crate::errors::{SqlResult, call_error};
use crate::read::{self, Read};
use crate::screens;
use crate::series;
use crate::sql::PAGE_SIZE;
use crate::writer::SqliteStore;
use crate::{config, export, folders, history, history_lists};

#[derive(Deserialize)]
struct ItemRecord {
    id: i64,
    label: String,
    state: String,
    arrival_seq: u32,
    reason: Option<String>,
}

#[derive(Deserialize)]
struct ItemComputation {
    image: i64,
    id: i64,
    model_choice_key: String,
    state: String,
    reason: Option<String>,
}

fn item_computations(
    tx: &Transaction<'_>,
    images: &[i64],
) -> Read<BTreeMap<i64, Vec<ComputationItem>>> {
    let query = sql!("screens/item_computations");
    let found: Vec<ItemComputation> = read::records(tx, query, [json!(images).to_string()])?;
    let mut by_image: BTreeMap<i64, Vec<ComputationItem>> = BTreeMap::new();
    for computation in found {
        let item = ComputationItem {
            id: computation.id.to_string(),
            model_choice_key: computation.model_choice_key,
            state: computation.state,
            reason: computation.reason,
        };
        by_image.entry(computation.image).or_default().push(item);
    }
    Ok(by_image)
}

fn items(
    tx: &Transaction<'_>,
    scope: AccountScope,
    batch: BatchId,
    after: u32,
) -> Read<(Vec<BatchItem>, Option<u32>)> {
    let page = usize::try_from(PAGE_SIZE).unwrap_or(usize::MAX);
    let mut images: Vec<ItemRecord> = read::records(
        tx,
        sql!("screens/batch_items"),
        params![scope.0.0, batch.0, after, PAGE_SIZE + 1],
    )?;
    let more = images.len() > page;
    images.truncate(page);
    let next = images.last().filter(|_| more).map(|last| last.arrival_seq);
    let ids: Vec<i64> = images.iter().map(|image| image.id).collect();
    let mut computations = item_computations(tx, &ids)?;
    let items = images
        .into_iter()
        .map(|image| BatchItem {
            id: image.id.to_string(),
            label: image.label,
            state: image.state,
            reason: image.reason,
            computations: computations.remove(&image.id).unwrap_or_default(),
        })
        .collect();
    Ok((items, next))
}

#[async_trait]
impl Queries for SqliteStore {
    async fn list_history(
        &self,
        scope: AccountScope,
        filter: HistoryFilter,
        after: Option<HistoryCursor>,
    ) -> Result<HistoryPage, StoreError> {
        self.readers
            .read(move |tx, revision| {
                let page = history::list(tx, scope, &filter, after.as_ref())?;
                Ok(HistoryPage { revision, ..page })
            })
            .await
    }

    async fn list_custom_reports(
        &self,
        scope: AccountScope,
        q: Option<String>,
        after: Option<String>,
    ) -> Result<CustomReportsPage, StoreError> {
        self.readers
            .read(move |tx, revision| {
                let page =
                    history_lists::custom_reports(tx, scope, q.as_deref(), after.as_deref())?;
                Ok(CustomReportsPage { revision, ..page })
            })
            .await
    }

    async fn list_batch_events(
        &self,
        scope: AccountScope,
        id: BatchId,
        after: Option<String>,
    ) -> Result<HistoryEventsPage, StoreError> {
        self.readers
            .read(move |tx, revision| {
                let page = history_lists::batch_events(tx, scope, id.0, after.as_deref())?;
                Ok(HistoryEventsPage { revision, ..page })
            })
            .await
    }

    async fn export_history(
        &self,
        scope: AccountScope,
        request: ExportRequest,
        mut sink: Box<dyn ExportSink>,
    ) -> Result<Box<dyn ExportSink>, StoreError> {
        let conn = tokio_rusqlite::Connection::open(&self.path).await.store()?;
        let exported = conn
            .call(move |conn| {
                config::configure_reader(conn).store()?;
                export::export(conn, scope, &request, sink.as_mut())
                    .map_err(|error| export::failure(&error))?;
                Ok(sink)
            })
            .await
            .map_err(call_error);
        drop(conn.close().await);
        exported
    }

    async fn list_needs_attention(
        &self,
        scope: AccountScope,
    ) -> Result<NeedsAttentionView, StoreError> {
        self.readers
            .read(move |tx, revision| {
                let (items, total) = screens::attention(tx, scope)?;
                Ok(NeedsAttentionView {
                    revision,
                    items,
                    total,
                })
            })
            .await
    }

    async fn get_batch(
        &self,
        scope: AccountScope,
        id: BatchId,
    ) -> Result<Option<BatchView>, StoreError> {
        self.readers
            .read(move |tx, revision| {
                let found = series::by_id(tx, scope, &[id.0])?.remove(&id.0);
                let analyses = screens::analyses_of(tx, id.0)?;
                let renamable = history::renamable(tx, id.0)?;
                Ok(found.map(|series| BatchView {
                    revision,
                    summary: series.into(),
                    analyses,
                    renamable,
                }))
            })
            .await
    }

    async fn list_batch_items(
        &self,
        scope: AccountScope,
        id: BatchId,
        after: Option<u32>,
    ) -> Result<BatchItemsPage, StoreError> {
        self.readers
            .read(move |tx, revision| {
                let (items, next) = items(tx, scope, id, after.unwrap_or(0))?;
                Ok(BatchItemsPage {
                    revision,
                    items,
                    next,
                })
            })
            .await
    }

    async fn list_folders(&self, scope: AccountScope) -> Result<FoldersView, StoreError> {
        self.readers
            .read(move |tx, revision| {
                let folders = folders::views(tx, scope)?;
                Ok(FoldersView { revision, folders })
            })
            .await
    }

    async fn list_holds(&self, scope: AccountScope) -> Result<HoldsView, StoreError> {
        self.readers
            .read(move |tx, revision| {
                let holds = screens::holds(tx, scope)?;
                Ok(HoldsView { revision, holds })
            })
            .await
    }

    async fn list_series_reports(
        &self,
        scope: AccountScope,
        id: BatchId,
    ) -> Result<SeriesReportsView, StoreError> {
        self.readers
            .read(move |tx, revision| {
                let reports = screens::reports(tx, scope, id.0)?;
                Ok(SeriesReportsView { revision, reports })
            })
            .await
    }

    async fn get_account(&self, scope: AccountScope) -> Result<Option<AccountView>, StoreError> {
        self.readers
            .read(move |tx, _| read::record(tx, sql!("screens/account"), [scope.0.0]))
            .await
    }

    async fn settings(&self, scope: SettingsScope) -> Result<Option<String>, StoreError> {
        self.readers
            .read(move |tx, _| read::value(tx, sql!("screens/settings"), [scope.name()]))
            .await
    }
}
