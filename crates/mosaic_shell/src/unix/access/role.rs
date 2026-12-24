//! What elements are in the terms of AT-SPI.

use accesskit::{Orientation, Role as Is, Toggled};
use accesskit_consumer::{FilterResult, NodeRef};

use super::filter;

macro_rules! roles {
    ($($name:ident $text:literal,)*) => {
        /// The roles of AT-SPI, in the order of their numbers.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        #[repr(u8)]
        #[allow(dead_code)]
        pub(super) enum Role { $($name,)* }

        const NAMES: &[&str] = &[$($text,)*];
    };
}

roles! {
    Invalid "invalid", AcceleratorLabel "accelerator label", Alert "alert", Animation "animation", Arrow "arrow",
    Calendar "calendar", Canvas "canvas", CheckBox "check box", CheckMenuItem "check menu item",
    ColorChooser "color chooser", ColumnHeader "column header", ComboBox "combo box", DateEditor "date editor",
    DesktopIcon "desktop icon", DesktopFrame "desktop frame", Dial "dial", Dialog "dialog",
    DirectoryPane "directory pane", DrawingArea "drawing area", FileChooser "file chooser", Filler "filler",
    FocusTraversable "focus traversable", FontChooser "font chooser", Frame "frame", GlassPane "glass pane",
    HtmlContainer "html container", Icon "icon", Image "image", InternalFrame "internal frame", Label "label",
    LayeredPane "layered pane", List "list", ListItem "list item", Menu "menu", MenuBar "menu bar",
    MenuItem "menu item", OptionPane "option pane", PageTab "page tab", PageTabList "page tab list", Panel "panel",
    PasswordText "password text", PopupMenu "popup menu", ProgressBar "progress bar", Button "button",
    RadioButton "radio button", RadioMenuItem "radio menu item", RootPane "root pane", RowHeader "row header",
    ScrollBar "scroll bar", ScrollPane "scroll pane", Separator "separator", Slider "slider",
    SpinButton "spin button", SplitPane "split pane", StatusBar "status bar", Table "table", TableCell "table cell",
    TableColumnHeader "table column header", TableRowHeader "table row header", TearoffMenuItem "tearoff menu item",
    Terminal "terminal", Text "text", ToggleButton "toggle button", ToolBar "tool bar", ToolTip "tool tip",
    Tree "tree", TreeTable "tree table", Unknown "unknown", Viewport "viewport", Window "window",
    Extended "extended", Header "header", Footer "footer", Paragraph "paragraph", Ruler "ruler",
    Application "application", Autocomplete "autocomplete", Editbar "editbar", Embedded "embedded", Entry "entry",
    Chart "chart", Caption "caption", DocumentFrame "document frame", Heading "heading", Page "page",
    Section "section", RedundantObject "redundant object", Form "form", Link "link",
    InputMethodWindow "input method window", TableRow "table row", TreeItem "tree item",
    DocumentSpreadsheet "document spreadsheet", DocumentPresentation "document presentation",
    DocumentText "document text", DocumentWeb "document web", DocumentEmail "document email", Comment "comment",
    ListBox "list box", Grouping "grouping", ImageMap "image map", Notification "notification", InfoBar "info bar",
    LevelBar "level bar", TitleBar "title bar", BlockQuote "block quote", Audio "audio", Video "video",
    Definition "definition", Article "article", Landmark "landmark", Log "log", Marquee "marquee", Math "math",
    Rating "rating", Timer "timer", Static "static", MathFraction "math fraction", MathRoot "math root",
    Subscript "subscript", Superscript "superscript", DescriptionList "description list",
    DescriptionTerm "description term", DescriptionValue "description value", Footnote "footnote",
    ContentDeletion "content deletion", ContentInsertion "content insertion", Mark "mark", Suggestion "suggestion",
    PushButtonMenu "push button menu",
}

