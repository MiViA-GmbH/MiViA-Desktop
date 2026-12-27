use mivia_domain::history::SCAN_BUDGET;
use mivia_ports::ipc::history::{HistoryFilter, HistorySort, HistoryStatus};
use rusqlite::ToSql;
use rusqlite::types::Value;

use super::PAGE_SIZE;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Driver {
    Time,
    Folder,
    Manual,
    Analysis,
    Problems,
    Search,
    Label,
    FolderLabel,
}

pub(crate) struct Window {
    pub(crate) sql: String,
    pub(crate) binds: Vec<(&'static str, Box<dyn ToSql>)>,
    pub(crate) limit: i64,
}

pub(crate) struct Plan<'a> {
    pub(crate) account: i64,
    pub(crate) filter: &'a HistoryFilter,
    pub(crate) folder: Option<i64>,
    pub(crate) range: Option<(i64, i64)>,
    pub(crate) fts: Option<String>,
    pub(crate) after: Option<(Value, i64)>,
}

pub(crate) const fn is_label(driver: Driver) -> bool {
    matches!(driver, Driver::Label | Driver::FolderLabel)
}

fn start(driver: Driver, ascending: bool) -> (Value, i64) {
    match (is_label(driver), ascending) {
        (true, true) => (Value::Blob(Vec::new()), i64::MIN),
        (true, false) => (Value::Blob(vec![u8::MAX; 2]), i64::MAX),
        (false, true) => (Value::Integer(i64::MIN), i64::MIN),
        (false, false) => (Value::Integer(i64::MAX), i64::MAX),
    }
}

pub(crate) fn driver(plan: &Plan<'_>) -> Driver {
    let filter = plan.filter;
    match (filter.sort, plan.folder, plan.fts.is_some()) {
        (HistorySort::Name, Some(_), _) => Driver::FolderLabel,
        (HistorySort::Name, None, _) => Driver::Label,
        (HistorySort::Finished, _, true) => Driver::Search,
        (HistorySort::Finished, Some(_), false) => Driver::Folder,
        (HistorySort::Finished, None, false) if filter.manual => Driver::Manual,
        (HistorySort::Finished, None, false) if filter.analysis.is_some() => Driver::Analysis,
        (HistorySort::Finished, None, false) => match filter.status {
            Some(HistoryStatus::Problems | HistoryStatus::OutOfDate) => Driver::Problems,
            Some(HistoryStatus::Active) | None => Driver::Time,
        },
    }
}

const fn serves_date(driver: Driver) -> bool {
    !is_label(driver)
}

pub(crate) fn needs_budget(plan: &Plan<'_>, driver: Driver) -> bool {
    let filter = plan.filter;
    let served_folder = matches!(driver, Driver::Folder | Driver::FolderLabel);
    let extra_folder = plan.folder.is_some() && !served_folder;
    let extra_manual = filter.manual && driver != Driver::Manual;
    let extra_model = filter.analysis.is_some() && driver != Driver::Analysis;
    let extra_search = plan.fts.is_some() && driver != Driver::Search;
    let extra_date = plan.range.is_some() && !serves_date(driver);
    let checks = [
        extra_folder,
        extra_manual,
        extra_model,
        extra_search,
        extra_date,
        filter.status.is_some(),
        driver == Driver::Search,
    ];
    checks.into_iter().any(|check| check)
}

const COLUMNS: &str = "b.id, b.folder_id, b.origin = 'one_off', b.problems, b.reports_problem, \
     b.reports_stale, b.active_count, b.sort_at, b.account_id";

fn batch(index: &str, extra: &str, key: &'static str) -> (String, String, &'static str) {
    (
        format!("batch b INDEXED BY {index}"),
        format!("b.account_id = :acc{extra} AND b.open = 0 AND b.deleted_at IS NULL"),
        key,
    )
}

const IN_FOLDER: &str = " AND b.folder_id = :folder";

