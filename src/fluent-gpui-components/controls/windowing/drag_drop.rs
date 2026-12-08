use std::collections::HashMap;
use std::rc::Rc;

use gpui::{
    AnyElement, App, Bounds, Div, Element, ElementId, Global, GlobalElementId, InspectorElementId,
    InteractiveElement, IntoElement, LayoutId, MouseButton, MouseDownEvent, MouseMoveEvent,
    MouseUpEvent, ParentElement, Pixels, Point, Refineable, RenderOnce, SharedString, Style,
    StyleRefinement, Styled, Window, div, px,
};
use smallvec::SmallVec;

use crate::motion::anim_key;

/// OLE drop operation matching `XtkDropOperation` / `oxent::DropOperation`
/// (`vendor/fluxent/src/shell/flux_dragdrop.c:39-46`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum DropOperation {
    #[default]
    None = 0,
    Copy = 1,
    Move = 2,
    Link = 3,
}

impl DropOperation {
    pub fn as_i32(self) -> i32 {
        self as i32
    }

    pub fn from_i32(v: i32) -> Option<Self> {
        match v {
            0 => Some(Self::None),
            1 => Some(Self::Copy),
            2 => Some(Self::Move),
            3 => Some(Self::Link),
            _ => None,
        }
    }
}

type HoverCallback = Rc<dyn Fn(bool, &mut Window, &mut App)>;
type DropPayloadCallback = Rc<dyn Fn(String, &mut Window, &mut App)>;
type DragCompletedCallback = Rc<dyn Fn(DropOperation, &mut Window, &mut App)>;

#[derive(Default)]
struct TargetCallbacks {
    on_hover: Option<HoverCallback>,
    on_drop_files: Option<DropPayloadCallback>,
    on_drop_text: Option<DropPayloadCallback>,
}

#[derive(Default)]
struct SourceState {
    pressed_at: Option<Point<Pixels>>,
    dragging: bool,
    on_completed: Option<DragCompletedCallback>,
}

#[derive(Default)]
struct DragDropStore {
    targets: HashMap<u64, TargetCallbacks>,
    sources: HashMap<u64, SourceState>,
}

impl Global for DragDropStore {}

impl DragDropStore {
    fn ensure(cx: &mut App) -> &mut Self {
        if cx.try_global::<Self>().is_none() {
            cx.set_global(Self::default());
        }
        cx.global_mut::<Self>()
    }
}

#[cfg(target_os = "windows")]
mod win32_ole {
    use std::cell::RefCell;
    use std::collections::{HashMap, VecDeque};
    use std::ffi::c_void;
    use std::ptr;

    use gpui::{App, AsyncWindowContext, Bounds, Pixels, Window};

    use super::{DragDropStore, DropOperation};
    use crate::theme::win32_dwm::hwnd_of;

    const S_OK: i32 = 0;
    const E_NOINTERFACE: i32 = 0x8000_4002u32 as i32;
    const E_POINTER: i32 = 0x8000_4003u32 as i32;
    const DRAGDROP_S_DROP: i32 = 0x0004_0100;
    const DRAGDROP_S_CANCEL: i32 = 0x0004_0101;

    const DROPEFFECT_NONE: u32 = 0;
    const DROPEFFECT_COPY: u32 = 1;
    const DROPEFFECT_MOVE: u32 = 2;
    const DROPEFFECT_LINK: u32 = 4;

    const CF_UNICODETEXT: u16 = 13;
    const CF_HDROP: u16 = 15;
    const DVASPECT_CONTENT: u32 = 1;
    const TYMED_HGLOBAL: u32 = 1;

    const CLSCTX_INPROC_SERVER: u32 = 1;
    const GMEM_MOVEABLE: u32 = 0x0002;
    const GMEM_ZEROINIT: u32 = 0x0040;
    const SM_CXDRAG: i32 = 68;
    const SM_CYDRAG: i32 = 69;
    const VK_LBUTTON: i32 = 0x01;

    #[repr(C)]
    #[derive(Clone, Copy, PartialEq, Eq)]
    struct Guid {
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
    }

