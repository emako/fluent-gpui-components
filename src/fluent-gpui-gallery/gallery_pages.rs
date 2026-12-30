use fluent_gpui_components::NavKind;

/// Page discriminants are the corresponding navigation indices in `ENTRIES`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
#[repr(usize)]
pub enum Page {
    Home,
    Sep,
    CatBasic,
    Button,
    Split,
    ToggleSplit,
    Checkbox,
    ColorPicker,
    ToolkitColorPicker,
    Combo,
    Radio,
    RadioButtons,
    Rating,
    RadialGauge,
    RangeSelector,
    Segmented,
    Slider,
    Thumb,
    Toggle,
    CatCollections,
    Flipview,
    Gridview,
    ItemsView,
    ItemsControl,
    Presenters,
    Selection,
    Listview,
    Listbox,
    PullRefresh,
    Details,
    DetailsPane,
    Table,
    TreeView,
    SemanticZoom,
    CatDatetime,
    Calendar,
    DatePicker,
    TimePicker,
    Looping,
    CatLayout,
    Expander,
    Panels,
    ContentHosts,
    TileLayouts,
    Parts,
    DeveloperTools,
    ParallaxView,
    Sizers,
    FlowLayouts,
    HeaderedControls,
    LayoutTransformControl,
    SwitchPresenter,
    SettingsControls,
    SplitView,
    Pager,
    ScrollBar,
    ScrollView,
    CatMedia,
    AnimatedIcon,
    IconSources,
    Image,
    ImageCropper,
    CameraPreview,
    Ink,
    Map,
    Player,
    PersonPicture,
    Motion,
    CatMenus,
    Commandbar,
    AppBar,
    AppBarButtons,
    TabbedCommandBar,
    CommandFlyout,
    Menus,
    Dialog,
    TaskDialog,
    TeachingTip,
    CatNavigation,
    Breadcrumb,
    Hub,
    Frame,
    NavigationView,
    SelectorBar,
    Pivot,
    Tabview,
    CatStatus,
    Badge,
    Infobar,
    Progress,
    Tooltip,
    CatText,
    Autosuggest,
    TokenizingTextBox,
    RichSuggestBox,
    Numberbox,
    Typography,
    TextFlow,
    Textbox,
    CatWindowing,
    TitleBar,
    Materials,
    OverlayPresenter,
    SwapChain,
    DragDrop,
    Settings,
}

pub struct Entry {
    pub page: Page,
    pub kind: NavKind,
    pub category: Option<Page>,
    pub icon: Option<&'static str>,
    pub label: Option<&'static str>,
    pub blurb: &'static str,
}

