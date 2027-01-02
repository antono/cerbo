//! Every icon by its meaning, so one thing looks the same everywhere. Names
//! come from the Adwaita icon theme; those of [`BUNDLED`] are in
//! `data/icons`, from the GNOME icon library.

use cerbo_core::object::ObjectType;

macro_rules! icons {
    ($($(#[$doc:meta])* $name:ident = $icon:literal;)*) => {
        $($(#[$doc])* pub const $name: &str = concat!($icon, "-symbolic");)*
        /// All of them, for the test that each exists.
        pub const ALL: &[&str] = &[$($name),*];
    };
}

icons! {
    // Objects.
    NOTE = "text-x-generic";
    MEMORY = "brain";
    DATABASE = "x-office-spreadsheet";
    CANVAS = "graph";
    ONTOLOGY = "dictionary";
    VIEW = "view-list";
    ATTACHMENT = "mail-attachment";
    PICTURE = "image-x-generic";
    PDF = "x-office-document";
    FOLDER = "folder";
    FOLDER_OPEN = "folder-open";
    VAULT = "drive-harddisk";
    TEMPORARY = "document-open-recent";

    // Panels.
    PANEL_ATTACHMENTS = "mail-attachment";
    PANEL_LINKS = "chain-link";
    PANEL_OUTLINE = "view-list-bullet";
    PANEL_AGENT = "chat-message-new";
    PANEL_HISTORY = "document-open-recent";

    // Window.
    SIDEBAR = "sidebar-show";
    RIGHT_PANEL = "sidebar-show-right";
    /// The primary menu.
    MENU = "open-menu";
    /// A menu about one thing.
    MORE = "view-more";
    BACK = "go-previous";
    FORWARD = "go-next";
    UP = "go-up";
    DOWN = "go-down";
    CLOSE = "window-close";
    SEARCH = "system-search";
    COMMANDS = "utilities-terminal";
    PREFERENCES = "preferences-system";
    KEYBOARD = "input-keyboard";
    ABOUT = "help-about";
    QUIT = "application-exit";
    DARK = "moon";
    LIGHT = "sun";
    ZOOM_IN = "zoom-in";
    ZOOM_OUT = "zoom-out";
    ZOOM_RESET = "zoom-original";
    ZOOM_FIT = "zoom-fit-best";

    // Doing something.
    ADD = "list-add";
    REMOVE = "list-remove";
    NEW_NOTE = "paper-sheet-plus";
    NEW_FOLDER = "folder-new";
    EDIT = "pencil";
    READ = "eye";
    RENAME = "document-edit";
    MOVE = "go-jump";
    DELETE = "user-trash";
    /// Off a list, without deleting it.
    TAKE_OFF = "list-remove";
    RESTORE = "edit-undo";
    REDO = "edit-redo";
    COPY = "edit-copy";
    CUT = "edit-cut";
    PASTE = "edit-paste";
    LINK = "insert-link";
    LOCATE = "find-location";
    OPEN = "document-open";
    OPEN_OUTSIDE = "external-link";
    SAVE = "document-save";
    IMPORT = "folder-download";
    REFRESH = "view-refresh";
    FILTER = "filter";
    PIN = "view-pin";
    DRAG = "list-drag-handle";
    EXPAND = "pan-end";
    COLLAPSE = "pan-down";
    CHECK = "object-select";
    FULLSCREEN = "view-fullscreen";
    TAG = "tag";
    TABLE = "view-grid";
    CALENDAR = "x-office-calendar";
    RUN = "media-playback-start";
    PAUSE = "media-playback-pause";
    FIND = "edit-find";
    /// In the text of all pages.
    FIND_TEXT = "word-search";
    TO_END = "go-bottom";
    SORT_UP = "view-sort-ascending";
    SORT_DOWN = "view-sort-descending";
    COMMENT = "comment";

    // Text.
    BOLD = "format-text-bold";
    ITALIC = "format-text-italic";
    STRIKE = "format-text-strikethrough";
    CODE = "code";
    QUOTE = "quotation";
    LIST = "view-list-bullet";
    INSERT_PICTURE = "insert-image";
    HEADING = "headings";
    NUMBERED_LIST = "view-list-ordered";
    TASK_LIST = "checkbox-checked";

    // Kinds of values in a database.
    VALUE_TEXT = "insert-text";
    VALUE_NUMBER = "accessories-calculator";
    VALUE_YES_NO = "checkbox-checked";
    VALUE_DATE = "x-office-calendar";
    VALUE_DURATION = "clock";
    VALUE_WEB = "web-browser";
    VALUE_MAIL = "mail-unread";

    // Git.
    GIT = "branch";
    COMMIT = "commit";
    MERGE = "merge";
    COMPARE = "branch-compare";
    SYNC = "arrows-circle";
    CLOUD_ERROR = "cloud-exclamation";
    /// The remote has something new.
    REMOTE_NEWS = "software-update-available";
    KEY = "key";
    PERSON = "avatar-default";

    // Agent.
    AGENT = "ai";
    NEW_CHAT = "chat-new";
    SESSIONS = "view-list";
    SEND = "paper-plane";
    STOP = "media-playback-stop";
    TOOL = "cogged-wheel";
    THINKING = "brain";
    APPROVE = "shield-check";
    CONTEXT = "layers-and-objects";

    // States.
    SUCCESS = "circle-check";
    QUESTION = "dialog-question";
    WAITING = "content-loading";
    LOCKED = "changes-prevent";
    WARNING = "dialog-warning";
    ERROR = "dialog-error";
    INFORMATION = "dialog-information";
    OFFLINE = "network-offline";
}

/// The ones in `data/icons`.
pub const BUNDLED: &[&str] = &[
    MEMORY,
    CANVAS,
    ONTOLOGY,
    PANEL_LINKS,
    DARK,
    LIGHT,
    NEW_NOTE,
    EDIT,
    READ,
    FILTER,
    OPEN_OUTSIDE,
    SEND,
    TAG,
    CODE,
    QUOTE,
    GIT,
    COMMIT,
    MERGE,
    COMPARE,
    SYNC,
    CLOUD_ERROR,
    KEY,
    AGENT,
    NEW_CHAT,
    TOOL,
    APPROVE,
    CONTEXT,
    FIND_TEXT,
    COMMENT,
    HEADING,
    VALUE_DURATION,
    SUCCESS,
];

/// The icon of an object. `file` is an attachment's file name.
pub fn of_object(object_type: ObjectType, file: Option<&str>) -> &'static str {
    match object_type {
        ObjectType::Note => NOTE,
        ObjectType::Memory => MEMORY,
        ObjectType::Database => DATABASE,
        ObjectType::Canvas => CANVAS,
        ObjectType::Ontology => ONTOLOGY,
        ObjectType::View => VIEW,
        ObjectType::Attachment => match file.and_then(crate::Viewer::of_file) {
            Some(crate::Viewer::Image) => PICTURE,
            Some(crate::Viewer::Pdf) => PDF,
            _ => ATTACHMENT,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_icons_and_the_resource_file_agree() {
        let xml = include_str!("../data/cerbo.gresource.xml");
        for icon in BUNDLED {
            assert!(xml.contains(&format!("actions/{icon}.svg<")), "{icon} is not in the resource file");
        }
        assert_eq!(xml.matches("actions/").count(), BUNDLED.len(), "an unused icon is bundled");
    }
}
