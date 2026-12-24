//! A dialog with fields or a list on a page too low for it, as beside the
//! keyboard of a phone held sideways: it scrolls with its title and its buttons,
//! so the field with the cursor shows above the keyboard and every row and button
//! can be reached.
use i_slint_core::InternalToken;
use i_slint_core::accessibility::AccessibleStringProperty;
use i_slint_core::input::FocusReason;
use i_slint_core::item_tree::{ItemRc, ParentItemTraversalMode};
use i_slint_core::items::{Flickable, ScrollBehavior, TextInput};
use i_slint_core::window::WindowInner;
use slint::platform::{
    Platform, WindowAdapter,
    software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
};
use slint::{ComponentHandle, LogicalPosition, LogicalSize, ModelRc, Rgb8Pixel, VecModel};
use std::{cell::Cell, iter, ops::ControlFlow, ops::Range, rc::Rc, time::Duration};

slint::slint! {
    #[edition = "1.19"]
    #[library_path(look) = "ui/looks/flectar"]
    import { EmailTemplates } from "../ui/components/email-templates.slint";
    import { ImageAltEditor, LayoutHtmlEditor, LinkEditor } from "../ui/components/composer-actions.slint";
    import { FolderDialog } from "../ui/dialogs/folder-dialog.slint";
    import { OAuthSetupDialog } from "../ui/dialogs/oauth-setup-dialog.slint";
    import { SavedSearchDialog } from "../ui/dialogs/saved-search-dialog.slint";
    import { WhenChoice, WhenDialog, WhenUi } from "../ui/dialogs/when-dialog.slint";
    import { AddressBookRow, AddressBooksDialog, AddressBooksUi } from "../ui/address-books.slint";
    import { CalendarRow, CalendarsDialog, CalendarsUi } from "../ui/calendars.slint";
    import { FolderShownRow, FolderVisibility, FoldersDialog } from "../ui/folder-visibility.slint";
    import { SharedMailboxDialog } from "../ui/shared-mailboxes.slint";
    export { AddressBookRow, AddressBooksUi, CalendarRow, CalendarsUi, FolderShownRow, FolderVisibility, WhenChoice, WhenUi }

    export component Forms inherits Window {
        in property <string> form;
        // The app leaves its dialogs this much at the least (ui/app.slint), so the
        // end of a page can lie under the keyboard.
        private property <length> page: max(144px, self.height - self.virtual-keyboard-size.height);

        if root.form == "folder" : FolderDialog { height: root.page; }
        if root.form == "search" : SavedSearchDialog { height: root.page; }
        if root.form == "snooze" : WhenDialog { height: root.page; compact: true; }
        if root.form == "sign-in" : OAuthSetupDialog { height: root.page; open: true; }
        if root.form == "mailbox" : SharedMailboxDialog { height: root.page; compact: true; }
        if root.form == "link" : LinkEditor { height: root.page; compact: true; open: true; }
        if root.form == "alt text" : ImageAltEditor { height: root.page; compact: true; open: true; }
        if root.form == "html" : LayoutHtmlEditor { height: root.page; compact: true; open: true; }
        if root.form == "templates" : EmailTemplates { height: root.page; compact: true; open: true; }
        if root.form == "folders" : FoldersDialog {
            width: min(480px, parent.width - 24px);
            height: min(self.content-height, root.page - 24px);
            compact: true;
            account: { id: 1 };
        }
        if root.form == "address books" : AddressBooksDialog {
            width: min(480px, parent.width - 24px);
            height: min(self.content-height, root.page - 24px);
            compact: true;
            account: { id: 1 };
        }
        if root.form == "calendars" : CalendarsDialog {
            width: min(480px, parent.width - 24px);
            height: min(self.content-height, root.page - 24px);
            compact: true;
            account: { id: 1 };
        }
    }
}

/// Every form, and its last button.
const FORMS: [(&str, &str); 9] = [
    ("folder", "Create folder"),
    ("search", "Save"),
    ("snooze", "Snooze"),
    ("sign-in", "Save settings"),
    ("mailbox", "Cancel"),
    ("link", "Apply"),
    ("alt text", "Apply"),
    ("html", "Save"),
    ("templates", "Save template"),
];