pub const ENTRIES: [Entry; 106] = [
    Entry {
        page: Page::Home,
        kind: NavKind::Item,
        category: None,
        icon: Some("Home"),
        label: Some("Home"),
        blurb: "",
    },
    Entry {
        page: Page::Sep,
        kind: NavKind::Separator,
        category: None,
        icon: None,
        label: None,
        blurb: "",
    },
    Entry {
        page: Page::CatBasic,
        kind: NavKind::Item,
        category: None,
        icon: Some("CheckboxComposite"),
        label: Some("Basic input"),
        blurb: "Buttons, checkboxes, color picker, combos, radios, ratings, Segmented, sliders, and switches.",
    },
    Entry {
        page: Page::Button,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("Button"),
        blurb: "",
    },
    Entry {
        page: Page::Split,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("SplitButton"),
        blurb: "",
    },
    Entry {
        page: Page::ToggleSplit,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("ToggleSplitButton"),
        blurb: "",
    },
    Entry {
        page: Page::Checkbox,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("CheckBox"),
        blurb: "",
    },
    Entry {
        page: Page::ColorPicker,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("ColorPicker"),
        blurb: "",
    },
    Entry {
        page: Page::ToolkitColorPicker,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("Toolkit ColorPicker"),
        blurb: "Choose a spectrum, a palette swatch or individual channels.",
    },
    Entry {
        page: Page::Combo,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("ComboBox"),
        blurb: "",
    },
    Entry {
        page: Page::Radio,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("RadioButton"),
        blurb: "",
    },
    Entry {
        page: Page::RadioButtons,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("RadioButtons"),
        blurb: "",
    },
    Entry {
        page: Page::Rating,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("RatingControl"),
        blurb: "",
    },
    Entry {
        page: Page::RadialGauge,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("RadialGauge"),
        blurb: "Set a value on a circular scale.",
    },
    Entry {
        page: Page::RangeSelector,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("RangeSelector"),
        blurb: "Set the start and end of a range with two thumbs.",
    },
    Entry {
        page: Page::Segmented,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("Segmented"),
        blurb: "Choose how a view is displayed or change a setting.",
    },
    Entry {
        page: Page::Slider,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("Slider"),
        blurb: "",
    },
    Entry {
        page: Page::Thumb,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("Thumb"),
        blurb: "Drag a thumb along a scale with TickBar.",
    },
    Entry {
        page: Page::Toggle,
        kind: NavKind::Child,
        category: Some(Page::CatBasic),
        icon: None,
        label: Some("ToggleSwitch"),
        blurb: "",
    },
    Entry {
        page: Page::CatCollections,
        kind: NavKind::Item,
        category: None,
        icon: Some("TiltDown"),
        label: Some("Collections"),
        blurb: "FlipView, GridView, ItemsView, ListView, ListBox, PullToRefresh, Details header, DetailsPane, TableView, TreeView, and SemanticZoom.",
    },
    Entry {
        page: Page::Flipview,
        kind: NavKind::Child,
        category: Some(Page::CatCollections),
        icon: None,
        label: Some("FlipView"),
        blurb: "",
    },
    Entry {
        page: Page::Gridview,
        kind: NavKind::Child,
        category: Some(Page::CatCollections),
        icon: None,
        label: Some("GridView"),
        blurb: "",
    },
    Entry {
        page: Page::ItemsView,
        kind: NavKind::Child,
        category: Some(Page::CatCollections),
        icon: None,
        label: Some("ItemsView"),
        blurb: "",
    },
    Entry {
        page: Page::ItemsControl,
        kind: NavKind::Child,
        category: Some(Page::CatCollections),
        icon: None,
        label: Some("ItemsControl"),
        blurb: "Compare virtualized item panels and inspect the realized range.",
    },
    Entry {
        page: Page::Presenters,
        kind: NavKind::Child,
        category: Some(Page::CatCollections),
        icon: None,
        label: Some("Item presenters"),
        blurb: "Compare custom item presentation with Reveal feedback.",
    },
    Entry {
        page: Page::Selection,
        kind: NavKind::Child,
        category: Some(Page::CatCollections),
        icon: None,
        label: Some("Shared selection"),
        blurb: "Synchronize five different views of a keyed collection.",
    },
    Entry {
        page: Page::Listview,
        kind: NavKind::Child,
        category: Some(Page::CatCollections),
        icon: None,
        label: Some("ListView"),
        blurb: "",
    },
    Entry {
        page: Page::Listbox,
        kind: NavKind::Child,
        category: Some(Page::CatCollections),
        icon: None,
        label: Some("ListBox"),
        blurb: "",
    },
    Entry {
        page: Page::PullRefresh,
        kind: NavKind::Child,
        category: Some(Page::CatCollections),
        icon: None,
        label: Some("PullToRefresh"),
        blurb: "",
    },
    Entry {
        page: Page::Details,
        kind: NavKind::Child,
        category: Some(Page::CatCollections),
        icon: None,
        label: Some("Details header"),
        blurb: "Sort, resize, and reorder columns in a file list.",
    },
    Entry {
        page: Page::DetailsPane,
        kind: NavKind::Child,
        category: Some(Page::CatCollections),
        icon: None,
        label: Some("DetailsPane"),
        blurb: "Inspect the selected item beside a list or in a right-side drawer.",
    },
    Entry {
        page: Page::Table,
        kind: NavKind::Child,
        category: Some(Page::CatCollections),
        icon: None,
        label: Some("TableView"),
        blurb: "Preview a typed virtualized table with sortable columns and persistent row selection.",
    },
    Entry {
        page: Page::TreeView,
        kind: NavKind::Child,
        category: Some(Page::CatCollections),
        icon: None,
        label: Some("TreeView"),
        blurb: "",
    },
    Entry {
        page: Page::SemanticZoom,
        kind: NavKind::Child,
        category: Some(Page::CatCollections),
        icon: None,
        label: Some("SemanticZoom"),
        blurb: "Move between a directory of names and an alphabetical group index.",
    },
    Entry {
        page: Page::CatDatetime,
        kind: NavKind::Item,
        category: None,
        icon: Some("DateTime"),
        label: Some("Date & time"),
        blurb: "CalendarView, DatePicker, TimePicker, and the LoopingSelector beneath the pickers.",
    },
    Entry {
        page: Page::Calendar,
        kind: NavKind::Child,
        category: Some(Page::CatDatetime),
        icon: None,
        label: Some("CalendarView"),
        blurb: "",
    },
    Entry {
        page: Page::DatePicker,
        kind: NavKind::Child,
        category: Some(Page::CatDatetime),
        icon: None,
        label: Some("DatePicker"),
        blurb: "",
    },
    Entry {
        page: Page::TimePicker,
        kind: NavKind::Child,
        category: Some(Page::CatDatetime),
        icon: None,
        label: Some("TimePicker"),
        blurb: "",
    },
    Entry {
        page: Page::Looping,
        kind: NavKind::Child,
        category: Some(Page::CatDatetime),
        icon: None,
        label: Some("LoopingSelector"),
        blurb: "",
    },
    Entry {
        page: Page::CatLayout,
        kind: NavKind::Item,
        category: None,
        icon: Some("PreviewLink"),
        label: Some("Layout & scrolling"),
        blurb: "Expander, SettingsCard, SettingsExpander, SplitView, PagerControl, and ScrollBar.",
    },
    Entry {
        page: Page::Expander,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("Expander"),
        blurb: "",
    },
    Entry {
        page: Page::Panels,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("Panels"),
        blurb: "Arrange content with Grid, UniformGrid, DockPanel, StackPanel, WrapPanel and RelativePanel.",
    },
    Entry {
        page: Page::ContentHosts,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("ContentControl"),
        blurb: "Swap templates, align content and animate changes.",
    },
    Entry {
        page: Page::TileLayouts,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("Tile layouts"),
        blurb: "Lay out equal cells and tiles with different spans.",
    },
    Entry {
        page: Page::Parts,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("Toolkit parts"),
        blurb: "Use crop handles and removable tokens individually.",
    },
    Entry {
        page: Page::DeveloperTools,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("Developer tools"),
        blurb: "Inspect alignment and keyboard focus.",
    },
    Entry {
        page: Page::ParallaxView,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("ParallaxView"),
        blurb: "Scroll content and a background at different speeds.",
    },
    Entry {
        page: Page::Sizers,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("Sizers"),
        blurb: "Resize grid columns with GridSplitter or adjust content and numeric values with ContentSizer and PropertySizer.",
    },
    Entry {
        page: Page::FlowLayouts,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("Staggered and wrap layouts"),
        blurb: "Explore masonry and virtualized wrapping.",
    },
    Entry {
        page: Page::HeaderedControls,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("Headered controls"),
        blurb: "Group content and lists with headers, metadata and size constraints.",
    },
    Entry {
        page: Page::LayoutTransformControl,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("LayoutTransformControl"),
        blurb: "Rotate, scale and skew a vector inside its measured layout.",
    },
    Entry {
        page: Page::SwitchPresenter,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("SwitchPresenter"),
        blurb: "Build only the content matching the current value.",
    },
    Entry {
        page: Page::SettingsControls,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("Settings Controls"),
        blurb: "Compose a responsive settings page with SettingsCard and SettingsExpander.",
    },
    Entry {
        page: Page::SplitView,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("SplitView"),
        blurb: "",
    },
    Entry {
        page: Page::Pager,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("PagerControl"),
        blurb: "",
    },
    Entry {
        page: Page::ScrollBar,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("ScrollBar"),
        blurb: "",
    },
    Entry {
        page: Page::ScrollView,
        kind: NavKind::Child,
        category: Some(Page::CatLayout),
        icon: None,
        label: Some("ScrollView"),
        blurb: "Navigate by labelled offsets and resize the content around an anchor.",
    },
    Entry {
        page: Page::CatMedia,
        kind: NavKind::Item,
        category: None,
        icon: Some("SlideShow"),
        label: Some("Media & motion"),
        blurb: "Animated icons, images, ink, maps, PersonPicture, and Fluent motion curves.",
    },
    Entry {
        page: Page::AnimatedIcon,
        kind: NavKind::Child,
        category: Some(Page::CatMedia),
        icon: None,
        label: Some("AnimatedIcon"),
        blurb: "Interactive icons for buttons and navigation.",
    },
    Entry {
        page: Page::IconSources,
        kind: NavKind::Child,
        category: Some(Page::CatMedia),
        icon: None,
        label: Some("Icon sources"),
        blurb: "Symbols, image masks and vector paths from one reusable source.",
    },
    Entry {
        page: Page::Image,
        kind: NavKind::Child,
        category: Some(Page::CatMedia),
        icon: None,
        label: Some("Image"),
        blurb: "",
    },
    Entry {
        page: Page::ImageCropper,
        kind: NavKind::Child,
        category: Some(Page::CatMedia),
        icon: None,
        label: Some("ImageCropper"),
        blurb: "Move and resize a crop region.",
    },
    Entry {
        page: Page::CameraPreview,
        kind: NavKind::Child,
        category: Some(Page::CatMedia),
        icon: None,
        label: Some("CameraPreview"),
        blurb: "Preview live frames from a color camera.",
    },
    Entry {
        page: Page::Ink,
        kind: NavKind::Child,
        category: Some(Page::CatMedia),
        icon: None,
        label: Some("InkCanvas"),
        blurb: "Draw, erase, and undo editable strokes with InkToolbar.",
    },
    Entry {
        page: Page::Map,
        kind: NavKind::Child,
        category: Some(Page::CatMedia),
        icon: None,
        label: Some("MapControl"),
        blurb: "Explore an offline vector plan with markers, routes, and pointer-centered zoom.",
    },
    Entry {
        page: Page::Player,
        kind: NavKind::Child,
        category: Some(Page::CatMedia),
        icon: None,
        label: Some("MediaPlayerElement"),
        blurb: "Play, pause, seek and switch tracks with MediaTransportControls.",
    },
    Entry {
        page: Page::PersonPicture,
        kind: NavKind::Child,
        category: Some(Page::CatMedia),
        icon: None,
        label: Some("PersonPicture"),
        blurb: "",
    },
    Entry {
        page: Page::Motion,
        kind: NavKind::Child,
        category: Some(Page::CatMedia),
        icon: None,
        label: Some("Motion"),
        blurb: "",
    },
    Entry {
        page: Page::CatMenus,
        kind: NavKind::Item,
        category: None,
        icon: Some("Save"),
        label: Some("Menus, dialogs & flyouts"),
        blurb: "CommandBar, menus and links, ContentDialog, TaskDialog, and TeachingTip.",
    },
    Entry {
        page: Page::Commandbar,
        kind: NavKind::Child,
        category: Some(Page::CatMenus),
        icon: None,
        label: Some("CommandBar"),
        blurb: "",
    },
    Entry {
        page: Page::AppBar,
        kind: NavKind::Child,
        category: Some(Page::CatMenus),
        icon: None,
        label: Some("AppBar"),
        blurb: "Expand or dismiss a workspace action bar.",
    },
    Entry {
        page: Page::AppBarButtons,
        kind: NavKind::Child,
        category: Some(Page::CatMenus),
        icon: None,
        label: Some("AppBar buttons"),
        blurb: "Combine commands, toggles and a split flyout item.",
    },
    Entry {
        page: Page::TabbedCommandBar,
        kind: NavKind::Child,
        category: Some(Page::CatMenus),
        icon: None,
        label: Some("TabbedCommandBar"),
        blurb: "Switch between groups of commands.",
    },
    Entry {
        page: Page::CommandFlyout,
        kind: NavKind::Child,
        category: Some(Page::CatMenus),
        icon: None,
        label: Some("CommandBarFlyout"),
        blurb: "Primary and secondary commands in an anchored flyout.",
    },
    Entry {
        page: Page::Menus,
        kind: NavKind::Child,
        category: Some(Page::CatMenus),
        icon: None,
        label: Some("Menus & links"),
        blurb: "",
    },
    Entry {
        page: Page::Dialog,
        kind: NavKind::Child,
        category: Some(Page::CatMenus),
        icon: None,
        label: Some("ContentDialog"),
        blurb: "",
    },
    Entry {
        page: Page::TaskDialog,
        kind: NavKind::Child,
        category: Some(Page::CatMenus),
        icon: None,
        label: Some("TaskDialog"),
        blurb: "",
    },
    Entry {
        page: Page::TeachingTip,
        kind: NavKind::Child,
        category: Some(Page::CatMenus),
        icon: None,
        label: Some("TeachingTip"),
        blurb: "",
    },
    Entry {
        page: Page::CatNavigation,
        kind: NavKind::Item,
        category: None,
        icon: Some("GlobalNavButton"),
        label: Some("Navigation"),
        blurb: "BreadcrumbBar, Frame, NavigationView, SelectorBar, Pivot, and TabView.",
    },
    Entry {
        page: Page::Breadcrumb,
        kind: NavKind::Child,
        category: Some(Page::CatNavigation),
        icon: None,
        label: Some("BreadcrumbBar"),
        blurb: "",
    },
    Entry {
        page: Page::Hub,
        kind: NavKind::Child,
        category: Some(Page::CatNavigation),
        icon: None,
        label: Some("Hub"),
        blurb: "Browse sections under a shared header.",
    },
    Entry {
        page: Page::Frame,
        kind: NavKind::Child,
        category: Some(Page::CatNavigation),
        icon: None,
        label: Some("Frame"),
        blurb: "Open another page and navigate back to a cached editor.",
    },
    Entry {
        page: Page::NavigationView,
        kind: NavKind::Child,
        category: Some(Page::CatNavigation),
        icon: None,
        label: Some("NavigationView"),
        blurb: "",
    },
    Entry {
        page: Page::SelectorBar,
        kind: NavKind::Child,
        category: Some(Page::CatNavigation),
        icon: None,
        label: Some("SelectorBar"),
        blurb: "",
    },
    Entry {
        page: Page::Pivot,
        kind: NavKind::Child,
        category: Some(Page::CatNavigation),
        icon: None,
        label: Some("Pivot"),
        blurb: "Switch between related pages with named headers and arrow keys.",
    },
    Entry {
        page: Page::Tabview,
        kind: NavKind::Child,
        category: Some(Page::CatNavigation),
        icon: None,
        label: Some("TabView"),
        blurb: "",
    },
    Entry {
        page: Page::CatStatus,
        kind: NavKind::Item,
        category: None,
        icon: Some("Info"),
        label: Some("Status & info"),
        blurb: "InfoBadge, InfoBar, progress, and tooltips.",
    },
    Entry {
        page: Page::Badge,
        kind: NavKind::Child,
        category: Some(Page::CatStatus),
        icon: None,
        label: Some("InfoBadge"),
        blurb: "",
    },
    Entry {
        page: Page::Infobar,
        kind: NavKind::Child,
        category: Some(Page::CatStatus),
        icon: None,
        label: Some("InfoBar"),
        blurb: "",
    },
    Entry {
        page: Page::Progress,
        kind: NavKind::Child,
        category: Some(Page::CatStatus),
        icon: None,
        label: Some("Progress"),
        blurb: "",
    },
    Entry {
        page: Page::Tooltip,
        kind: NavKind::Child,
        category: Some(Page::CatStatus),
        icon: None,
        label: Some("ToolTip"),
        blurb: "",
    },
    Entry {
        page: Page::CatText,
        kind: NavKind::Item,
        category: None,
        icon: Some("Font"),
        label: Some("Text"),
        blurb: "AutoSuggestBox, TokenizingTextBox, NumberBox, typography, and TextBox.",
    },
    Entry {
        page: Page::Autosuggest,
        kind: NavKind::Child,
        category: Some(Page::CatText),
        icon: None,
        label: Some("AutoSuggestBox"),
        blurb: "",
    },
    Entry {
        page: Page::TokenizingTextBox,
        kind: NavKind::Child,
        category: Some(Page::CatText),
        icon: None,
        label: Some("TokenizingTextBox"),
        blurb: "Choose suggestions or enter tags separated by commas.",
    },
    Entry {
        page: Page::RichSuggestBox,
        kind: NavKind::Child,
        category: Some(Page::CatText),
        icon: None,
        label: Some("RichSuggestBox"),
        blurb: "Insert mentions and topics into a document.",
    },
    Entry {
        page: Page::Numberbox,
        kind: NavKind::Child,
        category: Some(Page::CatText),
        icon: None,
        label: Some("NumberBox"),
        blurb: "",
    },
    Entry {
        page: Page::Typography,
        kind: NavKind::Child,
        category: Some(Page::CatText),
        icon: None,
        label: Some("Typography"),
        blurb: "",
    },
    Entry {
        page: Page::TextFlow,
        kind: NavKind::Child,
        category: Some(Page::CatText),
        icon: None,
        label: Some("Rich text overflow"),
        blurb: "Flow formatted text across columns and change their line limits.",
    },
    Entry {
        page: Page::Textbox,
        kind: NavKind::Child,
        category: Some(Page::CatText),
        icon: None,
        label: Some("TextBox"),
        blurb: "",
    },
    Entry {
        page: Page::CatWindowing,
        kind: NavKind::Item,
        category: None,
        icon: Some("TaskView"),
        label: Some("Windowing & system"),
        blurb: "TitleBar, window materials, and drag and drop.",
    },
    Entry {
        page: Page::TitleBar,
        kind: NavKind::Child,
        category: Some(Page::CatWindowing),
        icon: None,
        label: Some("TitleBar"),
        blurb: "",
    },
    Entry {
        page: Page::Materials,
        kind: NavKind::Child,
        category: Some(Page::CatWindowing),
        icon: None,
        label: Some("Materials"),
        blurb: "",
    },
    Entry {
        page: Page::OverlayPresenter,
        kind: NavKind::Child,
        category: Some(Page::CatWindowing),
        icon: None,
        label: Some("Overlay and backdrop"),
        blurb: "Recolor an alpha mask and preview surface-local materials.",
    },
    Entry {
        page: Page::SwapChain,
        kind: NavKind::Child,
        category: Some(Page::CatWindowing),
        icon: None,
        label: Some("SwapChainPanel"),
        blurb: "Present a BGRA frame behind GPUI content.",
    },
    Entry {
        page: Page::DragDrop,
        kind: NavKind::Child,
        category: Some(Page::CatWindowing),
        icon: None,
        label: Some("Drag and drop"),
        blurb: "",
    },
    Entry {
        page: Page::Settings,
        kind: NavKind::Footer,
        category: None,
        icon: Some("Settings"),
        label: Some("Settings"),
        blurb: "",
    },
];