fn source(driver: Driver) -> (String, String, &'static str) {
    match driver {
        Driver::Time => batch("batch_hist_time", "", "b.sort_at"),
        Driver::Folder => batch("batch_hist_folder", IN_FOLDER, "b.sort_at"),
        Driver::Manual => batch(
            "batch_hist_manual",
            " AND b.origin = 'one_off'",
            "b.sort_at",
        ),
        Driver::Problems => batch(
            "batch_hist_problems",
            " AND (problems > 0 OR reports_problem > 0 OR reports_stale > 0)",
            "b.sort_at",
        ),
        Driver::Label => batch("batch_hist_label", "", "b.label_sort"),
        Driver::FolderLabel => batch("batch_hist_folder_label", IN_FOLDER, "b.label_sort"),
        Driver::Analysis => (
            "batch_model_choice m INDEXED BY bmc_hist CROSS JOIN batch b ON b.id = m.batch_id"
                .to_owned(),
            "m.account_id = :acc AND m.model_id = :model AND b.open = 0 AND b.deleted_at IS NULL"
                .to_owned(),
            "m.sort_at",
        ),
        Driver::Search => (
            "batch_search s CROSS JOIN batch b INDEXED BY batch_closed_sort \
             ON b.sort_at = s.rowid AND b.open = 0 AND b.deleted_at IS NULL"
                .to_owned(),
            "batch_search MATCH :q".to_owned(),
            "s.rowid",
        ),
    }
}

fn tie(driver: Driver) -> Option<&'static str> {
    match driver {
        Driver::Search => None,
        Driver::Analysis => Some("m.batch_id"),
        Driver::Time
        | Driver::Folder
        | Driver::Manual
        | Driver::Problems
        | Driver::Label
        | Driver::FolderLabel => Some("b.id"),
    }
}

fn keyset(key: &str, tie: Option<&str>, ascending: bool) -> (String, String) {
    let (cmp, dir) = if ascending {
        (">", "ASC")
    } else {
        ("<", "DESC")
    };
    tie.map_or_else(
        || (format!("{key} {cmp} :k"), format!("{key} {dir}")),
        |tie| {
            (
                format!("({key}, {tie}) {cmp} (:k, :id)"),
                format!("{key} {dir}, {tie} {dir}"),
            )
        },
    )
}

fn extra_columns(plan: &Plan<'_>, driver: Driver) -> String {
    let model = match (&plan.filter.analysis, driver) {
        (Some(_), Driver::Analysis) | (None, _) => "1".to_owned(),
        (Some(_), _) => "EXISTS (SELECT 1 FROM batch_model_choice x \
             WHERE x.batch_id = b.id AND x.model_id = :model)"
            .to_owned(),
    };
    let search = match (&plan.fts, driver) {
        (Some(_), Driver::Search) | (None, _) => "1",
        (Some(_), _) => "b.sort_at IN (SELECT rowid FROM batch_search WHERE batch_search MATCH :q)",
    };
    format!("{model}, {search}")
}

fn date_range(plan: &Plan<'_>, driver: Driver, key: &str) -> String {
    match plan.range {
        Some(_) if serves_date(driver) => format!(" AND {key} BETWEEN :from AND :to"),
        Some(_) | None => String::new(),
    }
}

pub(crate) fn window(plan: &Plan<'_>) -> Window {
    let driver = driver(plan);
    let (from, base, key) = source(driver);
    let (range, order) = keyset(key, tie(driver), plan.filter.ascending);
    let limit = if needs_budget(plan, driver) {
        SCAN_BUDGET
    } else {
        PAGE_SIZE + 1
    };
    let sql = format!(
        "SELECT {COLUMNS}, {key}, {}, b.label_sort FROM {from} WHERE {base} AND {range}{} \
         ORDER BY {order} LIMIT {limit}",
        extra_columns(plan, driver),
        date_range(plan, driver, key),
    );
    Window {
        binds: binds(plan, driver, &sql),
        sql,
        limit,
    }
}

fn binds(plan: &Plan<'_>, driver: Driver, sql: &str) -> Vec<(&'static str, Box<dyn ToSql>)> {
    let mut binds: Vec<(&'static str, Box<dyn ToSql>)> = Vec::new();
    let mut add = |name: &'static str, value: Box<dyn ToSql>| {
        if sql.contains(name) {
            binds.push((name, value));
        }
    };
    let (key, id) = plan
        .after
        .clone()
        .unwrap_or_else(|| start(driver, plan.filter.ascending));
    add(":acc", Box::new(plan.account));
    add(":k", Box::new(key));
    add(":id", Box::new(id));
    add(":folder", Box::new(plan.folder));
    add(":model", Box::new(plan.filter.analysis.clone()));
    add(":q", Box::new(plan.fts.clone()));
    add(":from", Box::new(plan.range.map(|range| range.0)));
    add(":to", Box::new(plan.range.map(|range| range.1)));
    binds
}