/// Every list of an account, its last row's switch, and what is below the list.
const LISTS: [(&str, &str, Option<&str>); 3] = [
    ("folders", "Show Row 20", None),
    ("address books", "Sync Row 20", Some("New address book")),
    ("calendars", "Sync Row 20", Some("New calendar")),
];

struct Headless {
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
}

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.window.clone())
    }

    fn duration_since_start(&self) -> Duration {
        self.clock.get()
    }
}

struct Phone {
    ui: Forms,
    window: Rc<MinimalSoftwareWindow>,
    clock: Rc<Cell<Duration>>,
}

impl Phone {
    fn new() -> Self {
        let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
        let clock = Rc::new(Cell::new(Duration::ZERO));
        slint::platform::set_platform(Box::new(Headless {
            window: window.clone(),
            clock: clock.clone(),
        }))
        .unwrap();
        let ui = Forms::new().unwrap();
        let when = ui.global::<WhenUi>();
        when.set_choices(ModelRc::new(VecModel::from(vec![
            WhenChoice {
                kind: "tomorrow".into(),
                when: "8:00".into(),
            };
            4
        ])));
        when.set_date("2026-12-25".into());
        when.set_minutes(480);
        let names = || (1..=20).map(|row| slint::format!("Row {row}"));
        let folders = ui.global::<FolderVisibility>();
        folders.set_account_id(1);
        folders.set_total(20);
        folders.set_matches(20);
        folders.set_rows(ModelRc::new(VecModel::from_iter(names().map(|name| {
            FolderShownRow {
                name,
                ..Default::default()
            }
        }))));
        let books = ui.global::<AddressBooksUi>();
        books.set_account_id(1);
        books.set_may_create(true);
        books.set_rows(ModelRc::new(VecModel::from_iter(names().map(|name| {
            AddressBookRow {
                name,
                ..Default::default()
            }
        }))));
        let calendars = ui.global::<CalendarsUi>();
        calendars.set_account_id(1);
        calendars.set_may_create(true);
        calendars.set_rows(ModelRc::new(VecModel::from_iter(names().map(|name| {
            CalendarRow {
                name,
                ..Default::default()
            }
        }))));
        ui.show().unwrap();
        Self { ui, window, clock }
    }

    /// Opens a form on a screen this large, with the keyboard closed.
    fn open(&self, form: &str, width: u32, height: u32) {
        self.ui
            .window()
            .set_size(slint::PhysicalSize::new(width, height));
        self.keyboard(0);
        self.ui.set_form("".into());
        self.settle();
        self.ui.set_form(form.into());
        self.settle();
        if form == "templates" {
            self.item("New template")
                .accessible_action(&i_slint_core::accessibility::AccessibilityAction::Default);
            self.settle();
        }
    }

    fn settle(&self) {
        let size = self.ui.window().size();
        let mut pixels = vec![Rgb8Pixel::default(); (size.width * size.height) as usize];
        for _ in 0..3 {
            self.clock.set(self.clock.get() + Duration::from_secs(1));
            slint::platform::update_timers_and_animations();
            self.ui.window().request_redraw();
            self.window.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, size.width as usize);
            });
        }
    }

    fn keyboard(&self, height: u32) {
        let size = self.ui.window().size();
        self.ui.window().set_virtual_keyboard(
            LogicalPosition::new(0.0, (size.height - height) as f32),
            LogicalSize::new(size.width as f32, height as f32),
            InternalToken,
        );
        self.settle();
    }

    fn items(&self, wanted: impl Fn(&ItemRc) -> bool) -> Vec<ItemRc> {
        let mut items = Vec::new();
        ItemRc::new_root(WindowInner::from_pub(self.ui.window()).component()).visit_descendants(
            |item| {
                if wanted(item) {
                    items.push(item.clone());
                }
                ControlFlow::<()>::Continue(())
            },
        );
        items
    }

    fn fields(&self) -> Vec<ItemRc> {
        self.items(|item| {
            item.downcast::<TextInput>()
                .is_some_and(|input| input.as_pin_ref().enabled())
        })
    }

    fn item(&self, label: &str) -> ItemRc {
        self.items(|item| {
            item.accessible_string_property(AccessibleStringProperty::Label)
                .is_some_and(|name| name == label)
        })
        .pop()
        .unwrap_or_else(|| panic!("no {label}"))
    }
}

/// From where to where an element is in the window.
fn place(item: &ItemRc) -> Range<f32> {
    let geometry = item.geometry();
    let start = item.map_to_window(geometry.origin).y;
    start..start + geometry.height()
}

