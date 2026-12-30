//! An icon in the menu bar, without one in the Dock.

use std::cell::OnceCell;

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{
    define_class, msg_send, sel, AnyThread as _, DefinedClass as _, MainThreadMarker,
    MainThreadOnly,
};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSBitmapImageRep, NSDeviceRGBColorSpace, NSImage,
    NSMenu, NSMenuItem, NSStatusBar, NSVariableStatusItemLength,
};
use objc2_foundation::{NSObject, NSObjectProtocol, NSSize, NSString};

use super::{set_visible, Actions, OPEN, QUIT};

struct Ivars {
    actions: OnceCell<Actions>,
}

define_class!(
    // SAFETY: NSObject has no subclassing requirements, and this doesn't implement Drop.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "StellarisOverseerMenu"]
    #[ivars = Ivars]
    struct Target;

    // SAFETY: NSObjectProtocol has no safety requirements.
    unsafe impl NSObjectProtocol for Target {}

    impl Target {
        #[unsafe(method(openOverseer:))]
        fn open_overseer(&self, _sender: Option<&AnyObject>) {
            if let Some(a) = self.ivars().actions.get() {
                (a.open)();
            }
        }
        #[unsafe(method(quitOverseer:))]
        fn quit_overseer(&self, _sender: Option<&AnyObject>) {
            if let Some(a) = self.ivars().actions.get() {
                (a.quit)();
            }
        }
    }
);

impl Target {
    fn new(mtm: MainThreadMarker, actions: Actions) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(Ivars {
            actions: OnceCell::from(actions),
        });
        // SAFETY: NSObject's init has this signature.
        unsafe { msg_send![super(this), init] }
    }
}

/// The icon at twice its size on screen, for sharp edges on every display.
fn image() -> Option<Retained<NSImage>> {
    const POINTS: usize = 18;
    const PIXELS: usize = POINTS * 2;
    let pixels = crate::icon::template(PIXELS);
    // SAFETY: no planes are passed, so the representation owns its memory: PIXELS rows of
    // PIXELS four-byte pixels, exactly what is copied into it.
    let rep = unsafe {
        let rep = NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            PIXELS as isize,
            PIXELS as isize,
            8,
            4,
            true,
            false,
            NSDeviceRGBColorSpace,
            (PIXELS * 4) as isize,
            32,
        )?;
        std::ptr::copy_nonoverlapping(pixels.as_ptr(), rep.bitmapData(), pixels.len());
        rep
    };
    let image = NSImage::initWithSize(NSImage::alloc(), NSSize::new(POINTS as f64, POINTS as f64));
    image.addRepresentation(&rep);
    image.setTemplate(true);
    Some(image)
}

pub fn run(actions: Actions, work: impl FnOnce() -> i32 + Send + 'static) -> i32 {
    let Some(mtm) = MainThreadMarker::new() else {
        return work();
    };
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);

    let target = Target::new(mtm, actions);
    let menu = NSMenu::new(mtm);
    let add = |title: &str, action| {
        // SAFETY: the target has both methods, with the one argument a menu passes.
        let item = unsafe {
            let item = NSMenuItem::initWithTitle_action_keyEquivalent(
                NSMenuItem::alloc(mtm),
                &NSString::from_str(title),
                Some(action),
                &NSString::new(),
            );
            item.setTarget(Some(&target));
            item
        };
        menu.addItem(&item);
    };
    add(OPEN, sel!(openOverseer:));
    menu.addItem(&NSMenuItem::separatorItem(mtm));
    add(QUIT, sel!(quitOverseer:));

    let item = NSStatusBar::systemStatusBar().statusItemWithLength(NSVariableStatusItemLength);
    if let Some(button) = item.button(mtm) {
        match image() {
            Some(i) => button.setImage(Some(&i)),
            None => button.setTitle(&NSString::from_str("Overseer")),
        }
        button.setToolTip(Some(&NSString::from_str(crate::TITLE)));
    }
    item.setMenu(Some(&menu));
    set_visible(true);

    // the app's own loop never returns: the process ends when the work is done
    std::thread::spawn(move || std::process::exit(work()));
    app.run();
    0
}
