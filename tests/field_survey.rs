//! Temporary. Where every text field of the app ends up beside an on-screen
//! keyboard, on small and normal phones.

use flectar_mail::{
    AccountMailPreferences, AccountRow, AddressBookRow, AddressBooksUi, AppWindow, BlockSender,
    CalendarConnectionRow, CalendarRow, CalendarsUi, CompanyDirectory, ComposerUi, ContactImport,
    ContactRow, DirectoryStatus, EmailReader, EmailRow, FilesUi, FolderShownRow, FolderVisibility,
    InstalledFonts, LinkWarning, MailListEntry, MailRules, MotionSettings, MovePickerUi,
    RemoteImages, RuleActionRow, RuleConditionRow, SavedSearchUi, SharedMailboxes, StoreDamage,
    SyncUi, TabsUi, Unsubscribe, WhenChoice, WhenUi,
};
use i_slint_core::InternalToken;
use i_slint_core::accessibility::{AccessibilityAction, AccessibleStringProperty};
use i_slint_core::input::FocusReason;
use i_slint_core::item_tree::{ItemRc, ParentItemTraversalMode};
use i_slint_core::items::{Clip, Flickable, ScrollBehavior, TextInput};
use i_slint_core::lengths::{LogicalEdges, LogicalLength, LogicalRect};
use i_slint_core::window::WindowInner;
use slint::platform::{
    Key, Platform, WindowAdapter, WindowEvent,
    software_renderer::{MinimalSoftwareWindow, RepaintBufferType},
};
use slint::{
    ComponentHandle, LogicalPosition, LogicalSize, ModelRc, Rgb8Pixel, SharedString, VecModel,
};
use std::{ops::ControlFlow, rc::Rc};

struct Headless(Rc<MinimalSoftwareWindow>);

impl Platform for Headless {
    fn create_window_adapter(&self) -> Result<Rc<dyn WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}

#[derive(Clone, Copy)]
struct Size {
    name: &'static str,
    width: u32,
    height: u32,
    top: f32,
    end: f32,
    keyboard: u32,
    /// Android's size of text, or a larger one from its settings.
    text: f32,
}