/// What scrolls an element, from the inside out.
fn scrolled_by(item: &ItemRc) -> Vec<ItemRc> {
    iter::successors(Some(item.clone()), |item| {
        item.parent_item(ParentItemTraversalMode::StopAtPopups)
    })
    .filter(|item| item.downcast::<Flickable>().is_some())
    .collect()
}

/// An element, or a line of it where the text has several, has to be whole above
/// the keyboard and in all that scrolls it.
#[track_caller]
fn assert_shows(item: &ItemRc, line: f32, edge: f32, what: &str) {
    let at = place(item);
    let at = at.start..at.end.min(at.start + line);
    for around in scrolled_by(item) {
        let shown = place(&around);
        assert!(
            at.start >= shown.start - 0.5 && at.end <= shown.end + 0.5,
            "{what}: {at:?} is not whole in {shown:?}"
        );
    }
    assert!(at.end <= edge + 0.5, "{what}: {at:?} is under {edge}");
}

#[test]
fn the_field_being_filled_in_shows_above_a_turned_phones_keyboard() {
    let phone = Phone::new();
    // A 360 by 640 dp phone and a 411 by 914 dp one, less the bar at the top.
    for (width, height, keyboard) in [(640, 336, 239), (865, 387, 261)] {
        let edge = (height - keyboard) as f32;
        for (form, last_button) in FORMS {
            phone.open(form, width, height);
            let count = phone.fields().len();
            assert!(count > 0, "{form} has no fields");
            for index in 0..count {
                // As someone reaches it, with the keyboard still closed.
                let field = phone.fields()[index].clone();
                field.try_scroll_into_visible(ScrollBehavior::Instant);
                let inner = WindowInner::from_pub(phone.ui.window());
                inner.set_focus_item(&field, true, FocusReason::PointerClick);
                phone.settle();
                phone.keyboard(keyboard);
                let what = format!("{form}, field {index} on {width} x {height}");
                assert_shows(&field, 20.0, edge, &what);
                phone.keyboard(0);
            }
            phone.keyboard(keyboard);
            let button = phone.item(last_button);
            button.try_scroll_into_visible(ScrollBehavior::Instant);
            phone.settle();
            let what = format!("{form}, {last_button} on {width} x {height}");
            assert_shows(&button, 100.0, edge, &what);
        }
    }
}

#[test]
fn every_row_of_an_accounts_list_can_be_reached_on_a_turned_phone() {
    let phone = Phone::new();
    for (width, height) in [(640, 336), (865, 387)] {
        for (list, last_row, button) in LISTS {
            phone.open(list, width, height);
            for label in [Some(last_row), button].into_iter().flatten() {
                let item = phone.item(label);
                item.try_scroll_into_visible(ScrollBehavior::Instant);
                phone.settle();
                let what = format!("{list}, {label} on {width} x {height}");
                assert_shows(&item, 100.0, height as f32, &what);
            }
        }
    }
}

#[test]
fn the_folder_being_searched_for_shows_above_a_turned_phones_keyboard() {
    let phone = Phone::new();
    for (width, height, keyboard) in [(640, 336, 239), (865, 387, 261)] {
        phone.open("folders", width, height);
        let field = phone.fields()[0].clone();
        WindowInner::from_pub(phone.ui.window()).set_focus_item(
            &field,
            true,
            FocusReason::PointerClick,
        );
        phone.settle();
        phone.keyboard(keyboard);
        let edge = (height - keyboard) as f32;
        assert_shows(&field, 20.0, edge, &format!("{width} x {height}"));
    }
}

/// With room for all of it, a form is as it was: nothing around its fields and its
/// buttons scrolls.
#[test]
fn a_form_with_room_does_not_scroll() {
    let phone = Phone::new();
    let lists = LISTS.map(|(list, _, button)| (list, button.unwrap_or("Search folders")));
    for (form, last_button) in FORMS.into_iter().chain(lists) {
        phone.open(form, 411, 860);
        for around in scrolled_by(&phone.item(last_button)) {
            let page = around.downcast::<Flickable>().unwrap();
            let all = page.as_pin_ref().content_height().get();
            let shown = around.geometry().height();
            assert!(all <= shown + 0.5, "{form} scrolls {all} px in {shown} px");
        }
    }
}