impl Role {
    pub(super) fn name(self) -> &'static str {
        NAMES[self as usize]
    }

    pub(super) fn of(node: &NodeRef<'_>) -> Self {
        if node.has_role_description() {
            return Self::Extended;
        }
        match node.role() {
            Is::Alert => Self::Notification,
            Is::AlertDialog => Self::Alert,
            Is::Article => Self::Article,
            Is::Audio => Self::Audio,
            Is::Banner
            | Is::Header
            | Is::Complementary
            | Is::ContentInfo
            | Is::Footer
            | Is::Main
            | Is::Navigation
            | Is::Region
            | Is::Search => Self::Landmark,
            Is::Blockquote => Self::BlockQuote,
            Is::Button if node.toggled().is_some() => Self::ToggleButton,
            Is::Button | Is::DefaultButton | Is::ColorWell | Is::PdfActionableHighlight => {
                Self::Button
            }
            Is::Canvas => Self::Canvas,
            Is::Caption | Is::FigureCaption => Self::Caption,
            Is::Cell | Is::GridCell => Self::TableCell,
            Is::CheckBox => Self::CheckBox,
            Is::Switch | Is::DisclosureTriangle => Self::ToggleButton,
            Is::ColumnHeader => Self::ColumnHeader,
            Is::ComboBox | Is::EditableComboBox => Self::ComboBox,
            Is::ContentDeletion => Self::ContentDeletion,
            Is::ContentInsertion => Self::ContentInsertion,
            Is::Definition => Self::DescriptionValue,
            Is::DescriptionList => Self::DescriptionList,
            Is::Term => Self::DescriptionTerm,
            Is::Dialog => Self::Dialog,
            Is::Document | Is::GraphicsDocument | Is::PdfRoot | Is::SvgRoot => Self::DocumentFrame,
            Is::RootWebArea => Self::DocumentWeb,
            Is::Application | Is::EmbeddedObject | Is::PluginObject => Self::Embedded,
            Is::Form => Self::Form,
            Is::Heading | Is::DocSubtitle => Self::Heading,
            Is::Iframe | Is::IframePresentational => Self::InternalFrame,
            Is::Image | Is::DocCover | Is::GraphicsSymbol => Self::Image,
            Is::Label | Is::Legend => Self::Label,
            Is::Link | Is::DocBackLink | Is::DocBiblioRef | Is::DocGlossRef | Is::DocNoteRef => {
                Self::Link
            }
            Is::List => Self::List,
            Is::ListBox => Self::ListBox,
            Is::ListBoxOption | Is::ListItem | Is::DocBiblioEntry | Is::DocEndnote => {
                Self::ListItem
            }
            Is::Log => Self::Log,
            Is::Marquee => Self::Marquee,
            Is::Math => Self::Math,
            Is::Menu | Is::MenuListPopup => Self::Menu,
            Is::MenuBar => Self::MenuBar,
            Is::MenuItem | Is::MenuListOption => Self::MenuItem,
            Is::MenuItemCheckBox => Self::CheckMenuItem,
            Is::MenuItemRadio => Self::RadioMenuItem,
            Is::Meter => Self::LevelBar,
            Is::Note | Is::DocNotice | Is::DocTip => Self::Comment,
            Is::DocFootnote => Self::Footnote,
            Is::Paragraph => Self::Paragraph,
            Is::ProgressIndicator => Self::ProgressBar,
            Is::RadioButton => Self::RadioButton,
            Is::Row => Self::TableRow,
            Is::RowHeader => Self::RowHeader,
            Is::SectionFooter | Is::DocPageFooter => Self::Footer,
            Is::SectionHeader | Is::DocPageHeader => Self::Header,
            Is::ScrollBar => Self::ScrollBar,
            Is::Slider => Self::Slider,
            Is::SpinButton => Self::SpinButton,
            Is::Splitter | Is::DocPageBreak => Self::Separator,
            Is::Status => Self::StatusBar,
            Is::Tab => Self::PageTab,
            Is::TabList => Self::PageTabList,
            Is::TabPanel => Self::ScrollPane,
            Is::Table | Is::Grid | Is::ListGrid => Self::Table,
            Is::Terminal => Self::Terminal,
            Is::PasswordInput => Self::PasswordText,
            Is::TextInput
            | Is::MultilineTextInput
            | Is::SearchInput
            | Is::EmailInput
            | Is::NumberInput
            | Is::PhoneNumberInput
            | Is::UrlInput => Self::Entry,
            Is::DateInput | Is::DateTimeInput | Is::WeekInput | Is::MonthInput | Is::TimeInput => {
                Self::DateEditor
            }
            Is::TextRun
            | Is::LineBreak
            | Is::ListMarker
            | Is::Mark
            | Is::RubyAnnotation
            | Is::Abbr
            | Is::Code
            | Is::Emphasis
            | Is::Strong
            | Is::Time => Self::Static,
            Is::Timer => Self::Timer,
            Is::TitleBar => Self::TitleBar,
            Is::Toolbar => Self::ToolBar,
            Is::Tooltip => Self::ToolTip,
            Is::Tree => Self::Tree,
            Is::TreeGrid => Self::TreeTable,
            Is::TreeItem => Self::TreeItem,
            Is::Video => Self::Video,
            // A window with a title. Those without are called windows.
            Is::Window => Self::Frame,
            Is::ImeCandidate | Is::Keyboard => Self::RedundantObject,
            Is::Details
            | Is::Figure
            | Is::Feed
            | Is::GraphicsObject
            | Is::Group
            | Is::Pane
            | Is::ScrollView
            | Is::RadioGroup
            | Is::RowGroup
            | Is::WebView => Self::Panel,
            Is::Unknown | Is::Caret => Self::Unknown,
            Is::Comment
            | Is::Suggestion
            | Is::GenericContainer
            | Is::Ruby
            | Is::Section
            | Is::LayoutTable
            | Is::LayoutTableCell
            | Is::LayoutTableRow => Self::Section,
            // The parts of books.
            _ => Self::Landmark,
        }
    }
}

