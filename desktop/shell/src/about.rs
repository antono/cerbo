use cerbo_services::AboutInfo;
use cerbo_services::daemon::ConnectionState;
use cerbo_ui::AreaCx;

const NAME: &str = "about-dialog";

pub fn show(cx: &AreaCx) {
    let c = cx.clone();
    cx.ask_always(
        |s| s.about(),
        move |info| {
            let dialog = adw::AboutDialog::builder()
                .application_name("Cerbo")
                .application_icon(cerbo_ui::APP_ID)
                .version(info.version)
                .license_type(gtk::License::Lgpl30)
                .debug_info(details(&info))
                .debug_info_filename("cerbo.txt")
                .build();
            c.dialogs.present(NAME, &dialog);
        },
    );
}

/// For bug reports.
fn details(info: &AboutInfo) -> String {
    let daemon = match (info.daemon.state, &info.daemon.daemon_version, &info.daemon.message) {
        (ConnectionState::Connected, Some(version), _) => format!("connected, v{version}"),
        (ConnectionState::Connected, None, _) => "connected".into(),
        (ConnectionState::Connecting, ..) => "connecting".into(),
        (ConnectionState::Unavailable, _, why) => format!("unavailable: {}", why.as_deref().unwrap_or("unknown")),
    };
    let storage = info.storage_dir.as_ref().map_or("unknown".into(), |d| d.display().to_string());
    [
        ("Version", info.version.to_owned()),
        ("Commit", info.git_rev.unwrap_or("unknown").into()),
        ("Date", info.git_date.unwrap_or("unknown").into()),
        ("Build", info.profile.into()),
        ("System", format!("{} {}", info.os, info.arch)),
        ("GTK", format!("{}.{}.{}", gtk::major_version(), gtk::minor_version(), gtk::micro_version())),
        ("libadwaita", format!("{}.{}.{}", adw::major_version(), adw::minor_version(), adw::micro_version())),
        ("Protocol", info.protocol.to_string()),
        ("Daemon", daemon),
        ("Config", info.config_dir.display().to_string()),
        ("Cache", info.cache_dir.display().to_string()),
        ("Vault storage", storage),
    ]
    .iter()
    .map(|(name, value)| format!("{name}: {value}"))
    .collect::<Vec<_>>()
    .join("\n")
}
