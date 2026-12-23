//! A company's certified logo beside its mail, when the user turned logos on.
//! Logos share the sender icons' maps, with their limits and retries, each
//! under a key that no domain can be.

use super::*;

const KEY: &str = "logo:";

/// Whose picture an avatar shows: the sender's domain, and the one whose
/// logo may show, if any.
pub(super) struct IconSender {
    domain: String,
    logo_domain: Option<String>,
}

impl From<&MailMessage> for IconSender {
    fn from(message: &MailMessage) -> Self {
        Self {
            domain: message.domain.clone(),
            logo_domain: message.logo_domain.clone(),
        }
    }
}

fn key(domain: &str) -> String {
    format!("{KEY}{domain}")
}

/// The picture for a message's avatar: its sender's logo, or else the icon of
/// its domain. A logo never shows on mail whose sender isn't verified.
pub(super) fn sender_icon<'a>(
    icons: &'a HashMap<String, FaviconImages>,
    message: &MailMessage,
) -> Option<&'a FaviconImages> {
    message
        .logo_domain
        .as_deref()
        .and_then(|domain| icons.get(&key(domain)))
        .or_else(|| icons.get(&message.domain))
}

impl InboxState {
    /// Whether pictures of this kind still show.
    pub(super) fn wants_icon(&self, key: &str) -> bool {
        if key.starts_with(KEY) {
            self.sender_logos_enabled
        } else {
            self.remote_images_enabled
        }
    }

    /// What to ask for next for a sender: the logo first, and the domain's
    /// icon only once it is known that no logo can be had.
    pub(super) fn icon_to_fetch(&self, sender: &IconSender) -> Option<String> {
        if self.sender_logos_enabled
            && let Some(domain) = &sender.logo_domain
        {
            let key = key(domain);
            if self.favicon_icons.contains_key(&key) || self.favicon_pending.contains(&key) {
                return None;
            }
            if self.may_ask(&key) {
                return Some(key);
            }
        }
        (self.remote_images_enabled && !sender.domain.is_empty() && self.may_ask(&sender.domain))
            .then(|| sender.domain.clone())
    }

    fn may_ask(&self, key: &str) -> bool {
        !self.favicon_icons.contains_key(key)
            && !self.favicon_missing.contains(key)
            && !self.favicon_pending.contains(key)
            && self
                .favicon_retry
                .get(key)
                .is_none_or(|retry| retry.retry_at <= Instant::now())
    }

    /// Forgets every sender's picture, and what is still on its way.
    pub(super) fn forget_sender_icons(&mut self) {
        self.favicon_icons.clear();
        self.favicon_pending.clear();
        self.favicon_missing.clear();
        self.favicon_retry.clear();
        self.favicon_generation = self.favicon_generation.wrapping_add(1);
    }
}

/// Gets the picture `key` stands for.
pub(super) async fn load(
    core: Option<CoreMailSource>,
    icons: Option<FaviconLoader>,
    key: &str,
    pixel_sides: (u32, u32),
) -> Result<Option<FaviconImages>, String> {
    let Some(domain) = key.strip_prefix(KEY) else {
        return match icons {
            Some(icons) => icons.load(key, pixel_sides.0, pixel_sides.1).await,
            None => Ok(None),
        };
    };
    let Some(core) = core else {
        return Ok(None);
    };
    match core.sender_logo(domain).await? {
        Some(logo) => favicon::draw_logo(logo, pixel_sides.0, pixel_sides.1)
            .await
            .map(Some),
        None => Ok(None),
    }
}

/// Shows the saved choice, also one that a restore, a reset or another device
/// changed.
pub(super) fn settings_applied(
    app: &AppWindow,
    state: &Rc<RefCell<InboxState>>,
    runtime: &tokio::runtime::Handle,
    enabled: bool,
) {
    let enabled = enabled && cfg!(feature = "remote-content");
    app.global::<RemoteImages>().set_sender_logos(enabled);
    {
        let mut state = state.borrow_mut();
        if state.sender_logos_enabled == enabled {
            return;
        }
        state.sender_logos_enabled = enabled;
        state.forget_sender_icons();
    }
    refresh_rows_only(app, state, runtime);
}

pub(super) fn install(
    app: &AppWindow,
    state: &Rc<RefCell<InboxState>>,
    runtime: &tokio::runtime::Handle,
) {
    let weak = app.as_weak();
    let state = Rc::clone(state);
    let runtime = runtime.clone();
    app.global::<RemoteImages>()
        .on_set_sender_logos(move |enabled| {
            let Some(app) = weak.upgrade() else { return };
            let core = state.borrow().core.clone();
            if let Some(core) = core
                && let Err(error) = runtime.block_on(core.set_sender_logos(enabled))
            {
                undo::tell(
                    &app,
                    UiMessage::detail("Could not save remote-image setting: {}", error),
                );
                return;
            }
            settings_applied(&app, &state, &runtime, enabled);
        });
}

#[cfg(test)]
mod tests;