pub const ALIASES: [(Page, &str); 109] = [
    (Page::Commandbar, "CommandBarOverflowPresenter"),
    (Page::Presenters, "GroupItem"),
    (Page::Presenters, "ListViewItemPresenter"),
    (Page::Presenters, "GridViewItemPresenter"),
    (Page::Presenters, "RevealListViewItemPresenter"),
    (Page::Presenters, "ScrollContentPresenter"),
    (Page::Parts, "ImageCropperThumb"),
    (Page::Parts, "TokenizingTextBoxItem"),
    (Page::Parts, "FlyoutPresenter"),
    (Page::SwapChain, "SwapChainBackgroundPanel"),
    (Page::Player, "MediaPlayerPresenter"),
    (Page::AppBarButtons, "MenuFlyoutPresenter"),
    (Page::ContentHosts, "ContentPresenter"),
    (Page::ContentHosts, "UserControl"),
    (Page::ContentHosts, "ItemsPresenter"),
    (Page::AppBarButtons, "AppBarButton"),
    (Page::AppBarButtons, "AppBarToggleButton"),
    (Page::AppBarButtons, "AppBarElementContainer"),
    (Page::AppBarButtons, "AppBarSeparator"),
    (Page::AppBarButtons, "SplitMenuFlyoutItem"),
    (Page::Thumb, "TickBar"),
    (Page::ItemsControl, "ItemsStackPanel"),
    (Page::ItemsControl, "ItemsWrapGrid"),
    (Page::ItemsControl, "WrapGrid"),
    (Page::ItemsControl, "VirtualizingStackPanel"),
    (Page::ItemsControl, "CarouselPanel"),
    (Page::ItemsControl, "ItemsRepeaterScrollHost"),
    (Page::AppBar, "InfoBarPanel"),
    (Page::Hub, "HubSection"),
    (Page::OverlayPresenter, "MonochromaticOverlayPresenter"),
    (Page::OverlayPresenter, "SystemBackdropElement"),
    (Page::ToolkitColorPicker, "ColorPickerButton"),
    (Page::ToolkitColorPicker, "ColorPickerSlider"),
    (Page::ToolkitColorPicker, "ColorPreviewer"),
    (Page::TileLayouts, "EqualPanel"),
    (Page::TileLayouts, "VariableSizedWrapGrid"),
    (Page::TileLayouts, "LayoutPanel"),
    (Page::TileLayouts, "StackLayout"),
    (Page::DeveloperTools, "FocusTracker"),
    (Page::DeveloperTools, "AlignmentGrid"),
    (Page::TreeView, "HeaderedTreeView"),
    (Page::Sizers, "PropertySizer"),
    (Page::HeaderedControls, "HeaderedContentControl"),
    (Page::HeaderedControls, "HeaderedItemsControl"),
    (Page::HeaderedControls, "MetadataControl"),
    (Page::HeaderedControls, "ConstrainedBox"),
    (Page::FlowLayouts, "StaggeredPanel"),
    (Page::FlowLayouts, "StaggeredLayout"),
    (Page::FlowLayouts, "WrapLayout"),
    (Page::Player, "MediaTransportControls"),
    (Page::Player, "MediaPlaybackSource"),
    (Page::Map, "MapIcon"),
    (Page::Map, "MapElementsLayer"),
    (Page::Map, "MapPolyline"),
    (Page::Ink, "InkToolbar"),
    (Page::Ink, "InkPresenter"),
    (Page::Ink, "InkStrokeContainer"),
    (Page::DetailsPane, "Drawer"),
    (Page::Table, "TableViewColumn"),
    (Page::Table, "TableViewGroup"),
    (Page::Panels, "Grid"),
    (Page::Panels, "UniformGrid"),
    (Page::Panels, "DockPanel"),
    (Page::Sizers, "GridSplitter"),
    (Page::Sizers, "ContentSizer"),
    (Page::TokenizingTextBox, "Tags"),
    (Page::Panels, "StackPanel"),
    (Page::Panels, "WrapPanel"),
    (Page::Panels, "RelativePanel"),
    (Page::Panels, "Border"),
    (Page::Panels, "Canvas"),
    (Page::Panels, "Viewbox"),
    (Page::Selection, "CurrentItem"),
    (Page::Selection, "SelectionModel"),
    (Page::Selection, "ItemsSourceView"),
    (Page::Frame, "Page"),
    (Page::Frame, "PageStackEntry"),
    (Page::Frame, "NavigationCacheMode"),
    (Page::PullRefresh, "RefreshVisualizer"),
    (Page::Textbox, "RichEditBox"),
    (Page::DatePicker, "CalendarDatePicker"),
    (Page::Pivot, "PivotItem"),
    (Page::SemanticZoom, "SemanticZoomLocation"),
    (Page::ScrollView, "ScrollPresenter"),
    (Page::ScrollView, "AnnotatedScrollBar"),
    (Page::TextFlow, "RichTextBlock"),
    (Page::TextFlow, "RichTextBlockOverflow"),
    (Page::IconSources, "SymbolIcon"),
    (Page::IconSources, "BitmapIcon"),
    (Page::IconSources, "ImageIcon"),
    (Page::IconSources, "PathIcon"),
    (Page::IconSources, "IconSource"),
    (Page::IconSources, "IconSourceElement"),
    (Page::IconSources, "FontIcon"),
    (Page::Button, "CopyButton"),
    (Page::Segmented, "Segment"),
    (Page::SettingsControls, "SettingsCard"),
    (Page::SettingsControls, "SettingCard"),
    (Page::SettingsControls, "SettingsExpander"),
    (Page::SettingsControls, "SettingExpander"),
    (Page::Textbox, "PasswordBox"),
    (Page::Progress, "ProgressBar"),
    (Page::Progress, "ProgressRing"),
    (Page::Flipview, "PipsPager"),
    (Page::Menus, "HyperlinkButton"),
    (Page::Menus, "MenuBar"),
    (Page::Menus, "MenuFlyout"),
    (Page::PullRefresh, "RefreshContainer"),
    (Page::TaskDialog, "XDialog"),
];

