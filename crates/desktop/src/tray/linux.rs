//! A StatusNotifierItem: KDE, Xfce, Cinnamon, MATE and LXQt show these, and so does
//! GNOME with the AppIndicator extension (Ubuntu has it from the start).

use std::sync::Arc;

use ksni::blocking::TrayMethods as _;
use ksni::menu::StandardItem;

use super::{set_visible, Actions, OPEN, QUIT};

struct Icon(Arc<Actions>);

impl ksni::Tray for Icon {
    fn id(&self) -> String {
        crate::ID.into()
    }
    fn title(&self) -> String {
        crate::TITLE.into()
    }
    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        [22, 24, 32, 48, 64]
            .into_iter()
            .map(|size| {
                let mut data = crate::icon::rgba(size);
                data.chunks_exact_mut(4).for_each(|p| p.rotate_right(1)); // RGBA to ARGB
                ksni::Icon {
                    width: size as i32,
                    height: size as i32,
                    data,
                }
            })
            .collect()
    }
    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            title: crate::TITLE.into(),
            ..Default::default()
        }
    }
    fn activate(&mut self, _x: i32, _y: i32, _token: Option<String>) {
        (self.0.open)();
    }
    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        vec![
            StandardItem {
                label: OPEN.into(),
                activate: Box::new(|me: &mut Self, _| (me.0.open)()),
                ..Default::default()
            }
            .into(),
            ksni::MenuItem::Separator,
            StandardItem {
                label: QUIT.into(),
                activate: Box::new(|me: &mut Self, _| (me.0.quit)()),
                ..Default::default()
            }
            .into(),
        ]
    }
    fn tray_available(&self) {
        set_visible(true);
    }
    fn tray_unavailable(&self, why: ksni::Error) -> bool {
        tracing::info!("no tray icon for now: {why}");
        set_visible(false);
        true
    }
}

pub fn run(actions: Actions, work: impl FnOnce() -> i32 + Send + 'static) -> i32 {
    set_visible(true);
    // at login the desktop's tray may start after this program
    let icon = Icon(Arc::new(actions)).assume_sni_available(true).spawn();
    if let Err(e) = &icon {
        tracing::warn!("no tray icon: {e}");
        set_visible(false);
    }
    let code = work();
    if let Ok(i) = icon {
        i.shutdown().wait();
    }
    code
}
