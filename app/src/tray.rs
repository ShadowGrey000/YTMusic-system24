use std::sync::Arc;

use crate::{Command, Proxy, TITLE, UserEvent};
use tray_icon::{
    Icon, MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent,
    menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem},
};

const ITEMS: [Option<(&str, Command)>; 11] = [
    Some(("Show", Command::Show)),
    Some(("Mini player", Command::Mini)),
    Some(("Desktop widget", Command::Widget)),
    None,
    Some(("Play / pause", Command::Page("toggle"))),
    Some(("Next", Command::Page("next"))),
    Some(("Previous", Command::Page("previous"))),
    Some(("Like / unlike", Command::Page("like"))),
    None,
    Some(("Settings", Command::Settings)),
    Some(("Quit", Command::Quit)),
];

pub fn create(proxy: &Proxy) -> Result<TrayIcon, Box<dyn std::error::Error>> {
    let menu = Menu::new();
    let mut commands = Vec::new();
    for item in ITEMS {
        if let Some((text, command)) = item {
            let item = MenuItem::new(text, true, None);
            menu.append(&item)?;
            commands.push((item.id().clone(), command));
        } else {
            menu.append(&PredefinedMenuItem::separator())?;
        }
    }

    let clicks = proxy.clone();
    TrayIconEvent::set_event_handler(Some(move |event| {
        if let TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            ..
        } = event
        {
            let _ = clicks.send_event(UserEvent::Command(Command::Show));
        }
    }));
    let choices = proxy.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        if let Some((_, command)) = commands.iter().find(|(id, _)| *id == event.id) {
            let _ = choices.send_event(UserEvent::Command(*command));
        }
    })));

    Ok(TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_menu_on_left_click(false)
        .with_tooltip(TITLE)
        .with_icon(Icon::from_resource(1, Some((16, 16)))?)
        .build()?)
}