/// Numbers of states, which are bits in what is sent.
#[allow(dead_code)]
pub(super) mod state {
    pub const ACTIVE: u32 = 1;
    pub const BUSY: u32 = 3;
    pub const CHECKED: u32 = 4;
    pub const COLLAPSED: u32 = 5;
    pub const DEFUNCT: u32 = 6;
    pub const EDITABLE: u32 = 7;
    pub const ENABLED: u32 = 8;
    pub const EXPANDABLE: u32 = 9;
    pub const EXPANDED: u32 = 10;
    pub const FOCUSABLE: u32 = 11;
    pub const FOCUSED: u32 = 12;
    pub const HORIZONTAL: u32 = 14;
    pub const MODAL: u32 = 16;
    pub const MULTI_LINE: u32 = 17;
    pub const MULTISELECTABLE: u32 = 18;
    pub const PRESSED: u32 = 20;
    pub const SELECTABLE: u32 = 22;
    pub const SELECTED: u32 = 23;
    pub const SENSITIVE: u32 = 24;
    pub const SHOWING: u32 = 25;
    pub const SINGLE_LINE: u32 = 26;
    pub const VERTICAL: u32 = 29;
    pub const VISIBLE: u32 = 30;
    pub const INDETERMINATE: u32 = 32;
    pub const REQUIRED: u32 = 33;
    pub const SELECTABLE_TEXT: u32 = 38;
    pub const CHECKABLE: u32 = 41;
    pub const HAS_POPUP: u32 = 42;
    pub const READ_ONLY: u32 = 43;

    /// The names that events use, by number.
    pub const NAMES: [&str; 44] = [
        "invalid",
        "active",
        "armed",
        "busy",
        "checked",
        "collapsed",
        "defunct",
        "editable",
        "enabled",
        "expandable",
        "expanded",
        "focusable",
        "focused",
        "has-tooltip",
        "horizontal",
        "iconified",
        "modal",
        "multi-line",
        "multiselectable",
        "opaque",
        "pressed",
        "resizable",
        "selectable",
        "selected",
        "sensitive",
        "showing",
        "single-line",
        "stale",
        "transient",
        "vertical",
        "visible",
        "manages-descendants",
        "indeterminate",
        "required",
        "truncated",
        "animated",
        "invalid-entry",
        "supports-autocompletion",
        "selectable-text",
        "is-default",
        "visited",
        "checkable",
        "has-popup",
        "read-only",
    ];
}

