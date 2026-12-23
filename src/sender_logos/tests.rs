use super::*;
use slint::platform::software_renderer::{MinimalSoftwareWindow, RepaintBufferType};

fn picture(shade: u8) -> FaviconImages {
    let image = favicon::FaviconImage {
        width: 1,
        height: 1,
        pixels: vec![shade; 4].into(),
    };
    FaviconImages {
        small: image.clone(),
        regular: image,
    }
}

fn mail(domain: &str, logo_domain: Option<&str>) -> MailMessage {
    MailMessage {
        domain: domain.into(),
        logo_domain: logo_domain.map(str::to_owned),
        ..Default::default()
    }
}

/// Someone who writes under a company's address without passing its checks
/// gets no logo, also while the company's own mail shows it.
#[test]
fn only_a_verified_message_shows_the_logo() {
    let shade = |icons: &HashMap<_, _>, message: &MailMessage| {
        sender_icon(icons, message).map(|images: &FaviconImages| images.regular.pixels[0])
    };
    let verified = mail("mail.brand.example", Some("brand.example"));
    let forged = mail("mail.brand.example", None);
    let mut icons = HashMap::from([(key("brand.example"), picture(1))]);
    assert_eq!(shade(&icons, &verified), Some(1));
    assert_eq!(shade(&icons, &forged), None);
    assert_eq!(shade(&icons, &mail("brand.example", None)), None);

    icons.insert("mail.brand.example".into(), picture(2));
    assert_eq!(shade(&icons, &verified), Some(1));
    assert_eq!(shade(&icons, &forged), Some(2));
}

struct Headless(Rc<MinimalSoftwareWindow>);

impl slint::platform::Platform for Headless {
    fn create_window_adapter(
        &self,
    ) -> Result<Rc<dyn slint::platform::WindowAdapter>, slint::PlatformError> {
        Ok(self.0.clone())
    }
}

#[test]
fn logos_and_icons_are_asked_for_by_their_own_settings() {
    let window = MinimalSoftwareWindow::new(RepaintBufferType::NewBuffer);
    slint::platform::set_platform(Box::new(Headless(window))).unwrap();
    let app = AppWindow::new().unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let dir = tempfile::tempdir().unwrap();
    let (favicons, _updates) = bounded_ui_channel();
    let (avatars, _) = bounded_ui_channel();
    let state = Rc::new(RefCell::new(InboxState::empty(
        None,
        UiSender::new(favicons, UiWake::new(app.as_weak(), |_| {})),
        None,
        UiSender::new(avatars, UiWake::new(app.as_weak(), |_| {})),
        false,
        false,
        WarmStartCacheWriter::spawn(runtime.handle(), dir.path().join("warm.json")),
    )));
    let sender = IconSender::from(&mail("mail.brand.example", Some("brand.example")));
    let person = IconSender::from(&mail("mail.brand.example", None));
    let logo = || Some(key("brand.example"));
    let icon = || Some("mail.brand.example".to_owned());
    let next = |sender| state.borrow().icon_to_fetch(sender);

    // Nothing is asked until the user turns something on.
    assert_eq!(next(&sender), None);
    state.borrow_mut().remote_images_enabled = true;
    assert_eq!(next(&sender), icon());
    state.borrow_mut().remote_images_enabled = false;

    let apply = |enabled| settings_applied(&app, &state, runtime.handle(), enabled);
    apply(true);
    let shown = app.global::<RemoteImages>().get_sender_logos();
    assert_eq!(shown, cfg!(feature = "remote-content"));
    if !cfg!(feature = "remote-content") {
        assert_eq!(next(&sender), None);
        return;
    }
    assert_eq!(next(&sender), logo());
    assert_eq!(next(&person), None);
    assert!(state.borrow().wants_icon(&key("brand.example")));
    assert!(!state.borrow().wants_icon("brand.example"));

    // The icon service is asked only about a sender without a logo.
    state.borrow_mut().remote_images_enabled = true;
    assert_eq!(next(&sender), logo());
    assert_eq!(next(&person), icon());
    state
        .borrow_mut()
        .favicon_pending
        .insert(key("brand.example"));
    assert_eq!(next(&sender), None);
    state.borrow_mut().favicon_pending.clear();
    state
        .borrow_mut()
        .favicon_missing
        .insert(key("brand.example"));
    assert_eq!(next(&sender), icon());

    // Turned off, logos go at once, and one still on its way isn't taken.
    let generation = {
        let mut state = state.borrow_mut();
        state.favicon_missing.clear();
        state.favicon_icons.insert(key("brand.example"), picture(1));
        state.favicon_generation
    };
    apply(true);
    assert_eq!(state.borrow().favicon_icons.len(), 1);
    apply(false);
    assert!(state.borrow().favicon_icons.is_empty());
    assert_ne!(state.borrow().favicon_generation, generation);
    assert!(!app.global::<RemoteImages>().get_sender_logos());
    assert_eq!(next(&sender), icon());
}