pub fn is_category(page: Page) -> bool {
    matches!(
        page,
        Page::CatBasic
            | Page::CatCollections
            | Page::CatDatetime
            | Page::CatLayout
            | Page::CatMedia
            | Page::CatMenus
            | Page::CatNavigation
            | Page::CatStatus
            | Page::CatText
            | Page::CatWindowing
    )
}

pub fn label(page: Page) -> &'static str {
    ENTRIES[page as usize].label.unwrap_or("")
}

pub fn blurb(page: Page) -> &'static str {
    ENTRIES[page as usize].blurb
}

pub fn children_of(category: Page) -> Vec<Page> {
    ENTRIES
        .iter()
        .filter(|e| e.category == Some(category))
        .map(|e| e.page)
        .collect()
}

fn norm(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

fn rank_of(query: &str, text: &str) -> u8 {
    let k = norm(text);
    match k.find(query) {
        None => 0,
        Some(0) if k == query => 3,
        Some(0) => 2,
        Some(_) => 1,
    }
}

fn rank(query: &str, page: Page) -> u8 {
    let aliases = ALIASES
        .iter()
        .filter(|(p, _)| *p == page)
        .map(|(_, a)| rank_of(query, a));
    aliases
        .chain(std::iter::once(rank_of(query, label(page))))
        .max()
        .unwrap_or(0)
}

pub fn search(query: &str) -> Vec<&'static str> {
    let k = norm(query);
    let mut out = Vec::new();
    if k.is_empty() {
        return out;
    }
    for want in [3, 2, 1] {
        for entry in ENTRIES.iter().filter(|e| e.label.is_some()) {
            if out.len() == 8 {
                return out;
            }
            if rank(&k, entry.page) == want {
                if let Some(l) = entry.label {
                    out.push(l);
                }
            }
        }
    }
    out
}

