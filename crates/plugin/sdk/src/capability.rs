use crate::v1::EventKind;

macro_rules! capabilities {
    ($($name:ident = $text:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum Capability {
            $($name),+
        }

        impl Capability {
            pub const ALL: &[Self] = &[$(Self::$name),+];

            pub const fn as_str(self) -> &'static str {
                match self {
                    $(Self::$name => $text),+
                }
            }
        }
    };
}

capabilities! {
    AppRead = "app.read",
    AccountRead = "account.read",
    FoldersRead = "folders.read",
    ModelsRead = "models.read",
    SeriesRead = "series.read",
    ResultsRead = "results.read",
    ReportsRead = "reports.read",
    ImagesSave = "images.save",
    SeriesControl = "series.control",
    ReportsCreate = "reports.create",
    FoldersControl = "folders.control",
    AppNotify = "app.notify",
    AppOpen = "app.open",
    UiWindow = "ui.window",
    UiCommand = "ui.command",
    SettingsOwn = "settings.own",
    StatusShow = "status.show",
    SourceProvide = "source.provide",
    FormatProvide = "format.provide",
    ImageCheck = "image.check",
    ImageDescribe = "image.describe",
    ComputeProvide = "compute.provide",
    ResultsExtend = "results.extend",
    ReportProvide = "report.provide",
    ExportProvide = "export.provide",
    DetailsProvide = "details.provide",
}

const APP_CALLS: &[(&str, Capability)] = &[
    ("GetApp", Capability::AppRead),
    ("GetAccount", Capability::AccountRead),
    ("ListFolders", Capability::FoldersRead),
    ("ListModels", Capability::ModelsRead),
    ("ListSeries", Capability::SeriesRead),
    ("GetSeries", Capability::SeriesRead),
    ("GetResults", Capability::ResultsRead),
    ("CopyReport", Capability::ReportsRead),
    ("SaveImage", Capability::ImagesSave),
    ("FinishSeries", Capability::SeriesControl),
    ("CreateReport", Capability::ReportsCreate),
    ("PauseFolder", Capability::FoldersControl),
    ("ResumeFolder", Capability::FoldersControl),
    ("Notify", Capability::AppNotify),
    ("Open", Capability::AppOpen),
    ("GetSettings", Capability::SettingsOwn),
    ("GetSecret", Capability::SettingsOwn),
    ("SaveSettings", Capability::SettingsOwn),
    ("SetStatus", Capability::StatusShow),
    ("AddSourceImage", Capability::SourceProvide),
    ("FinishSourceSeries", Capability::SourceProvide),
];

impl Capability {
    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|capability| capability.as_str() == text)
    }

    pub const fn is_provided(self) -> bool {
        matches!(
            self,
            Self::SourceProvide
                | Self::FormatProvide
                | Self::ImageCheck
                | Self::ImageDescribe
                | Self::ComputeProvide
                | Self::ResultsExtend
                | Self::ReportProvide
                | Self::ExportProvide
                | Self::DetailsProvide
        )
    }

    pub fn for_app_call(path: &str) -> Option<Self> {
        let method = path.strip_prefix("/mivia.plugin.v1.App/")?;
        APP_CALLS
            .iter()
            .find(|(name, _)| *name == method)
            .map(|(_, capability)| *capability)
    }

    pub const fn for_event(kind: EventKind) -> Option<Self> {
        match kind {
            EventKind::Unspecified => None,
            EventKind::ConnectionChanged | EventKind::SettingsChanged => Some(Self::AppRead),
            EventKind::ModelsChanged => Some(Self::ModelsRead),
            EventKind::FolderChanged => Some(Self::FoldersRead),
            EventKind::SeriesChanged | EventKind::SeriesFinished | EventKind::AttentionNeeded => {
                Some(Self::SeriesRead)
            }
            EventKind::OwnSettingsChanged => Some(Self::SettingsOwn),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{APP_CALLS, Capability};

    const PROTO: &str = include_str!("../proto/mivia/plugin/v1/plugin.proto");

    #[test]
    fn every_app_call_needs_a_capability() {
        let service = PROTO.split("service App {").nth(1).unwrap();
        let service = service.split("\n}").next().unwrap();
        let calls: Vec<&str> = service
            .lines()
            .filter_map(|line| line.trim().strip_prefix("rpc "))
            .filter_map(|line| line.split('(').next())
            .collect();
        let listed: Vec<&str> = APP_CALLS.iter().map(|(name, _)| *name).collect();
        assert_eq!(calls, listed);
    }

    #[test]
    fn names_are_read_back_and_unknown_ones_refused() {
        for capability in Capability::ALL {
            assert_eq!(Capability::parse(capability.as_str()), Some(*capability));
        }
        assert_eq!(Capability::parse("step.compute"), None);
        assert_eq!(Capability::for_app_call("/mivia.plugin.v1.App/Nope"), None);
        assert_eq!(Capability::for_app_call("/other.App/GetApp"), None);
    }
}