    const IID_IUNKNOWN: Guid = Guid {
        data1: 0x0000_0000,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_IDROP_TARGET: Guid = Guid {
        data1: 0x0000_0122,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const IID_IDATA_OBJECT: Guid = Guid {
        data1: 0x0000_010E,
        data2: 0x0000,
        data3: 0x0000,
        data4: [0xC0, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x46],
    };
    const CLSID_DRAG_DROP_HELPER: Guid = Guid {
        data1: 0x4657_278A,
        data2: 0x411B,
        data3: 0x11D2,
        data4: [0x83, 0x9A, 0x00, 0xC0, 0x4F, 0xD9, 0x18, 0xD0],
    };
    const IID_IDROP_TARGET_HELPER: Guid = Guid {
        data1: 0x4657_278B,
        data2: 0x411B,
        data3: 0x11D2,
        data4: [0x83, 0x9A, 0x00, 0xC0, 0x4F, 0xD9, 0x18, 0xD0],
    };

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct PointL {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct FormatEtc {
        cf_format: u16,
        ptd: *mut c_void,
        dw_aspect: u32,
        lindex: i32,
        tymed: u32,
    }

    #[repr(C)]
    struct StgMedium {
        tymed: u32,
        h_global: *mut c_void,
        p_unk_for_release: *mut c_void,
    }

    #[repr(C)]
    struct DropFiles {
        p_files: u32,
        pt: PointL,
        f_nc: i32,
        f_wide: i32,
    }

    #[repr(C)]
    struct IUnknownVtbl {
        query_interface:
            unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> i32,
        add_ref: unsafe extern "system" fn(*mut c_void) -> u32,
        release: unsafe extern "system" fn(*mut c_void) -> u32,
    }

    #[repr(C)]
    struct IDataObjectVtbl {
        base: IUnknownVtbl,
        get_data: unsafe extern "system" fn(*mut c_void, *const FormatEtc, *mut StgMedium) -> i32,
        get_data_here:
            unsafe extern "system" fn(*mut c_void, *const FormatEtc, *mut StgMedium) -> i32,
        query_get_data: unsafe extern "system" fn(*mut c_void, *const FormatEtc) -> i32,
        get_canonical_format_etc:
            unsafe extern "system" fn(*mut c_void, *const FormatEtc, *mut FormatEtc) -> i32,
        set_data:
            unsafe extern "system" fn(*mut c_void, *const FormatEtc, *const StgMedium, i32) -> i32,
    }

    #[repr(C)]
    struct IDropTargetHelperVtbl {
        base: IUnknownVtbl,
        drag_enter:
            unsafe extern "system" fn(*mut c_void, isize, *mut c_void, *const PointL, u32) -> i32,
        drag_over: unsafe extern "system" fn(*mut c_void, *const PointL, u32) -> i32,
        drag_leave: unsafe extern "system" fn(*mut c_void) -> i32,
        drop: unsafe extern "system" fn(*mut c_void, *mut c_void, *const PointL, u32) -> i32,
        show: unsafe extern "system" fn(*mut c_void, i32) -> i32,
    }

    #[repr(C)]
    struct IDropTargetVtbl {
        query_interface:
            unsafe extern "system" fn(*mut ComDropTarget, *const Guid, *mut *mut c_void) -> i32,
        add_ref: unsafe extern "system" fn(*mut ComDropTarget) -> u32,
        release: unsafe extern "system" fn(*mut ComDropTarget) -> u32,
        drag_enter: unsafe extern "system" fn(
            *mut ComDropTarget,
            *mut c_void,
            u32,
            PointL,
            *mut u32,
        ) -> i32,
        drag_over: unsafe extern "system" fn(*mut ComDropTarget, u32, PointL, *mut u32) -> i32,
        drag_leave: unsafe extern "system" fn(*mut ComDropTarget) -> i32,
        drop: unsafe extern "system" fn(
            *mut ComDropTarget,
            *mut c_void,
            u32,
            PointL,
            *mut u32,
        ) -> i32,
    }

    #[repr(C)]
    struct ComDropTarget {
        vtbl: *const IDropTargetVtbl,
        refs: u32,
        hwnd: isize,
        helper: *mut c_void,
        data_obj: *mut c_void,
        hover_key: Option<u64>,
    }

    static DROP_TARGET_VTBL: IDropTargetVtbl = IDropTargetVtbl {
        query_interface: target_query_interface,
        add_ref: target_add_ref,
        release: target_release,
        drag_enter: target_drag_enter,
        drag_over: target_drag_over,
        drag_leave: target_drag_leave,
        drop: target_drop,
    };

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoCreateInstance(
            rclsid: *const Guid,
            p_unk_outer: *mut c_void,
            dw_cls_context: u32,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> i32;
        fn RegisterDragDrop(hwnd: isize, p_drop_target: *mut c_void) -> i32;
        fn RevokeDragDrop(hwnd: isize) -> i32;
        fn ReleaseStgMedium(p_medium: *mut StgMedium);
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHCreateDataObject(
            pidl_folder: *const c_void,
            cidl: u32,
            apidl: *const *const c_void,
            pdt_inner: *mut c_void,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> i32;
        fn SHDoDragDrop(
            hwnd: isize,
            pdata: *mut c_void,
            pdsrc: *mut c_void,
            dw_effect: u32,
            pdw_effect: *mut u32,
        ) -> i32;
        fn DragQueryFileW(h_drop: *mut c_void, i_file: u32, lpsz_file: *mut u16, cch: u32) -> u32;
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn ScreenToClient(hwnd: isize, lp_point: *mut PointL) -> i32;
        fn ReleaseCapture() -> i32;
        fn GetSystemMetrics(n_index: i32) -> i32;
        fn GetKeyState(n_virt_key: i32) -> i16;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GlobalAlloc(u_flags: u32, dw_bytes: usize) -> *mut c_void;
        fn GlobalFree(h_mem: *mut c_void) -> *mut c_void;
        fn GlobalLock(h_mem: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(h_mem: *mut c_void) -> i32;
        fn GlobalSize(h_mem: *mut c_void) -> usize;
    }

    #[derive(Clone, Copy)]
    struct TargetRect {
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        op: DropOperation,
    }

    enum OleDropEvent {
        Hover(u64, bool),
        DropFiles(u64, String),
        DropText(u64, String),
    }

    struct WindowOleState {
        scale_factor: f32,
        targets: HashMap<u64, TargetRect>,
        events: VecDeque<OleDropEvent>,
        async_window: Option<AsyncWindowContext>,
        wake_scheduled: bool,
        installed: bool,
    }

    impl WindowOleState {
        fn new() -> Self {
            Self {
                scale_factor: 1.0,
                targets: HashMap::new(),
                events: VecDeque::new(),
                async_window: None,
                wake_scheduled: false,
                installed: false,
            }
        }
    }

    thread_local! {
        static OLE_WINDOWS: RefCell<HashMap<isize, WindowOleState>> = RefCell::new(HashMap::new());
    }

    fn effect_for_op(op: DropOperation) -> u32 {
        match op {
            DropOperation::None => DROPEFFECT_NONE,
            DropOperation::Copy => DROPEFFECT_COPY,
            DropOperation::Move => DROPEFFECT_MOVE,
            DropOperation::Link => DROPEFFECT_LINK,
        }
    }

    fn op_for_effect(effect: u32) -> DropOperation {
        if (effect & DROPEFFECT_MOVE) != 0 {
            DropOperation::Move
        } else if (effect & DROPEFFECT_COPY) != 0 {
            DropOperation::Copy
        } else if (effect & DROPEFFECT_LINK) != 0 {
            DropOperation::Link
        } else {
            DropOperation::None
        }
    }

    fn format_of(cf: u16) -> FormatEtc {
        FormatEtc {
            cf_format: cf,
            ptd: ptr::null_mut(),
            dw_aspect: DVASPECT_CONTENT,
            lindex: -1,
            tymed: TYMED_HGLOBAL,
        }
    }

    unsafe fn unk_add_ref(obj: *mut c_void) {
        if !obj.is_null() {
            unsafe {
                let vtbl = *(obj as *const *const IUnknownVtbl);
                ((*vtbl).add_ref)(obj);
            }
        }
    }

    unsafe fn unk_release(obj: *mut c_void) {
        if !obj.is_null() {
            unsafe {
                let vtbl = *(obj as *const *const IUnknownVtbl);
                ((*vtbl).release)(obj);
            }
        }
    }

    unsafe fn data_supports_files_or_text(data: *mut c_void) -> bool {
        if data.is_null() {
            return false;
        }
        unsafe {
            let vtbl = *(data as *const *const IDataObjectVtbl);
            let fmt_files = format_of(CF_HDROP);
            if ((*vtbl).query_get_data)(data, &fmt_files) >= 0 {
                return true;
            }
            let fmt_text = format_of(CF_UNICODETEXT);
            ((*vtbl).query_get_data)(data, &fmt_text) >= 0
        }
    }

    unsafe fn data_extract_files(data: *mut c_void) -> Option<String> {
        if data.is_null() {
            return None;
        }
        unsafe {
            let vtbl = *(data as *const *const IDataObjectVtbl);
            let fmt = format_of(CF_HDROP);
            let mut sm = StgMedium {
                tymed: 0,
                h_global: ptr::null_mut(),
                p_unk_for_release: ptr::null_mut(),
            };
            if ((*vtbl).get_data)(data, &fmt, &mut sm) < 0 {
                return None;
            }
            let result = if sm.tymed == TYMED_HGLOBAL && !sm.h_global.is_null() {
                let count = DragQueryFileW(sm.h_global, u32::MAX, ptr::null_mut(), 0);
                let mut lines = Vec::with_capacity(count as usize);
                for i in 0..count {
                    let len = DragQueryFileW(sm.h_global, i, ptr::null_mut(), 0);
                    if len > 0 {
                        let mut buf = vec![0u16; (len + 1) as usize];
                        let copied = DragQueryFileW(sm.h_global, i, buf.as_mut_ptr(), len + 1);
                        lines.push(String::from_utf16_lossy(&buf[..copied as usize]));
                    }
                }
                if lines.is_empty() {
                    None
                } else {
                    Some(lines.join("\n"))
                }
            } else {
                None
            };
            ReleaseStgMedium(&mut sm);
            result
        }
    }

    unsafe fn data_extract_text(data: *mut c_void) -> Option<String> {
        if data.is_null() {
            return None;
        }
        unsafe {
            let vtbl = *(data as *const *const IDataObjectVtbl);
            let fmt = format_of(CF_UNICODETEXT);
            let mut sm = StgMedium {
                tymed: 0,
                h_global: ptr::null_mut(),
                p_unk_for_release: ptr::null_mut(),
            };
            if ((*vtbl).get_data)(data, &fmt, &mut sm) < 0 {
                return None;
            }
            let result = if sm.tymed == TYMED_HGLOBAL && !sm.h_global.is_null() {
                let ptr = GlobalLock(sm.h_global) as *const u16;
                if !ptr.is_null() {
                    let cap = GlobalSize(sm.h_global) / std::mem::size_of::<u16>();
                    let slice = std::slice::from_raw_parts(ptr, cap);
                    let len = slice.iter().position(|&c| c == 0).unwrap_or(cap);
                    let s = String::from_utf16_lossy(&slice[..len]);
                    GlobalUnlock(sm.h_global);
                    Some(s)
                } else {
                    None
                }
            } else {
                None
            };
            ReleaseStgMedium(&mut sm);
            result
        }
    }

    unsafe fn data_put_hglobal(data: *mut c_void, cf: u16, h: *mut c_void) -> bool {
        unsafe {
            if data.is_null() || h.is_null() {
                if !h.is_null() {
                    GlobalFree(h);
                }
                return false;
            }
            let vtbl = *(data as *const *const IDataObjectVtbl);
            let fmt = format_of(cf);
            let sm = StgMedium {
                tymed: TYMED_HGLOBAL,
                h_global: h,
                p_unk_for_release: ptr::null_mut(),
            };
            if ((*vtbl).set_data)(data, &fmt, &sm, 1) >= 0 {
                true
            } else {
                GlobalFree(h);
                false
            }
        }
    }

    unsafe fn data_set_text(data: *mut c_void, text: &str) -> bool {
        unsafe {
            let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
            let bytes = wide.len() * std::mem::size_of::<u16>();
            let h = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, bytes);
            if h.is_null() {
                return false;
            }
            let p = GlobalLock(h) as *mut u16;
            if p.is_null() {
                GlobalFree(h);
                return false;
            }
            ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
            GlobalUnlock(h);
            data_put_hglobal(data, CF_UNICODETEXT, h)
        }
    }

    unsafe fn data_set_files(data: *mut c_void, paths: &str) -> bool {
        if paths.is_empty() {
            return false;
        }
        unsafe {
            let mut wide: Vec<u16> = Vec::new();
            for ch in paths.encode_utf16() {
                if ch == b'\n' as u16 {
                    wide.push(0);
                } else {
                    wide.push(ch);
                }
            }
            wide.push(0);
            wide.push(0);

            let header_size = std::mem::size_of::<DropFiles>();
            let total_bytes = header_size + wide.len() * std::mem::size_of::<u16>();
            let h = GlobalAlloc(GMEM_MOVEABLE | GMEM_ZEROINIT, total_bytes);
            if h.is_null() {
                return false;
            }
            let p = GlobalLock(h) as *mut u8;
            if p.is_null() {
                GlobalFree(h);
                return false;
            }
            *(p as *mut DropFiles) = DropFiles {
                p_files: header_size as u32,
                pt: PointL { x: 0, y: 0 },
                f_nc: 0,
                f_wide: 1,
            };
            ptr::copy_nonoverlapping(wide.as_ptr(), p.add(header_size) as *mut u16, wide.len());
            GlobalUnlock(h);
            data_put_hglobal(data, CF_HDROP, h)
        }
    }

    fn push_event_and_wake(hwnd: isize, ev: OleDropEvent) {
        let to_spawn = OLE_WINDOWS.with(|map| {
            let mut map = map.borrow_mut();
            let Some(st) = map.get_mut(&hwnd) else {
                return None;
            };
            st.events.push_back(ev);
            if st.wake_scheduled {
                return None;
            }
            st.wake_scheduled = true;
            st.async_window.clone()
        });

        if let Some(async_win) = to_spawn {
            let exec = async_win.foreground_executor().clone();
            let mut aw = async_win;
            exec.spawn(async move {
                let _ = aw.update(|window, cx| {
                    drain_events(hwnd, window, cx);
                });
            })
            .detach();
        }
    }

    fn drain_events(hwnd: isize, window: &mut Window, cx: &mut App) {
        let events: Vec<OleDropEvent> = OLE_WINDOWS.with(|map| {
            let mut map = map.borrow_mut();
            let Some(st) = map.get_mut(&hwnd) else {
                return Vec::new();
            };
            st.wake_scheduled = false;
            st.events.drain(..).collect()
        });
        if events.is_empty() {
            return;
        }
        for ev in events {
            match ev {
                OleDropEvent::Hover(key, hovering) => {
                    let cb = cx
                        .try_global::<DragDropStore>()
                        .and_then(|s| s.targets.get(&key))
                        .and_then(|t| t.on_hover.clone());
                    if let Some(cb) = cb {
                        cb(hovering, window, cx);
                    }
                }
                OleDropEvent::DropFiles(key, files) => {
                    let cb = cx
                        .try_global::<DragDropStore>()
                        .and_then(|s| s.targets.get(&key))
                        .and_then(|t| t.on_drop_files.clone());
                    if let Some(cb) = cb {
                        cb(files, window, cx);
                    }
                }
                OleDropEvent::DropText(key, text) => {
                    let cb = cx
                        .try_global::<DragDropStore>()
                        .and_then(|s| s.targets.get(&key))
                        .and_then(|t| t.on_drop_text.clone());
                    if let Some(cb) = cb {
                        cb(text, window, cx);
                    }
                }
            }
        }
        window.refresh();
    }

    fn hit_test_target(hwnd: isize, screen_pt: PointL) -> Option<(u64, DropOperation)> {
        let mut client = screen_pt;
        unsafe {
            ScreenToClient(hwnd, &mut client);
        }
        OLE_WINDOWS.with(|map| {
            let map = map.borrow();
            let st = map.get(&hwnd)?;
            let scale = st.scale_factor.max(0.1);
            let x = client.x as f32 / scale;
            let y = client.y as f32 / scale;
            for (&key, rect) in &st.targets {
                if rect.op != DropOperation::None
                    && x >= rect.x0
                    && x < rect.x1
                    && y >= rect.y0
                    && y < rect.y1
                {
                    return Some((key, rect.op));
                }
            }
            None
        })
    }

    unsafe fn set_hover(this: &mut ComDropTarget, next: Option<u64>) {
        if this.hover_key == next {
            return;
        }
        let prev = this.hover_key;
        this.hover_key = next;
        if let Some(k) = prev {
            push_event_and_wake(this.hwnd, OleDropEvent::Hover(k, false));
        }
        if let Some(k) = next {
            push_event_and_wake(this.hwnd, OleDropEvent::Hover(k, true));
        }
    }

    unsafe fn track(this: &mut ComDropTarget, pt: PointL, effect: *mut u32) -> Option<u64> {
        if effect.is_null() {
            return None;
        }
        unsafe {
            if this.data_obj.is_null() || !data_supports_files_or_text(this.data_obj) {
                *effect = DROPEFFECT_NONE;
                set_hover(this, None);
                return None;
            }
            let hit = hit_test_target(this.hwnd, pt);
            let (target_key, want) = match hit {
                Some((k, op)) => (Some(k), effect_for_op(op)),
                None => (None, DROPEFFECT_NONE),
            };
            let allowed = *effect;
            *effect = if (allowed & want) != 0 {
                want
            } else {
                DROPEFFECT_NONE
            };
            let accepted = if *effect != DROPEFFECT_NONE {
                target_key
            } else {
                None
            };
            set_hover(this, accepted);
            accepted
        }
    }

    unsafe fn end_session(this: &mut ComDropTarget) {
        unsafe {
            set_hover(this, None);
            if !this.data_obj.is_null() {
                unk_release(this.data_obj);
                this.data_obj = ptr::null_mut();
            }
        }
    }

    unsafe extern "system" fn target_query_interface(
        this: *mut ComDropTarget,
        riid: *const Guid,
        out: *mut *mut c_void,
    ) -> i32 {
        unsafe {
            if out.is_null() {
                return E_POINTER;
            }
            *out = ptr::null_mut();
            if riid.is_null() {
                return E_NOINTERFACE;
            }
            let id = *riid;
            if id == IID_IUNKNOWN || id == IID_IDROP_TARGET {
                *out = this as *mut c_void;
                target_add_ref(this);
                S_OK
            } else {
                E_NOINTERFACE
            }
        }
    }

    unsafe extern "system" fn target_add_ref(this: *mut ComDropTarget) -> u32 {
        unsafe {
            let obj = &mut *this;
            obj.refs += 1;
            obj.refs
        }
    }

    unsafe extern "system" fn target_release(this: *mut ComDropTarget) -> u32 {
        unsafe {
            let obj = &mut *this;
            obj.refs -= 1;
            let left = obj.refs;
            if left == 0 {
                if !obj.data_obj.is_null() {
                    unk_release(obj.data_obj);
                }
                if !obj.helper.is_null() {
                    unk_release(obj.helper);
                }
                drop(Box::from_raw(this));
            }
            left
        }
    }

    unsafe extern "system" fn target_drag_enter(
        this: *mut ComDropTarget,
        data_obj: *mut c_void,
        _key_state: u32,
        pt: PointL,
        effect: *mut u32,
    ) -> i32 {
        unsafe {
            let obj = &mut *this;
            if !obj.data_obj.is_null() {
                unk_release(obj.data_obj);
                obj.data_obj = ptr::null_mut();
            }
            if !data_obj.is_null() {
                unk_add_ref(data_obj);
                obj.data_obj = data_obj;
            }
            let _ = track(obj, pt, effect);
            if !obj.helper.is_null() && !effect.is_null() {
                let vtbl = *(obj.helper as *const *const IDropTargetHelperVtbl);
                ((*vtbl).drag_enter)(obj.helper, obj.hwnd, data_obj, &pt, *effect);
            }
            S_OK
        }
    }

    unsafe extern "system" fn target_drag_over(
        this: *mut ComDropTarget,
        _key_state: u32,
        pt: PointL,
        effect: *mut u32,
    ) -> i32 {
        unsafe {
            let obj = &mut *this;
            let _ = track(obj, pt, effect);
            if !obj.helper.is_null() && !effect.is_null() {
                let vtbl = *(obj.helper as *const *const IDropTargetHelperVtbl);
                ((*vtbl).drag_over)(obj.helper, &pt, *effect);
            }
            S_OK
        }
    }

    unsafe extern "system" fn target_drag_leave(this: *mut ComDropTarget) -> i32 {
        unsafe {
            let obj = &mut *this;
            if !obj.helper.is_null() {
                let vtbl = *(obj.helper as *const *const IDropTargetHelperVtbl);
                ((*vtbl).drag_leave)(obj.helper);
            }
            end_session(obj);
            S_OK
        }
    }

    unsafe extern "system" fn target_drop(
        this: *mut ComDropTarget,
        data_obj: *mut c_void,
        _key_state: u32,
        pt: PointL,
        effect: *mut u32,
    ) -> i32 {
        unsafe {
            let obj = &mut *this;
            if let Some(target_key) = track(obj, pt, effect) {
                let delivered = if let Some(files) = data_extract_files(obj.data_obj) {
                    push_event_and_wake(obj.hwnd, OleDropEvent::DropFiles(target_key, files));
                    true
                } else if let Some(text) = data_extract_text(obj.data_obj) {
                    push_event_and_wake(obj.hwnd, OleDropEvent::DropText(target_key, text));
                    true
                } else {
                    false
                };
                if !delivered && !effect.is_null() {
                    *effect = DROPEFFECT_NONE;
                }
            }
            if !obj.helper.is_null() && !effect.is_null() {
                let vtbl = *(obj.helper as *const *const IDropTargetHelperVtbl);
                ((*vtbl).drop)(obj.helper, data_obj, &pt, *effect);
            }
            end_session(obj);
            S_OK
        }
    }

    pub fn ensure_window_installed(window: &Window, cx: &App) -> Option<isize> {
        let hwnd = hwnd_of(window)?;
        let scale = window.scale_factor();
        let async_win = window.to_async(cx);
        let need_install = OLE_WINDOWS.with(|map| {
            let mut map = map.borrow_mut();
            let entry = map.entry(hwnd).or_insert_with(WindowOleState::new);
            entry.scale_factor = scale;
            entry.async_window = Some(async_win);
            if entry.installed {
                false
            } else {
                entry.installed = true;
                true
            }
        });

        if need_install {
            unsafe {
                let mut helper: *mut c_void = ptr::null_mut();
                if CoCreateInstance(
                    &CLSID_DRAG_DROP_HELPER,
                    ptr::null_mut(),
                    CLSCTX_INPROC_SERVER,
                    &IID_IDROP_TARGET_HELPER,
                    &mut helper,
                ) < 0
                {
                    helper = ptr::null_mut();
                }
                let target = Box::into_raw(Box::new(ComDropTarget {
                    vtbl: &DROP_TARGET_VTBL,
                    refs: 1,
                    hwnd,
                    helper,
                    data_obj: ptr::null_mut(),
                    hover_key: None,
                }));
                let _ = RevokeDragDrop(hwnd);
                let hr = RegisterDragDrop(hwnd, target as *mut c_void);
                // Release our initial reference; OLE now holds its own ref if registration succeeded.
                target_release(target);
                if hr < 0 {
                    OLE_WINDOWS.with(|map| {
                        if let Some(st) = map.borrow_mut().get_mut(&hwnd) {
                            st.installed = false;
                        }
                    });
                }
            }
        }
        Some(hwnd)
    }

    pub fn register_target_bounds(
        hwnd: isize,
        key: u64,
        bounds: Bounds<Pixels>,
        op: DropOperation,
        scale_factor: f32,
    ) {
        OLE_WINDOWS.with(|map| {
            let mut map = map.borrow_mut();
            let entry = map.entry(hwnd).or_insert_with(WindowOleState::new);
            entry.scale_factor = scale_factor;
            let x0 = f32::from(bounds.origin.x);
            let y0 = f32::from(bounds.origin.y);
            entry.targets.insert(
                key,
                TargetRect {
                    x0,
                    y0,
                    x1: x0 + f32::from(bounds.size.width),
                    y1: y0 + f32::from(bounds.size.height),
                    op,
                },
            );
        });
    }

    pub fn unregister_target(hwnd: isize, key: u64) {
        OLE_WINDOWS.with(|map| {
            if let Some(st) = map.borrow_mut().get_mut(&hwnd) {
                st.targets.remove(&key);
            }
        });
    }

    pub fn drag_threshold_logical(scale_factor: f32) -> (f32, f32) {
        let scale = scale_factor.max(1.0);
        unsafe {
            let cx = GetSystemMetrics(SM_CXDRAG).max(4) as f32 / scale;
            let cy = GetSystemMetrics(SM_CYDRAG).max(4) as f32 / scale;
            (cx, cy)
        }
    }

    pub fn start_ole_drag(
        hwnd: isize,
        drag_text: Option<&str>,
        drag_files: Option<&str>,
    ) -> Option<DropOperation> {
        unsafe {
            if GetKeyState(VK_LBUTTON) >= 0 {
                return None;
            }
            let mut data_obj: *mut c_void = ptr::null_mut();
            if SHCreateDataObject(
                ptr::null(),
                0,
                ptr::null(),
                ptr::null_mut(),
                &IID_IDATA_OBJECT,
                &mut data_obj,
            ) < 0
                || data_obj.is_null()
            {
                return None;
            }
            let mut ok = true;
            if let Some(files) = drag_files.filter(|s| !s.is_empty()) {
                ok &= data_set_files(data_obj, files);
            }
            if let Some(text) = drag_text.filter(|s| !s.is_empty()) {
                ok &= data_set_text(data_obj, text);
            }
            if !ok {
                unk_release(data_obj);
                return None;
            }

            ReleaseCapture();
            let mut effect: u32 = DROPEFFECT_NONE;
            let hr = SHDoDragDrop(
                hwnd,
                data_obj,
                ptr::null_mut(),
                DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK,
                &mut effect,
            );
            unk_release(data_obj);

            if hr == DRAGDROP_S_DROP {
                Some(op_for_effect(effect))
            } else if hr == DRAGDROP_S_CANCEL {
                Some(DropOperation::None)
            } else {
                None
            }
        }
    }
}

/// Element state guard that automatically unregisters an OLE drop target as soon as the
/// `DragDrop` element is unmounted (e.g., when navigating to another page).
struct DropTargetGuard {
    #[cfg(target_os = "windows")]
    hwnd: isize,
    #[cfg(target_os = "windows")]
    key: u64,
}

impl Drop for DropTargetGuard {
    fn drop(&mut self) {
        #[cfg(target_os = "windows")]
        win32_ole::unregister_target(self.hwnd, self.key);
    }
}

struct DropTargetTracker {
    key: u64,
    op: DropOperation,
    #[cfg(target_os = "windows")]
    hwnd: isize,
}

impl IntoElement for DropTargetTracker {
    type Element = Self;
    fn into_element(self) -> Self::Element {
        self
    }
}

impl Element for DropTargetTracker {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        Some(ElementId::Integer(self.key))
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.position = gpui::Position::Absolute;
        style.inset = gpui::Edges::all(px(0.0).into());
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        if let Some(global_id) = id {
            #[cfg(target_os = "windows")]
            {
                let hwnd = self.hwnd;
                let key = self.key;
                let op = self.op;
                let scale = window.scale_factor();
                window.with_element_state(global_id, |prev: Option<DropTargetGuard>, _| {
                    let guard = prev.unwrap_or(DropTargetGuard { hwnd, key });
                    win32_ole::register_target_bounds(hwnd, key, bounds, op, scale);
                    ((), guard)
                });
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = (global_id, bounds, self.key, self.op);
            }
        }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&InspectorElementId>,
        _bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _prepaint: &mut Self::PrepaintState,
        _window: &mut Window,
        _cx: &mut App,
    ) {
    }
}

/// WinUI 3 / Windows OLE Drag and Drop container ported 1-to-1 from `vendor/fluxent`
/// (`src/shell/flux_dragdrop.c`, `src/shell/flux_data.c`, and `xtk_dragdrop`).
///
/// Can act as a **drop target** (accepting `CF_HDROP` files and `CF_UNICODETEXT` text with the
/// native Windows `IDropTargetHelper` drag image), a **drag source** (offering files and/or text
/// to Explorer, other apps, or in-app drop targets via `SHDoDragDrop`), or both.
#[derive(IntoElement)]
pub struct DragDrop {
    id: ElementId,
    style: StyleRefinement,
    children: SmallVec<[AnyElement; 4]>,
    drop_op: DropOperation,
    on_drag_hover: Option<HoverCallback>,
    on_drop_files: Option<DropPayloadCallback>,
    on_drop_text: Option<DropPayloadCallback>,
    drag_text: Option<SharedString>,
    drag_files: Option<SharedString>,
    on_drag_completed: Option<DragCompletedCallback>,
}

impl DragDrop {
    pub fn new(id: impl Into<ElementId>) -> Self {
        Self {
            id: id.into(),
            style: StyleRefinement::default(),
            children: SmallVec::new(),
            drop_op: DropOperation::None,
            on_drag_hover: None,
            on_drop_files: None,
            on_drop_text: None,
            drag_text: None,
            drag_files: None,
            on_drag_completed: None,
        }
    }

    /// Enable this container as an OLE drop target accepting `op` (`Copy`, `Move`, `Link`).
    pub fn drop_op(mut self, op: DropOperation) -> Self {
        self.drop_op = op;
        self
    }

    /// Fires with `true` when a supported drag enters this drop target and `false` on leave/drop.
    pub fn on_drag_hover(mut self, f: impl Fn(bool, &mut Window, &mut App) + 'static) -> Self {
        self.on_drag_hover = Some(Rc::new(f));
        self
    }

    /// Fires with newline-separated file paths when files (`CF_HDROP`) are dropped.
    pub fn on_drop_files(mut self, f: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.on_drop_files = Some(Rc::new(f));
        self
    }

    /// Fires with UTF-8 text when text (`CF_UNICODETEXT`) is dropped.
    pub fn on_drop_text(mut self, f: impl Fn(String, &mut Window, &mut App) + 'static) -> Self {
        self.on_drop_text = Some(Rc::new(f));
        self
    }

    /// Offer UTF-8 text when the user drags from this container.
    pub fn drag_text(mut self, text: impl Into<SharedString>) -> Self {
        let s: SharedString = text.into();
        self.drag_text = if s.is_empty() { None } else { Some(s) };
        self
    }

    /// Offer newline-separated file paths (`CF_HDROP`) when the user drags from this container.
    pub fn drag_files(mut self, paths: impl Into<SharedString>) -> Self {
        let s: SharedString = paths.into();
        self.drag_files = if s.is_empty() { None } else { Some(s) };
        self
    }

    /// Fires when an OLE drag started from this container finishes (dropped or cancelled).
    pub fn on_drag_completed(
        mut self,
        f: impl Fn(DropOperation, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_drag_completed = Some(Rc::new(f));
        self
    }
}

impl ParentElement for DragDrop {
    fn extend(&mut self, elements: impl IntoIterator<Item = AnyElement>) {
        self.children.extend(elements);
    }
}

impl Styled for DragDrop {
    fn style(&mut self) -> &mut StyleRefinement {
        &mut self.style
    }
}

impl RenderOnce for DragDrop {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let key = anim_key(&self.id);
        let is_target = self.drop_op != DropOperation::None;
        let is_source = self.drag_text.is_some() || self.drag_files.is_some();

        #[cfg(target_os = "windows")]
        let hwnd = win32_ole::ensure_window_installed(window, cx);

        // Update live callbacks in `DragDropStore`
        {
            let store = DragDropStore::ensure(cx);
            if is_target {
                store.targets.insert(
                    key,
                    TargetCallbacks {
                        on_hover: self.on_drag_hover,
                        on_drop_files: self.on_drop_files,
                        on_drop_text: self.on_drop_text,
                    },
                );
            }
            if is_source {
                let src = store.sources.entry(key).or_default();
                src.on_completed = self.on_drag_completed;
            }
        }

        let mut el: Div = div().relative().flex().flex_col();
        el.style().refine(&self.style);

        if is_target {
            #[cfg(target_os = "windows")]
            if let Some(hwnd) = hwnd {
                el = el.child(DropTargetTracker {
                    key,
                    op: self.drop_op,
                    hwnd,
                });
            }
            #[cfg(not(target_os = "windows"))]
            {
                el = el.child(DropTargetTracker {
                    key,
                    op: self.drop_op,
                });
            }
        }

        let mut interactive = el.id(self.id).children(self.children);

        if is_source {
            let drag_text = self.drag_text;
            let drag_files = self.drag_files;
            interactive = interactive
                .on_mouse_down(MouseButton::Left, move |ev: &MouseDownEvent, _, cx| {
                    let store = DragDropStore::ensure(cx);
                    let src = store.sources.entry(key).or_default();
                    src.pressed_at = Some(ev.position);
                    src.dragging = false;
                })
                .on_mouse_up(MouseButton::Left, move |_: &MouseUpEvent, _, cx| {
                    if let Some(src) = DragDropStore::ensure(cx).sources.get_mut(&key) {
                        src.pressed_at = None;
                    }
                })
                .on_mouse_up_out(MouseButton::Left, move |_: &MouseUpEvent, _, cx| {
                    if let Some(src) = DragDropStore::ensure(cx).sources.get_mut(&key) {
                        src.pressed_at = None;
                    }
                })
                .on_mouse_move(move |ev: &MouseMoveEvent, window, cx| {
                    let should_start = {
                        let store = DragDropStore::ensure(cx);
                        let Some(src) = store.sources.get_mut(&key) else {
                            return;
                        };
                        if src.dragging || ev.pressed_button != Some(MouseButton::Left) {
                            if ev.pressed_button != Some(MouseButton::Left) {
                                src.pressed_at = None;
                            }
                            false
                        } else if let Some(origin) = src.pressed_at {
                            #[cfg(target_os = "windows")]
                            let (tx, ty) = win32_ole::drag_threshold_logical(window.scale_factor());
                            #[cfg(not(target_os = "windows"))]
                            let (tx, ty) = (4.0_f32, 4.0_f32);
                            let dx = (f32::from(ev.position.x) - f32::from(origin.x)).abs();
                            let dy = (f32::from(ev.position.y) - f32::from(origin.y)).abs();
                            if dx > tx || dy > ty {
                                src.pressed_at = None;
                                src.dragging = true;
                                true
                            } else {
                                false
                            }
                        } else {
                            false
                        }
                    };

                    if !should_start {
                        return;
                    }

                    #[cfg(target_os = "windows")]
                    if let Some(hwnd) = hwnd {
                        let text = drag_text.clone();
                        let files = drag_files.clone();
                        // Run `SHDoDragDrop` from a spawned main-thread task so zero GPUI
                        // `App`/`Window` borrows are active while OLE pumps nested window messages.
                        window
                            .spawn(cx, async move |cx| {
                                let result = win32_ole::start_ole_drag(
                                    hwnd,
                                    text.as_deref(),
                                    files.as_deref(),
                                );
                                let _ = cx.update(|window, cx| {
                                    let cb = {
                                        let store = DragDropStore::ensure(cx);
                                        let src = store.sources.entry(key).or_default();
                                        src.dragging = false;
                                        src.pressed_at = None;
                                        src.on_completed.clone()
                                    };
                                    if let (Some(op), Some(cb)) = (result, cb) {
                                        cb(op, window, cx);
                                        window.refresh();
                                    }
                                });
                            })
                            .detach();
                    }
                    #[cfg(not(target_os = "windows"))]
                    {
                        let _ = (&drag_text, &drag_files);
                        if let Some(src) = DragDropStore::ensure(cx).sources.get_mut(&key) {
                            src.dragging = false;
                        }
                    }
                });
        }

        interactive
    }
}

pub fn drag_drop(id: impl Into<ElementId>) -> DragDrop {
    DragDrop::new(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn drop_operation_discriminants_match_fluxent_xtk() {
        assert_eq!(DropOperation::None.as_i32(), 0);
        assert_eq!(DropOperation::Copy.as_i32(), 1);
        assert_eq!(DropOperation::Move.as_i32(), 2);
        assert_eq!(DropOperation::Link.as_i32(), 3);
        assert_eq!(DropOperation::from_i32(0), Some(DropOperation::None));
        assert_eq!(DropOperation::from_i32(1), Some(DropOperation::Copy));
        assert_eq!(DropOperation::from_i32(2), Some(DropOperation::Move));
        assert_eq!(DropOperation::from_i32(3), Some(DropOperation::Link));
        assert_eq!(DropOperation::from_i32(4), None);
    }
}