pub fn find(query: &str) -> Option<Page> {
    let k = norm(query);
    if k.is_empty() {
        return None;
    }
    let mut found = None;
    let mut ambiguous = false;
    for entry in ENTRIES.iter().filter(|e| e.label.is_some()) {
        match rank(&k, entry.page) {
            3 => return Some(entry.page),
            0 => {}
            _ => {
                ambiguous = ambiguous || found.is_some();
                found = Some(entry.page);
            }
        }
    }
    if ambiguous { None } else { found }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn toolkit_search_preserves_gallery_settings_and_navigation_indices() {
        for (index, entry) in ENTRIES.iter().enumerate() {
            assert_eq!(entry.page as usize, index);
        }
        assert_eq!(find("Settings"), Some(Page::Settings));
        assert_eq!(find("GroupItem"), Some(Page::Presenters));
        assert_eq!(find("ListViewItemPresenter"), Some(Page::Presenters));
        assert_eq!(find("GridViewItemPresenter"), Some(Page::Presenters));
        assert_eq!(find("RevealListViewItemPresenter"), Some(Page::Presenters));
        assert_eq!(find("ScrollContentPresenter"), Some(Page::Presenters));
        assert_eq!(find("ImageCropperThumb"), Some(Page::Parts));
        assert_eq!(find("TokenizingTextBoxItem"), Some(Page::Parts));
        assert_eq!(find("FlyoutPresenter"), Some(Page::Parts));
        assert_eq!(find("SwapChainBackgroundPanel"), Some(Page::SwapChain));
        assert_eq!(find("MediaPlayerPresenter"), Some(Page::Player));
        assert_eq!(find("MenuFlyoutPresenter"), Some(Page::AppBarButtons));
        assert_eq!(find("ContentPresenter"), Some(Page::ContentHosts));
        assert_eq!(find("UserControl"), Some(Page::ContentHosts));
        assert_eq!(find("ItemsPresenter"), Some(Page::ContentHosts));
        assert_eq!(find("AppBarButton"), Some(Page::AppBarButtons));
        assert_eq!(find("AppBarToggleButton"), Some(Page::AppBarButtons));
        assert_eq!(find("AppBarElementContainer"), Some(Page::AppBarButtons));
        assert_eq!(find("AppBarSeparator"), Some(Page::AppBarButtons));
        assert_eq!(find("SplitMenuFlyoutItem"), Some(Page::AppBarButtons));
        assert_eq!(find("TickBar"), Some(Page::Thumb));
        assert_eq!(find("ItemsStackPanel"), Some(Page::ItemsControl));
        assert_eq!(find("ItemsWrapGrid"), Some(Page::ItemsControl));
        assert_eq!(find("WrapGrid"), Some(Page::ItemsControl));
        assert_eq!(find("VirtualizingStackPanel"), Some(Page::ItemsControl));
        assert_eq!(find("CarouselPanel"), Some(Page::ItemsControl));
        assert_eq!(find("ItemsRepeaterScrollHost"), Some(Page::ItemsControl));
        assert_eq!(find("InfoBarPanel"), Some(Page::AppBar));
        assert_eq!(find("HubSection"), Some(Page::Hub));
        assert_eq!(
            find("MonochromaticOverlayPresenter"),
            Some(Page::OverlayPresenter)
        );
        assert_eq!(find("SystemBackdropElement"), Some(Page::OverlayPresenter));
        assert_eq!(find("ColorPickerButton"), Some(Page::ToolkitColorPicker));
        assert_eq!(find("ColorPickerSlider"), Some(Page::ToolkitColorPicker));
        assert_eq!(find("ColorPreviewer"), Some(Page::ToolkitColorPicker));
        assert_eq!(find("EqualPanel"), Some(Page::TileLayouts));
        assert_eq!(find("VariableSizedWrapGrid"), Some(Page::TileLayouts));
        assert_eq!(find("LayoutPanel"), Some(Page::TileLayouts));
        assert_eq!(find("StackLayout"), Some(Page::TileLayouts));
        assert_eq!(find("FocusTracker"), Some(Page::DeveloperTools));
        assert_eq!(find("AlignmentGrid"), Some(Page::DeveloperTools));
        assert_eq!(find("Drawer"), Some(Page::DetailsPane));
        assert_eq!(find("Details pane"), Some(Page::DetailsPane));
        assert_eq!(find("AnimatedIcon"), Some(Page::AnimatedIcon));
        assert_eq!(find("PathIcon"), Some(Page::IconSources));
        assert_eq!(find("CopyButton"), Some(Page::Button));
        assert_eq!(find("PropertySizer"), Some(Page::Sizers));
        assert_eq!(find("HeaderedTreeView"), Some(Page::TreeView));
        assert_eq!(
            find("LayoutTransformControl"),
            Some(Page::LayoutTransformControl)
        );
        assert_eq!(find("SwitchPresenter"), Some(Page::SwitchPresenter));
        assert_eq!(find("CameraPreview"), Some(Page::CameraPreview));
        assert_eq!(find("HeaderedContentControl"), Some(Page::HeaderedControls));
        assert_eq!(find("HeaderedItemsControl"), Some(Page::HeaderedControls));
        assert_eq!(find("MetadataControl"), Some(Page::HeaderedControls));
        assert_eq!(find("ConstrainedBox"), Some(Page::HeaderedControls));
        assert_eq!(find("StaggeredPanel"), Some(Page::FlowLayouts));
        assert_eq!(find("StaggeredLayout"), Some(Page::FlowLayouts));
        assert_eq!(find("WrapLayout"), Some(Page::FlowLayouts));
        assert_eq!(find("RadialGauge"), Some(Page::RadialGauge));
        assert_eq!(find("ImageCropper"), Some(Page::ImageCropper));
        assert_eq!(find("TabbedCommandBar"), Some(Page::TabbedCommandBar));
        assert_eq!(find("RichSuggestBox"), Some(Page::RichSuggestBox));
        assert_eq!(find("Segment"), Some(Page::Segmented));
        assert_eq!(find("UniformGrid"), Some(Page::Panels));
        assert_eq!(find("DockPanel"), Some(Page::Panels));
        assert_eq!(find("GridSplitter"), Some(Page::Sizers));
        assert_eq!(find("ContentSizer"), Some(Page::Sizers));
        assert_eq!(find("TokenizingTextBox"), Some(Page::TokenizingTextBox));
        for name in [
            "SettingsCard",
            "SettingsExpander",
            "SettingCard",
            "SettingExpander",
        ] {
            assert_eq!(find(name), Some(Page::SettingsControls));
            assert_eq!(search(name), ["Settings Controls"]);
        }
    }
}
