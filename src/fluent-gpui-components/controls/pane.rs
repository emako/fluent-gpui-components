use gpui::{App, Window};
use std::rc::Rc;
type Event = Rc<dyn Fn(&mut Window, &mut App)>;
#[derive(Default, Clone)]
pub(crate) struct PaneEvents {
    pub opening: Option<Event>,
    pub opened: Option<Event>,
    pub closing: Option<Event>,
    pub closed: Option<Event>,
    pub allow_close: Option<Rc<dyn Fn() -> bool>>,
}
impl PaneEvents {
    pub fn observe(&self, key: u64, open: bool, moving: bool, w: &mut Window, cx: &mut App) {
        let state = w.use_keyed_state(("pane-events", key), cx, |_, _| {
            std::cell::Cell::new((open, open))
        });
        let (requested, settled) = state
            .read(cx)
            .replace((open, if moving { state.read(cx).get().1 } else { open }));
        if requested != open
            && let Some(cb) = if open {
                self.opening.clone()
            } else {
                self.closing.clone()
            }
        {
            w.defer(cx, move |w, cx| cb(w, cx));
        }
        if !moving
            && settled != open
            && let Some(cb) = if open {
                self.opened.clone()
            } else {
                self.closed.clone()
            }
        {
            w.defer(cx, move |w, cx| cb(w, cx));
        }
    }
}