/// The states of an element, as bits.
pub(super) fn states(node: &NodeRef<'_>, window_active: bool) -> u64 {
    use state::*;
    let mut set = 0u64;
    let mut add = |when: bool, state: u32| {
        if when {
            set |= 1 << state;
        }
    };
    let is_window = node.is_root()
        || node.is_dialog()
            && node
                .tree_state
                .active_dialog()
                .is_some_and(|d| d.id() == node.id());
    add(window_active && is_window, ACTIVE);
    let input = node.is_text_input();
    add(input && !node.is_read_only(), EDITABLE);
    add(input, SELECTABLE_TEXT);
    add(input && node.is_multiline(), MULTI_LINE);
    add(input && !node.is_multiline(), SINGLE_LINE);
    add(node.is_focusable(&filter), FOCUSABLE);
    add(node.is_focused(), FOCUSED);
    let shown = filter(node) == FilterResult::Include;
    add(shown, VISIBLE);
    add(shown, SHOWING);
    add(node.is_required(), REQUIRED);
    add(node.is_multiselectable(), MULTISELECTABLE);
    add(
        node.orientation() == Some(Orientation::Horizontal),
        HORIZONTAL,
    );
    add(node.orientation() == Some(Orientation::Vertical), VERTICAL);
    add(node.is_busy(), BUSY);
    add(node.is_modal(), MODAL);
    add(node.has_popup().is_some(), HAS_POPUP);
    if let Some(expanded) = node.data().is_expanded() {
        add(true, EXPANDABLE);
        add(expanded, EXPANDED);
        add(!expanded, COLLAPSED);
    }
    if let Some(selected) = node.is_selected() {
        add(!node.is_disabled(), SELECTABLE);
        add(selected, SELECTED);
    }
    let toggle = Role::of(node) == Role::ToggleButton;
    add(node.toggled().is_some() && !toggle, CHECKABLE);
    add(node.toggled() == Some(Toggled::True) && toggle, PRESSED);
    add(node.toggled() == Some(Toggled::True) && !toggle, CHECKED);
    let unknown = node.role() == Is::ProgressIndicator && node.numeric_value().is_none();
    add(
        node.toggled() == Some(Toggled::Mixed) || unknown,
        INDETERMINATE,
    );
    if !node.is_disabled() {
        let fixed = node.is_read_only_supported() && node.is_read_only();
        add(fixed, READ_ONLY);
        add(true, ENABLED);
        add(true, SENSITIVE);
    }
    set
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_of_roles_are_those_of_the_protocol() {
        // From atspi-constants.h.
        assert_eq!(Role::CheckBox as u8, 7);
        assert_eq!(Role::Frame as u8, 23);
        assert_eq!(Role::Button as u8, 43);
        assert_eq!(Role::Terminal as u8, 60);
        assert_eq!(Role::Application as u8, 75);
        assert_eq!(Role::Entry as u8, 79);
        assert_eq!(Role::Heading as u8, 83);
        assert_eq!(Role::Link as u8, 88);
        assert_eq!(Role::Landmark as u8, 110);
        assert_eq!(Role::Static as u8, 116);
        assert_eq!(Role::PushButtonMenu as u8, 129);
        assert_eq!(Role::Heading.name(), "heading");
        assert_eq!(state::NAMES[state::READ_ONLY as usize], "read-only");
        assert_eq!(state::NAMES[state::SHOWING as usize], "showing");
        assert_eq!(
            state::NAMES[state::SELECTABLE_TEXT as usize],
            "selectable-text"
        );
    }
}