enum Step {
    Do(fn(&AppWindow)),
    Click(&'static str),
    /// The last one with these words.
    Last(&'static str),
}
use Step::{Click, Do, Last};

fn names(count: usize) -> impl Iterator<Item = SharedString> {
    (1..=count).map(|row| slint::format!("Row {row}"))
}

/// The one account's page in Settings, with everything a JMAP server offers.
fn account_page(app: &AppWindow) {
    app.set_connected_accounts(ModelRc::new(VecModel::from(vec![AccountRow {
        id: 1,
        email: "person@example.com".into(),
        mail_protocol: "jmap".into(),
        jmap_contacts: true,
        jmap_contacts_enabled: true,
        calendar_connections: ModelRc::new(VecModel::from(vec![CalendarConnectionRow {
            id: 1,
            kind: "jmap".into(),
            calendar_count: 3,
            enabled: true,
            ..Default::default()
        }])),
        ..Default::default()
    }])));
    settings(app, "Accounts");
    app.set_settings_open_account(1);
    let folders = app.global::<FolderVisibility>();
    folders.set_account_id(1);
    folders.set_total(20);
    folders.set_matches(20);
    folders.set_rows(ModelRc::new(VecModel::from_iter(names(20).map(|name| {
        FolderShownRow {
            name,
            syncable: true,
            ..Default::default()
        }
    }))));
    let books = app.global::<AddressBooksUi>();
    books.set_account_id(1);
    books.set_may_create(true);
    books.set_rows(ModelRc::new(VecModel::from_iter(names(20).map(|name| {
        AddressBookRow {
            name,
            ..Default::default()
        }
    }))));
    let calendars = app.global::<CalendarsUi>();
    calendars.set_account_id(1);
    calendars.set_may_create(true);
    calendars.set_rows(ModelRc::new(VecModel::from_iter(names(20).map(|name| {
        CalendarRow {
            name,
            ..Default::default()
        }
    }))));
}

fn unsubscribe(app: &AppWindow, kind: &str, stage: &str) {
    let list = app.global::<Unsubscribe>();
    list.set_kind(kind.into());
    list.set_sender("Weekly News of the Lake District".into());
    list.set_host("lists.example.com".into());
    list.set_to("unsubscribe-1234567890-abcdefghij@lists.example.com".into());
    list.set_from("person@example.com".into());
    list.set_inbox_count(12);
    list.set_error(
        "lists.example.com could not be reached. Check the connection and try again.".into(),
    );
    list.set_stage(stage.into());
}

fn mail(app: &AppWindow) {
    app.set_active_view("mail".into());
}

fn settings(app: &AppWindow, tab: &str) {
    app.invoke_open_settings();
    app.set_settings_tab(tab.into());
}

fn composer(app: &AppWindow) {
    let composer = app.global::<ComposerUi>();
    composer.set_mode("new".into());
    composer.set_openings(composer.get_openings().wrapping_add(1));
    composer.set_open(true);
}

fn reply(app: &AppWindow) {
    let composer = app.global::<ComposerUi>();
    composer.set_mode("reply".into());
    composer.set_to("Ann <ann@example.com>".into());
    composer.set_openings(composer.get_openings().wrapping_add(1));
    composer.set_open(true);
}

fn write_and_select(app: &AppWindow) {
    let press = |text: SharedString| {
        app.window()
            .dispatch_event(WindowEvent::KeyPressed { text });
    };
    let release = |text: SharedString| {
        app.window()
            .dispatch_event(WindowEvent::KeyReleased { text });
    };
    press("w".into());
    release("w".into());
    press(Key::Control.into());
    press("a".into());
    release("a".into());
    release(Key::Control.into());
}

const PAGES: &[(&str, &[Step])] = &[
    ("mail-list", &[Do(mail)]),
    ("message", &[Do(mail), Click("Sender 0, Subject")]),
    (
        "message-find",
        &[
            Do(mail),
            Click("Sender 0, Subject"),
            Do(|app| app.global::<EmailReader>().set_find_open(true)),
        ],
    ),
    (
        "labels",
        &[Do(mail), Click("Sender 0, Subject"), Click("Manage labels")],
    ),
    (
        "label-editor",
        &[
            Do(mail),
            Click("Sender 0, Subject"),
            Click("Manage labels"),
            Click("Create label…"),
        ],
    ),
    (
        "saved-search",
        &[
            Do(mail),
            Do(|app| app.global::<SavedSearchUi>().set_stage("save".into())),
        ],
    ),
    (
        "saved-search-edit",
        &[
            Do(mail),
            Do(|app| app.global::<SavedSearchUi>().set_stage("edit".into())),
        ],
    ),
    (
        "snooze",
        &[
            Do(mail),
            Do(|app| {
                let when = app.global::<WhenUi>();
                let choices: Vec<_> = ["later-today", "tomorrow", "weekend", "next-week"]
                    .iter()
                    .map(|kind| WhenChoice {
                        kind: (*kind).into(),
                        ..Default::default()
                    })
                    .collect();
                when.set_choices(ModelRc::new(VecModel::from(choices)));
                when.set_date("2026-12-25".into());
                when.set_minutes(480);
                when.set_open(true);
            }),
        ],
    ),
    (
        "move-to",
        &[
            Do(mail),
            Do(|app| app.global::<MovePickerUi>().set_open(true)),
        ],
    ),
    (
        "directory",
        &[
            Do(mail),
            Do(|app| {
                let people = app.global::<CompanyDirectory>();
                people.set_connected(true);
                people.set_status(DirectoryStatus::Ready);
                people.set_account_id(1);
            }),
        ],
    ),
    (
        "contacts",
        &[Do(|app| app.set_active_view("contacts".into()))],
    ),
    (
        "contact-new",
        &[
            Do(|app| app.set_active_view("contacts".into())),
            Click("New contact"),
        ],
    ),
    ("files", &[Do(|app| app.set_active_view("files".into()))]),
    (
        "files-setup",
        &[
            Do(|app| app.set_active_view("files".into())),
            Do(|app| app.global::<FilesUi>().set_setup_open(true)),
        ],
    ),
    (
        "files-folder",
        &[
            Do(|app| app.set_active_view("files".into())),
            Do(|app| app.global::<FilesUi>().set_dialog("folder".into())),
        ],
    ),
    (
        "files-rename",
        &[
            Do(|app| app.set_active_view("files".into())),
            Do(|app| app.global::<FilesUi>().set_dialog("rename".into())),
        ],
    ),
    (
        "files-move",
        &[
            Do(|app| app.set_active_view("files".into())),
            Do(|app| app.global::<FilesUi>().set_dialog("move".into())),
        ],
    ),
    (
        "files-share",
        &[
            Do(|app| app.set_active_view("files".into())),
            Do(|app| app.global::<FilesUi>().set_dialog("share".into())),
        ],
    ),
    (
        "files-metadata",
        &[
            Do(|app| app.set_active_view("files".into())),
            Do(|app| app.global::<FilesUi>().set_dialog("metadata".into())),
        ],
    ),
    (
        "files-filter",
        &[
            Do(|app| app.set_active_view("files".into())),
            Do(|app| app.global::<FilesUi>().set_dialog("filter".into())),
        ],
    ),
    (
        "calendar",
        &[Do(|app| app.set_active_view("calendar".into()))],
    ),
    (
        "event",
        &[
            Do(|app| app.set_active_view("calendar".into())),
            Do(|app| app.set_calendar_editor_open(true)),
        ],
    ),
    ("composer", &[Do(mail), Do(composer)]),
    (
        "composer-copies",
        &[Do(mail), Do(composer), Click("Cc"), Click("Bcc")],
    ),
    ("reply", &[Do(mail), Do(reply)]),
    (
        "composer-link",
        &[
            Do(mail),
            Do(reply),
            Do(write_and_select),
            Click("Add or edit link"),
        ],
    ),
    (
        "composer-link-more",
        &[
            Do(mail),
            Do(reply),
            Do(write_and_select),
            Click("More tools"),
            Click("Add or edit link"),
        ],
    ),
    (
        "composer-templates",
        &[
            Do(mail),
            Do(reply),
            Click("Insert"),
            Click("Email template"),
            Click("New template"),
        ],
    ),
    (
        "composer-templates-more",
        &[
            Do(mail),
            Do(reply),
            Click("More tools"),
            Click("Insert"),
            Click("Email template"),
            Click("New template"),
        ],
    ),
    (
        "composer-fonts",
        &[
            Do(|app| app.global::<InstalledFonts>().set_offered(true)),
            Do(mail),
            Do(composer),
            Click("Font"),
            Click("Installed fonts…"),
        ],
    ),
    (
        "composer-sender",
        &[
            Do(mail),
            Do(composer),
            Do(|app| {
                app.global::<AccountMailPreferences>()
                    .set_composer_sender_picker_open(true)
            }),
        ],
    ),
    (
        "composer-size",
        &[Do(mail), Do(composer), Click("Text size")],
    ),
    ("settings-general", &[Do(|app| settings(app, "General"))]),
    (
        "settings-general-1",
        &[
            Do(|app| settings(app, "General")),
            Do(|app| app.set_settings_general_tab(1)),
        ],
    ),
    (
        "settings-general-2",
        &[
            Do(|app| settings(app, "General")),
            Do(|app| app.set_settings_general_tab(2)),
        ],
    ),
    (
        "settings-general-3",
        &[
            Do(|app| settings(app, "General")),
            Do(|app| app.set_settings_general_tab(3)),
        ],
    ),
    ("settings-accounts", &[Do(|app| settings(app, "Accounts"))]),
    (
        "account-form",
        &[
            Do(|app| settings(app, "Accounts")),
            Do(|app| app.set_account_form_open(true)),
        ],
    ),
    (
        "calendar-form",
        &[
            Do(|app| settings(app, "Accounts")),
            Do(|app| app.set_caldav_account_id(1)),
        ],
    ),
    (
        "contacts-form",
        &[
            Do(|app| settings(app, "Accounts")),
            Do(|app| app.set_carddav_account_id(1)),
        ],
    ),
    (
        "sign-in-settings",
        &[
            Do(|app| settings(app, "Accounts")),
            Do(|app| app.set_oauth_setup_open(true)),
        ],
    ),
    (
        "sender-picker",
        &[
            Do(|app| settings(app, "Accounts")),
            Do(|app| {
                app.global::<AccountMailPreferences>()
                    .set_default_sender_picker_open(true)
            }),
        ],
    ),
    (
        "shared-mailbox",
        &[
            Do(|app| settings(app, "Accounts")),
            Do(|app| app.global::<SharedMailboxes>().set_account_id(1)),
        ],
    ),
    (
        "account-page",
        &[
            Do(|app| settings(app, "Accounts")),
            Do(|app| app.set_settings_open_account(1)),
        ],
    ),
    (
        "new-address-book",
        &[
            Do(|app| settings(app, "Accounts")),
            Do(|app| app.global::<AddressBooksUi>().set_step("create".into())),
        ],
    ),
    (
        "new-calendar",
        &[
            Do(|app| settings(app, "Accounts")),
            Do(|app| app.global::<CalendarsUi>().set_step("create".into())),
        ],
    ),
    ("settings-sync", &[Do(|app| settings(app, "Sync"))]),
    (
        "sync-join",
        &[
            Do(|app| settings(app, "Sync")),
            Do(|app| app.global::<SyncUi>().set_dialog("join".into())),
        ],
    ),
    (
        "sync-join-words",
        &[
            Do(|app| settings(app, "Sync")),
            Do(|app| {
                app.global::<SyncUi>().set_join_method("recovery".into());
                app.global::<SyncUi>().set_dialog("join".into());
            }),
        ],
    ),
    (
        "sync-redeem",
        &[
            Do(|app| settings(app, "Sync")),
            Do(|app| app.global::<SyncUi>().set_dialog("redeem".into())),
        ],
    ),
    ("settings-contacts", &[Do(|app| settings(app, "Contacts"))]),
    ("settings-rules", &[Do(|app| settings(app, "Rules"))]),
    (
        "rule-editor",
        &[
            Do(|app| settings(app, "Rules")),
            Do(|app| {
                let rules = app.global::<MailRules>();
                rules.set_conditions(ModelRc::new(VecModel::from(vec![
                    RuleConditionRow::default(),
                ])));
                rules.set_actions(ModelRc::new(VecModel::from(vec![RuleActionRow::default()])));
                rules.set_editing(true);
            }),
        ],
    ),
    (
        "settings-translation",
        &[Do(|app| settings(app, "Translation"))],
    ),
    ("settings-ai", &[Do(|app| settings(app, "AI"))]),
    (
        "settings-notifications",
        &[Do(|app| settings(app, "Notifications"))],
    ),
    (
        "settings-shortcuts",
        &[Do(|app| settings(app, "Shortcuts"))],
    ),
    ("settings-data", &[Do(|app| settings(app, "Data"))]),
    ("settings-network", &[Do(|app| settings(app, "Network"))]),
    ("settings-agents", &[Do(|app| settings(app, "Agents"))]),
    ("settings-services", &[Do(|app| settings(app, "Services"))]),
    (
        "welcome",
        &[Do(|app| {
            app.set_connected_accounts(ModelRc::new(VecModel::from(Vec::<AccountRow>::new())));
        })],
    ),
    (
        "welcome-form",
        &[
            Do(|app| {
                app.set_connected_accounts(ModelRc::new(VecModel::from(Vec::<AccountRow>::new())));
            }),
            Do(|app| app.set_account_form_open(true)),
        ],
    ),
    ("account-roles", &[Do(account_page), Click("Choose…")]),
    ("account-folders", &[Do(account_page), Last("Choose…")]),
    (
        "account-address-books",
        &[Do(account_page), Last("Address books")],
    ),
    ("account-calendars", &[Do(account_page), Last("Calendars")]),
    (
        "account-calendar-color",
        &[
            Do(account_page),
            Last("Calendars"),
            Do(|app| {
                let calendars = app.global::<CalendarsUi>();
                calendars
                    .set_step_name("Family and everyone who comes along to the lake house".into());
                calendars.set_step("color".into());
            }),
        ],
    ),
    (
        "account-calendar-name",
        &[
            Do(account_page),
            Last("Calendars"),
            Do(|app| app.global::<CalendarsUi>().set_step("create".into())),
        ],
    ),
    (
        "account-book-delete",
        &[
            Do(account_page),
            Last("Address books"),
            Do(|app| app.global::<AddressBooksUi>().set_step("delete".into())),
        ],
    ),
    ("account-profile", &[Do(account_page), Click("No profile")]),
    (
        "unsubscribe-mail",
        &[Do(mail), Do(|app| unsubscribe(app, "mailto", "confirm"))],
    ),
    (
        "unsubscribe-website",
        &[Do(mail), Do(|app| unsubscribe(app, "website", "confirm"))],
    ),
    (
        "unsubscribe-done",
        &[Do(mail), Do(|app| unsubscribe(app, "mailto", "done"))],
    ),
    (
        "unsubscribe-error",
        &[Do(mail), Do(|app| unsubscribe(app, "mailto", "error"))],
    ),
    (
        "link-warning",
        &[
            Do(mail),
            Do(|app| {
                let link = app.global::<LinkWarning>();
                link.set_text_site("www.example.com".into());
                link.set_link_site("www.example.com.sign-in.example.net".into());
                link.set_open(true);
            }),
        ],
    ),
    (
        "block-sender",
        &[
            Do(mail),
            Do(|app| {
                let sender = app.global::<BlockSender>();
                sender.set_name("Weekly News of the Lake District".into());
                sender.set_address("news@lists.example.com".into());
                sender.set_inbox_count(12);
                sender.set_stage("confirm".into());
            }),
        ],
    ),
    (
        "remote-images",
        &[
            Do(mail),
            Do(|app| {
                let images = app.global::<RemoteImages>();
                images.set_sender("news@lists.example.com".into());
                images.set_domain("lists.example.com".into());
                images.set_choosing(true);
            }),
        ],
    ),
    (
        "contact-import",
        &[
            Do(|app| app.set_active_view("contacts".into())),
            Do(|app| {
                let import = app.global::<ContactImport>();
                import.set_new_count(12);
                import.set_duplicate_count(3);
                import.set_unreadable_count(1);
                import.set_destination("person@example.com".into());
                import.set_stage("confirm".into());
            }),
        ],
    ),
    (
        "store-damage",
        &[
            Do(mail),
            Do(|app| {
                let store = app.global::<StoreDamage>();
                store.set_store("mail".into());
                store.set_open(true);
            }),
        ],
    ),
    (
        "tab-overview",
        &[
            Do(mail),
            Do(|app| app.global::<TabsUi>().set_overview_open(true)),
        ],
    ),
    (
        "composer-send-check",
        &[
            Do(mail),
            Do(composer),
            Do(|app| app.global::<ComposerUi>().set_send_check_open(true)),
        ],
    ),
    (
        "composer-translate",
        &[
            Do(mail),
            Do(composer),
            Do(|app| app.global::<ComposerUi>().set_translate_open(true)),
        ],
    ),
    (
        "sync-invite",
        &[
            Do(|app| settings(app, "Sync")),
            Do(|app| {
                let sync = app.global::<SyncUi>();
                sync.set_state("idle".into());
                sync.set_pairing_stage("showing".into());
                sync.set_pairing_code("1234 5678 9012".into());
                sync.set_dialog("invite".into());
            }),
        ],
    ),
    (
        "sync-recovery-words",
        &[
            Do(|app| settings(app, "Sync")),
            Do(|app| {
                let words: Vec<_> = names(24).collect();
                app.global::<SyncUi>()
                    .set_recovery_words(ModelRc::new(VecModel::from(words)));
            }),
        ],
    ),
    (
        "sync-on",
        &[
            Do(|app| settings(app, "Sync")),
            Do(|app| app.global::<SyncUi>().set_state("idle".into())),
        ],
    ),
];

struct Phone {
    app: AppWindow,
    window: Rc<MinimalSoftwareWindow>,
    size: Size,
}

impl Phone {
    fn new(window: &Rc<MinimalSoftwareWindow>, size: Size) -> Self {
        let app = AppWindow::new().unwrap();
        app.global::<MotionSettings>().set_enabled(false);
        app.window()
            .set_size(slint::PhysicalSize::new(size.width, size.height));
        app.set_startup_ready(true);
        app.set_startup_hydrated(true);
        app.set_connected_accounts(ModelRc::new(VecModel::from(vec![AccountRow {
            id: 1,
            email: "person@example.com".into(),
            ..Default::default()
        }])));
        app.set_active_view("mail".into());
        let emails: Vec<_> = (0..4)
            .map(|id| EmailRow {
                id,
                sender: format!("Sender {id}").into(),
                subject: "Subject".into(),
                ..Default::default()
            })
            .collect();
        let entries: Vec<_> = emails
            .iter()
            .map(|email| MailListEntry {
                email_index: email.id,
                email: email.clone(),
                ..Default::default()
            })
            .collect();
        app.set_mail_spans_accounts(false);
        app.set_emails(ModelRc::new(VecModel::from(emails)));
        app.set_mail_list_entries(ModelRc::new(VecModel::from(entries)));
        app.set_contacts(ModelRc::new(VecModel::from(vec![ContactRow {
            id: 1,
            name: "Ann".into(),
            ..Default::default()
        }])));
        app.show().unwrap();
        WindowInner::from_pub(app.window())
            .context()
            .set_platform_default_font_size(Some(LogicalLength::new(size.text)));
        WindowInner::from_pub(app.window())
            .set_window_item_safe_area(LogicalEdges::new(size.top, size.end, 0.0, 0.0));
        let phone = Self {
            app,
            window: window.clone(),
            size,
        };
        phone.picture();
        phone
    }

    fn picture(&self) -> Vec<Rgb8Pixel> {
        let mut pixels = vec![Rgb8Pixel::default(); (self.size.width * self.size.height) as usize];
        for _ in 0..3 {
            slint::platform::update_timers_and_animations();
            self.window.request_redraw();
            self.window.draw_if_needed(|renderer| {
                renderer.render(&mut pixels, self.size.width as usize);
            });
        }
        pixels
    }

    fn save(&self, name: &str) {
        let Ok(folder) = std::env::var("SURVEY_PICTURES") else {
            return;
        };
        let pixels = self.picture();
        let keyboard = self
            .app
            .window()
            .virtual_keyboard(InternalToken)
            .map_or(self.size.height as f32, |(origin, _)| origin.y);
        let width = self.size.width as usize;
        let bytes: Vec<u8> = pixels
            .iter()
            .enumerate()
            .flat_map(|(index, p)| {
                if (index / width) as f32 >= keyboard {
                    [p.r / 2 + 90, p.g / 2 + 20, p.b / 2 + 20]
                } else {
                    [p.r, p.g, p.b]
                }
            })
            .collect();
        image::save_buffer(
            format!("{folder}/{}-{name}.png", self.size.name),
            &bytes,
            self.size.width,
            self.size.height,
            image::ColorType::Rgb8,
        )
        .unwrap();
    }

    fn keyboard(&self, height: u32) {
        self.app.window().set_virtual_keyboard(
            LogicalPosition::new(0.0, (self.size.height - height) as f32),
            LogicalSize::new(self.size.width as f32, height as f32),
            InternalToken,
        );
        self.picture();
    }

    fn trees(&self) -> Vec<ItemRc> {
        let inner = WindowInner::from_pub(self.app.window());
        let mut trees = vec![inner.component()];
        trees.extend(
            inner
                .active_popups()
                .iter()
                .map(|popup| popup.component.clone()),
        );
        trees.into_iter().map(ItemRc::new_root).collect()
    }

    /// Presses what starts with these words: what shows, or else what has to
    /// be scrolled to.
    fn click(&self, wanted: &str, last: bool) -> bool {
        let mut names = Vec::new();
        // The last one is wanted wherever it is.
        for shown_only in [!last, false] {
            for tree in self.trees().into_iter().rev() {
                let mut latest = None;
                let found = tree.visit_descendants(|item| {
                    let label = item.accessible_string_property(AccessibleStringProperty::Label);
                    let label = label.unwrap_or_default();
                    if !label.is_empty() && (!shown_only || item.is_visible()) {
                        if shown_only {
                            names.push(label.to_string());
                        }
                        if label.starts_with(wanted) {
                            if !last {
                                return ControlFlow::Break(item.clone());
                            }
                            if item.accessible_role() == i_slint_core::items::AccessibleRole::Button
                            {
                                latest = Some(item.clone());
                            }
                        }
                    }
                    ControlFlow::Continue(())
                });
                if let Some(found) = found.or(latest) {
                    found.accessible_action(&AccessibilityAction::Default);
                    return true;
                }
            }
        }
        println!("NAMES {} {wanted:?} is not in {names:?}", self.size.name);
        false
    }

    fn fields(&self) -> Vec<ItemRc> {
        let mut fields = Vec::new();
        for tree in self.trees() {
            tree.visit_descendants(|item| {
                if let Some(input) = item.downcast::<TextInput>() {
                    let input = input.as_pin_ref();
                    if input.enabled() && !input.read_only() {
                        fields.push(item.clone());
                    }
                }
                ControlFlow::<()>::Continue(())
            });
        }
        fields
    }

    /// The part of `rect` that shows inside everything around the item, and
    /// above `end`.
    fn shown(&self, item: &ItemRc, rect: LogicalRect, end: f32) -> Option<LogicalRect> {
        let page = LogicalRect::new(Default::default(), euclid_size(self.size.width as f32, end));
        let mut shown = rect.intersection(&page);
        let mut parent = item.parent_item(ParentItemTraversalMode::StopAtPopups);
        while let (Some(around), Some(rect)) = (parent, shown) {
            let clips = around.downcast::<Flickable>().is_some()
                || around
                    .downcast::<Clip>()
                    .is_some_and(|clip| clip.as_pin_ref().clip());
            if clips {
                let geometry = around.geometry();
                let place = LogicalRect::new(around.map_to_window(geometry.origin), geometry.size);
                shown = rect.intersection(&place);
            }
            parent = around.parent_item(ParentItemTraversalMode::StopAtPopups);
        }
        shown
    }

    fn measure(&self, page: &str, index: usize, field: &ItemRc) {
        field.try_scroll_into_visible(ScrollBehavior::Instant);
        self.picture();
        let label = label_of(field);
        if !field.is_visible() {
            println!(
                "SURVEY|{}|{page}|{index}|{label}|not on the page",
                self.size.name
            );
            return;
        }
        let inner = WindowInner::from_pub(self.app.window());
        inner.set_focus_item(field, true, FocusReason::PointerClick);
        self.picture();
        self.keyboard(self.size.keyboard);
        for _ in 0..3 {
            std::thread::sleep(std::time::Duration::from_millis(60));
            self.picture();
        }
        let above = (self.size.height - self.size.keyboard) as f32;
        let focused = inner.focus_item.borrow().upgrade();
        let state = match &focused {
            Some(item) if item == field => "kept",
            Some(item) if item.downcast::<TextInput>().is_some() => "another field",
            Some(_) => "another item",
            None => "none",
        };
        let measured = focused
            .filter(|item| item.downcast::<TextInput>().is_some())
            .unwrap_or_else(|| field.clone());
        let geometry = measured.geometry();
        let origin = measured.map_to_window(geometry.origin);
        // The first line, where the cursor of an empty field is.
        let line = LogicalRect::new(
            origin,
            euclid_size(geometry.width().max(1.0), geometry.height().min(22.0)),
        );
        let shown = self
            .shown(&measured, line, above)
            .map_or(0.0, |shown| shown.height());
        let verdict = if shown + 0.6 >= line.height() {
            "ok"
        } else if shown < 1.0 {
            "HIDDEN"
        } else {
            "CUT"
        };
        println!(
            "SURVEY|{}|{page}|{index}|{label}|{verdict}|line {:.0}..{:.0}, {shown:.0} of {:.0} px show above {above}|focus {state}",
            self.size.name,
            line.min_y(),
            line.max_y(),
            line.height(),
        );
        if index == 0 || verdict != "ok" {
            self.save(&format!("{page}-{index}"));
        }
        inner.set_focus_item(&measured, false, FocusReason::Programmatic);
        self.keyboard(0);
    }
}

fn euclid_size(width: f32, height: f32) -> i_slint_core::lengths::LogicalSize {
    i_slint_core::lengths::LogicalSize::new(width, height)
}

fn label_of(field: &ItemRc) -> String {
    let mut item = Some(field.clone());
    while let Some(around) = item {
        let label = around
            .accessible_string_property(AccessibleStringProperty::Label)
            .unwrap_or_default();
        if !label.is_empty() {
            return label.to_string();
        }
        item = around.parent_item(ParentItemTraversalMode::StopAtPopups);
    }
    "without a name".into()
}

/// Whether something around the item is made not to show.
fn unseen(item: &ItemRc) -> bool {
    std::iter::successors(Some(item.clone()), |item| {
        item.parent_item(ParentItemTraversalMode::StopAtPopups)
    })
    .any(|item| {
        item.downcast::<Clip>().is_some_and(|clip| {
            let clip = clip.as_pin_ref();
            clip.is_visibility_clip() && clip.clip()
        })
    })
}

/// Says which controls a finger can't get to: scrolled to as far as anything
/// around them scrolls, less than 24 px of them show on the page.
fn reach(trees: Vec<ItemRc>, width: f32, height: f32, phone: &str, page: &str) {
    use i_slint_core::items::AccessibleRole as Role;
    let area = LogicalRect::new(
        Default::default(),
        i_slint_core::lengths::LogicalSize::new(width, height),
    );
    let mut count = 0;
    for tree in trees {
        let mut items = Vec::new();
        tree.visit_descendants(|item| {
            let wanted = matches!(
                item.accessible_role(),
                Role::Button
                    | Role::Checkbox
                    | Role::Switch
                    | Role::RadioButton
                    | Role::Combobox
                    | Role::Tab
                    | Role::TextInput
                    | Role::ListItem
                    | Role::Slider
                    | Role::Spinbox
            );
            if wanted && !unseen(item) {
                items.push(item.clone());
            }
            ControlFlow::<()>::Continue(())
        });
        for item in items {
            item.try_scroll_into_visible(ScrollBehavior::Instant);
            let geometry = item.geometry();
            let place = LogicalRect::new(item.map_to_window(geometry.origin), geometry.size);
            if place.width() < 1.0 || place.height() < 1.0 {
                continue;
            }
            count += 1;
            let mut shown = place.intersection(&area);
            let mut parent = item.parent_item(ParentItemTraversalMode::StopAtPopups);
            while let (Some(around), Some(rect)) = (parent, shown) {
                let clips = around.downcast::<Flickable>().is_some()
                    || around
                        .downcast::<Clip>()
                        .is_some_and(|clip| clip.as_pin_ref().clip());
                if clips {
                    let geometry = around.geometry();
                    let clip =
                        LogicalRect::new(around.map_to_window(geometry.origin), geometry.size);
                    shown = rect.intersection(&clip);
                }
                parent = around.parent_item(ParentItemTraversalMode::StopAtPopups);
            }
            let shown = shown.unwrap_or_default();
            let enough = |shown: f32, all: f32| shown + 0.6 >= all.min(24.0);
            if !enough(shown.width(), place.width()) || !enough(shown.height(), place.height()) {
                let mut name = String::new();
                let mut named = Some(item.clone());
                while let Some(around) = named {
                    name = around
                        .accessible_string_property(AccessibleStringProperty::Label)
                        .unwrap_or_default()
                        .to_string();
                    if !name.is_empty() {
                        break;
                    }
                    named = around.parent_item(ParentItemTraversalMode::StopAtPopups);
                }
                println!(
                    "REACH|{phone}|{page}|{name}|{:?}|x {:.0}..{:.0} y {:.0}..{:.0}|{:.0} x {:.0} show",
                    item.accessible_role(),
                    place.min_x(),
                    place.max_x(),
                    place.min_y(),
                    place.max_y(),
                    shown.width(),
                    shown.height(),
                );
            }
        }
    }
    println!("REACHED|{phone}|{page}|{count} controls");
}

fn survey(size: Size) {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Headless(window.clone()))).unwrap();
    let only = std::env::var("SURVEY_ONLY").unwrap_or_default();
    for (page, steps) in PAGES {
        if !only.is_empty() && !only.split(',').any(|wanted| wanted == *page) {
            continue;
        }
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let phone = Phone::new(&window, size);
            let opened = steps.iter().all(|step| {
                let done = match step {
                    Do(set) => {
                        set(&phone.app);
                        true
                    }
                    Click(label) => phone.click(label, false),
                    Last(label) => phone.click(label, true),
                };
                phone.picture();
                phone.picture();
                done
            });
            if !opened {
                println!("SURVEY|{}|{page}|-|-|NOT OPENED", size.name);
                phone.save(&format!("{page}-closed"));
                phone.app.hide().unwrap();
                return;
            }
            phone.save(&format!("{page}-open"));
            reach(
                phone.trees(),
                size.width as f32,
                size.height as f32 - size.end,
                size.name,
                page,
            );
            if size.text > 14.0 {
                phone.save(&format!("{page}-large-text"));
                phone.app.hide().unwrap();
                return;
            }
            let count = phone.fields().len();
            println!("SURVEY|{}|{page}|-|-|{count} fields", size.name);
            if count == 0 {
                phone.save(&format!("{page}-without"));
            }
            let mut index = 0;
            while let Some(field) = phone.fields().get(index).cloned() {
                phone.measure(page, index, &field);
                index += 1;
                if index > 60 {
                    break;
                }
            }
            phone.app.hide().unwrap();
        }));
        if ran.is_err() {
            println!("SURVEY|{}|{page}|-|-|PANIC", size.name);
        }
    }
}

#[test]
fn small_turned() {
    survey(Size {
        name: "small-turned",
        width: 640,
        height: 360,
        top: 24.0,
        end: 24.0,
        keyboard: 239,
        text: 14.0,
    });
}

#[test]
fn normal_turned() {
    survey(Size {
        name: "normal-turned",
        width: 914,
        height: 411,
        top: 24.0,
        end: 24.0,
        keyboard: 261,
        text: 14.0,
    });
}

#[test]
fn small_upright() {
    survey(Size {
        name: "small-upright",
        width: 360,
        height: 640,
        top: 24.0,
        end: 24.0,
        keyboard: 290,
        text: 14.0,
    });
}

#[test]
fn small_turned_large_text() {
    survey(Size {
        name: "small-turned-large-text",
        width: 640,
        height: 360,
        top: 24.0,
        end: 24.0,
        keyboard: 239,
        text: 18.2,
    });
}

#[test]
fn small_upright_large_text() {
    survey(Size {
        name: "small-upright-large-text",
        width: 360,
        height: 640,
        top: 24.0,
        end: 24.0,
        keyboard: 290,
        text: 18.2,
    });
}
