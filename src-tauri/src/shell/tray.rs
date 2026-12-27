use mivia_domain::naming::Language;
use mivia_ports::queries::Queries;
use parking_lot::Mutex;
use tauri::menu::{Menu, MenuEvent, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use super::cx::Cx;
use super::events::Route;
use super::text::{t, text};
use super::{locale, update, window};

mod icon;

use icon::Mark;

const STARTING: &str = "starting";
const OPEN: &str = "open";
const QUIT: &str = "quit";
const REPORT: &str = "report";
const RESTART: &str = "restart";
const UPDATES: &str = "updates";

struct Tray {
    menu: Menu<Wry>,
    entries: Entries<MenuItem<Wry>>,
    language: Mutex<Language>,
    notice: Mutex<Option<String>>,
}

struct Entries<T> {
    starting: T,
    open: T,
    report: T,
    restart: T,
    updates: T,
    quit: T,
}

fn restart_label(language: Language, version: &str) -> String {
    t!("desktop.native.tray.restart", language).replace("{{version}}", version)
}

fn labels(language: Language, version: &str) -> Entries<String> {
    Entries {
        starting: t!("desktop.native.tray.starting", language),
        open: t!("desktop.native.tray.open", language),
        report: t!("desktop.native.tray.report", language),
        restart: restart_label(language, version),
        updates: text(language, "desktop.update.check"),
        quit: t!("desktop.native.tray.quit", language),
    }
}

fn entries(app: &AppHandle, labels: Entries<String>) -> tauri::Result<Entries<MenuItem<Wry>>> {
    let item =
        |id: &str, text: String| MenuItem::with_id(app, id, text, id != STARTING, None::<&str>);
    Ok(Entries {
        starting: item(STARTING, labels.starting)?,
        open: item(OPEN, labels.open)?,
        report: item(REPORT, labels.report)?,
        restart: item(RESTART, labels.restart)?,
        updates: item(UPDATES, labels.updates)?,
        quit: item(QUIT, labels.quit)?,
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Look {
    light: bool,
    mark: Mark,
}

fn render(look: Look) -> Option<tauri::image::Image<'static>> {
    icon::image(look.light, look.mark, mivia_os::small_icon_size())
}

pub(super) fn build(app: &AppHandle) -> tauri::Result<()> {
    let language = locale::system_language();
    let entries = entries(app, labels(language, ""))?;
    let menu = Menu::with_items(
        app,
        &[
            &entries.starting,
            &entries.open,
            &entries.report,
            &entries.updates,
            &entries.quit,
        ],
    )?;
    app.manage(Tray {
        menu: menu.clone(),
        entries,
        language: Mutex::new(language),
        notice: Mutex::new(None),
    });
    let look = Look {
        light: mivia_os::taskbar_is_light(),
        mark: Mark::Idle,
    };
    app.manage(Mutex::new(look));
    let tray = TrayIconBuilder::with_id("main")
        .tooltip(look.mark.tooltip())
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| on_menu(app, &event))
        .on_tray_icon_event(|tray, event| on_click(tray.app_handle(), &event));
    let tray = match render(look).or_else(|| app.default_window_icon().cloned()) {
        Some(icon) => tray.icon(icon),
        None => tray,
    };
    tray.build(app).map(drop)
}

fn visible(app: &AppHandle, visible: bool) {
    if let Some(tray) = app.tray_by_id("main")
        && let Err(error) = tray.set_visible(visible)
    {
        tracing::warn!(%error, "tray.visibilityFailed");
    }
}

pub(super) fn show(app: &AppHandle) {
    visible(app, true);
}

pub(super) fn hide(app: &AppHandle) {
    visible(app, false);
}

fn restyle(app: &AppHandle, change: impl FnOnce(&mut Look)) {
    let state = app.state::<Mutex<Look>>();
    let mut look = state.lock();
    let before = *look;
    change(&mut look);
    if *look == before {
        return;
    }
    let Some(tray) = app.tray_by_id("main") else {
        return;
    };
    if let Some(image) = render(*look)
        && let Err(error) = tray.set_icon(Some(image))
    {
        tracing::warn!(%error, "tray.iconFailed");
    }
    if let Err(error) = tray.set_tooltip(Some(look.mark.tooltip())) {
        tracing::warn!(%error, "tray.tooltipFailed");
    }
}

pub(super) fn theme_changed(app: &AppHandle) {
    let light = mivia_os::taskbar_is_light();
    restyle(app, |look| look.light = light);
}

pub(super) async fn refresh(app: &AppHandle) {
    let Some(ready) = app.state::<Cx>().get() else {
        return;
    };
    let held = ready
        .store
        .list_holds(ready.scope)
        .await
        .is_ok_and(|view| !view.holds.is_empty());
    let attention = held
        || ready
            .store
            .list_needs_attention(ready.scope)
            .await
            .is_ok_and(|view| view.total > 0);
    let working = match &ready.connected {
        Some(connected) => connected.pipeline.working().await.unwrap_or(false),
        None => false,
    };
    restyle(app, |look| {
        look.mark = Mark::working(working).raised(attention);
    });
}

pub(super) fn started(app: &AppHandle, reporting: bool, language: Language) {
    let tray = app.state::<Tray>();
    let removed = tray.menu.remove(&tray.entries.starting).and_then(|()| {
        if reporting {
            Ok(())
        } else {
            tray.menu.remove(&tray.entries.report)
        }
    });
    if let Err(error) = removed {
        tracing::warn!(%error, "tray.menuFailed");
    }
    relabel(app, language);
}

pub(super) fn relabel(app: &AppHandle, language: Language) {
    let tray = app.state::<Tray>();
    *tray.language.lock() = language;
    let version = tray.notice.lock().clone().unwrap_or_default();
    let (entries, labels) = (&tray.entries, labels(language, &version));
    let renamed = [
        entries.starting.set_text(labels.starting),
        entries.open.set_text(labels.open),
        entries.report.set_text(labels.report),
        entries.restart.set_text(labels.restart),
        entries.updates.set_text(labels.updates),
        entries.quit.set_text(labels.quit),
    ];
    for error in renamed.into_iter().filter_map(Result::err) {
        tracing::warn!(%error, "tray.menuFailed");
    }
}

pub(super) fn notice(app: &AppHandle, version: Option<&str>) {
    let tray = app.state::<Tray>();
    tray.notice.lock().clone_from(&version.map(str::to_owned));
    let changed = match version {
        Some(version) => tray.offer_restart(version),
        None => tray.withdraw_restart(),
    };
    if let Err(error) = changed {
        tracing::warn!(%error, "tray.menuFailed");
    }
}

impl Tray {
    fn offers_restart(&self) -> bool {
        self.menu.get(RESTART).is_some()
    }

    fn offer_restart(&self, version: &str) -> tauri::Result<()> {
        let restart = &self.entries.restart;
        restart.set_text(restart_label(*self.language.lock(), version))?;
        if self.offers_restart() {
            return Ok(());
        }
        let items = self.menu.items()?;
        match items.iter().position(|item| item.id() == UPDATES) {
            Some(above_updates) => self.menu.insert(restart, above_updates),
            None => Ok(()),
        }
    }

    fn withdraw_restart(&self) -> tauri::Result<()> {
        if self.offers_restart() {
            self.menu.remove(&self.entries.restart)
        } else {
            Ok(())
        }
    }
}

fn on_click(app: &AppHandle, event: &TrayIconEvent) {
    if let TrayIconEvent::Click {
        button: MouseButton::Left,
        button_state: MouseButtonState::Up,
        ..
    } = event
    {
        window::open(app);
    }
}

fn on_menu(app: &AppHandle, event: &MenuEvent) {
    match event.id().as_ref() {
        OPEN => window::open(app),
        REPORT => window::open_at(app, Route::ProblemReport),
        UPDATES => check_updates(app),
        RESTART => install_update(app),
        QUIT => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { update::quit(&app).await });
        }
        _ => {}
    }
}

fn check_updates(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        window::open_at(&app, Route::Updates);
        if let Err(error) = update::check(&app.state::<Cx>()).await {
            tracing::warn!(?error, "tray.updateCheckFailed");
        }
    });
}

fn install_update(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(error) = update::install(&app.state::<Cx>()).await {
            tracing::warn!(?error, "tray.installFailed");
        }
    });
}

#[cfg(test)]
mod tests {
    use mivia_domain::naming::Language;

    use super::labels;

    #[test]
    fn every_menu_text_is_found_in_both_languages() {
        for language in [Language::En, Language::De] {
            let labels = labels(language, "2.1.0");
            let texts = [
                labels.starting,
                labels.open,
                labels.report,
                labels.restart,
                labels.updates,
                labels.quit,
            ];
            assert!(texts.iter().all(|text| !text.starts_with("desktop.")));
        }
        let de = labels(Language::De, "2.1.0");
        assert_eq!(de.restart, "Neu starten und auf 2.1.0 aktualisieren");
        assert_eq!(de.updates, "Nach Updates suchen");
        let en = labels(Language::En, "2.1.0");
        assert_eq!(en.restart, "Restart and update to 2.1.0");
    }
}
