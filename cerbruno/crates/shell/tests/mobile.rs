//! What the app does differently on a phone.

use cerbruno_shell::{DocState, Plugin, Shell, Start, VaultChoice, Viewer};
use cerbruno_testkit::{TestHome, Ui};
use rune::{FileHandle, Ime, ShareError, TextStyle, Tx, text_input};

const FIELD: &str = "probe-field";

static PROBE: Plugin = Plugin {
    name: "probe",
    init: |s| s.insert(Picked::default()),
    viewers: &[Viewer {
        id: "page",
        fits: |s, t| s.doc_for(t).map(|_| 1),
        view: |s, _, _| {
            let doc = s.doc().expect("it fits only a page");
            text_input(doc.edit(), TextStyle::new(15.0, 400.0))
                .key(FIELD)
                .w_full()
                .on_edit_opt(Shell::doc_edit)
                .on_input_change(Shell::doc_typed)
        },
        header: None,
        tabs: &[],
    }],
    ..Plugin::EMPTY
};

/// The names and the contents of the files the person picked.
#[derive(Default)]
struct Picked(Option<Vec<(String, String)>>);

#[test]
fn leaving_the_app_saves_at_once() {
    let home = TestHome::new();
    let vault = home.vault("notes");
    let id = vault.page("Page", "text");
    let start = Start {
        vault: VaultChoice::Folder(vault.path().into()),
        page: Some(id.clone()),
        mobile: true,
        ..Start::default()
    };
    let mut ui = Ui::start(&home, &[&PROBE], start);
    ui.type_text(FIELD, "X");
    // The keyboard of a phone has not finished the last word.
    ui.rt
        .ime(Ime::Preedit("last".into(), Some((4, 4)), Vec::new()));
    ui.frame(0.0);
    ui.rt.window_focus(false);
    // The clock stands still, so the pause after typing never ends.
    ui.until_at_once("the page is saved", |s| {
        s.doc().is_some_and(|d| *d.state() == DocState::Clean)
    });
    assert!(vault.read(&id).contains("Xlast"), "{}", vault.read(&id));
}

#[test]
fn files_come_without_a_path_and_go_out_by_the_share_sheet() {
    let home = TestHome::new();
    let start = Start {
        mobile: true,
        ..Start::default()
    };
    let mut ui = Ui::start(&home, &[&PROBE], start);
    ui.rt.update(|s, tx| {
        let then = |s: &mut Shell, files: Result<Vec<std::path::PathBuf>, String>, _: &mut Tx| {
            let read = |f: std::path::PathBuf| {
                let name = f.file_name().unwrap().to_string_lossy().into_owned();
                (name, std::fs::read_to_string(f).unwrap())
            };
            let files = files.unwrap().into_iter().map(read).collect();
            s.insert(Picked(Some(files)));
        };
        s.pick_files("Attach files", true, then, tx);
    });
    ui.frame(0.0);
    assert!(ui.rt.file_dialog_handles() && ui.rt.file_dialog_multiple());
    let file = FileHandle::from_bytes("scan.txt", *b"137");
    ui.rt.resolve_file_dialog_handle(Some(file)).unwrap();
    ui.until_at_once("the file is copied", |s| s.get::<Picked>().0.is_some());
    let picked = ui.shell().get::<Picked>().0.clone().unwrap();
    assert_eq!(picked, [("scan.txt".to_owned(), "137".to_owned())]);

    let file = home.path().join("scan.txt");
    ui.rt
        .update(move |s, tx| s.open_file(file, "Could not open the file", tx));
    ui.frame(0.0);
    let refused = Err(ShareError::Failed("no app".into()));
    ui.rt
        .resolve_share(refused)
        .expect("the sheet is asked for");
    ui.until_said("Could not open the file");
    assert!(ui.outside().opened.is_empty());
}
