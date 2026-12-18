//! "Exit game" at the end of the title's pause menu (build 1.0.2.1).
//!
//! The title is a console build: its pause menu has no way back to the
//! desktop. This adds one row after Settings. A on it opens the title's own
//! warning screen ("Exit game?", A Quit / B Cancel); Quit ends the run the
//! way a closed window does (`modules::lifecycle::end_title`: the title
//! suspended as the console ends it, the pipeline cache saved, the process
//! terminated), never through `process::exit`.
//!
//! The mechanism is VISE's pause rows (letilav0/VISE, MIT: `core/src/game_ui.cpp`,
//! `docs/ui/pause-settings.md`, by 5TXdYWK, letilav0, keiranross and moreweb),
//! with one row and a confirmation instead of VISE's page. NativeQuit
//! (0xAuro/NativeQuit) showed the row on VODKA first; none of its code is used.
//!
//! - **Parser** (`parse_array`): the title's general array reader is handed
//!   the pause list's layout source before it builds the list: seven
//!   children, six rows and a hidden `rage__fwuiStackPanel`. The sixth row
//!   (Settings) is copied once and the copy inserted after it, so the built
//!   list ends with our row. The reader runs twice per source (sizing,
//!   fill), so a source that got its copy is remembered.
//! - **Attach**: when the screen's widgets attach, the pause list (rows of
//!   the row class, the sixth labelled Settings) gives us the seventh row;
//!   its Settings text widgets are relabelled with our text hash.
//! - **Send / route**: focus messages on our row and the A event on it,
//!   which opens the warning screen instead of the copied Settings action.
//! - **Text lookup** answers our few hashes with our words; **warning
//!   button events** tell us which button closed our screen.
//!
//! Everything the title hands the parser is read through the kernel
//! ([`Kernel`]), since that reader sees every array of every file; the
//! widget walk follows only what the title's own panel test accepts. Offsets
//! are for one executable, every entry is compared before a byte is written
//! or a function called, and nothing is installed when any differs. With
//! VISE installed beside the runtime this stays off: VISE detours the same
//! functions, and its pause rows (NativeQuit) then own the menu.
//!
//! The offsets, entry bytes, layouts and the insertion and walk follow
//! VISE, which carries this notice:
//!
//! MIT License. Copyright (c) 2026 letilav0
//!
//! Permission is hereby granted, free of charge, to any person obtaining a
//! copy of this software and associated documentation files (the
//! "Software"), to deal in the Software without restriction, including
//! without limitation the rights to use, copy, modify, merge, publish,
//! distribute, sublicense, and/or sell copies of the Software, and to permit
//! persons to whom the Software is furnished to do so, subject to the
//! following conditions: the above copyright notice and this permission
//! notice shall be included in all copies or substantial portions of the
//! Software. THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
//! EXPRESS OR IMPLIED.

use std::ffi::{CStr, c_char, c_void};
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

/// The build these offsets are of (BLAKE3 prefix, as `vehicle.rs`).
const BUILD_1_0_2_1: &str = "b99f876b74d4a77f";
/// Environment switch: `0`, `off` or `false` leaves the pause menu alone.
const ENV_SWITCH: &str = "LARP_PAUSE_EXIT";

// --- The title's functions (image offsets, preferred base 0x140000000) ----

/// A function of the title and its first whole instructions.
struct Code {
    rva: usize,
    entry: &'static [u8],
}

const TEXT_LOOKUP: Code = Code {
    rva: 0x037_580d0,
    entry: &[
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec,
        0x78,
    ],
};
const ALERT_MANAGER: Code = Code {
    rva: 0x053_d54b0,
    entry: &[0x48, 0x8b, 0x05, 0x41, 0xf9, 0xa4, 0x04, 0xc3],
};
const ALERT_PUSH: Code = Code {
    rva: 0x023_598b0,
    entry: &[
        0x41, 0x57, 0x41, 0x56, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x50,
    ],
};
const ALERT_REMOVE: Code = Code {
    rva: 0x023_58900,
    entry: &[
        0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20,
    ],
};
/// `WarningScreenMgr::OnButtonEvent(manager, payload)`.
const ALERT_BUTTON: Code = Code {
    rva: 0x023_58620,
    entry: &[
        0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec,
        0x38,
    ],
};
/// `(parser, element, destination)`.
const PARSE_ARRAY: Code = Code {
    rva: 0x040_62610,
    entry: &[
        0x55, 0x41, 0x57, 0x41, 0x56, 0x41, 0x55, 0x41, 0x54, 0x56, 0x57, 0x53, 0x48, 0x81, 0xec,
        0xa8, 0x00, 0x00, 0x00,
    ],
};
/// `(element) -> copy`.
const COPY_ELEMENT: Code = Code {
    rva: 0x040_786e0,
    entry: &[
        0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x20, 0x48, 0x89, 0xcf, 0xb9,
        0x68, 0x00, 0x00, 0x00,
    ],
};
/// `(element, previous)`.
const INSERT_AFTER: Code = Code {
    rva: 0x04f_b59e0,
    entry: &[
        0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x39, 0xca, 0x74, 0x38, 0x48, 0x89, 0xd6, 0x48,
        0x89, 0xcf,
    ],
};
/// `(element, name) -> attribute` (`add rcx, 8; jmp`): +8 the value, +0x10
/// its kind (0 a string).
const FIND_ATTRIBUTE: Code = Code {
    rva: 0x004_4fdf0,
    entry: &[0x48, 0x83, 0xc1, 0x08, 0xe9],
};
/// `(node, root, first)`.
const ATTACH: Code = Code {
    rva: 0x057_e5ab0,
    entry: &[
        0x41, 0x57, 0x41, 0x56, 0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x50, 0x80, 0xb9, 0x7e, 0x01,
        0x00, 0x00, 0x00,
    ],
};
/// `(widget, message)`.
const SEND: Code = Code {
    rva: 0x059_1110,
    entry: &[
        0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x8b, 0x01, 0x48, 0x89, 0xd6, 0x48, 0x89, 0xcf,
    ],
};
/// `(router, event) -> handled`.
const ROUTE: Code = Code {
    rva: 0x022_bee30,
    entry: &[
        0x56, 0x57, 0x53, 0x48, 0x83, 0xec, 0x30, 0x48, 0x89, 0xcf, 0x48, 0x89, 0xd6, 0x8b, 0x49,
        0x1c,
    ],
};
/// `(widget, focused) -> changed`: the widget's focus flag (+0x1c1) set,
/// and the focus gained or lost message sent to it when it changes. The
/// title unfocuses a list row by its source's identity, which our copy
/// shares with Settings, so our row keeps its highlight unless told.
const SET_FOCUSED: Code = Code {
    rva: 0x02a3_20b0,
    entry: &[
        0x56, 0x57, 0x55, 0x53, 0x48, 0x83, 0xec, 0x38, 0x40, 0x8a, 0xa9, 0xc1, 0x01, 0x00, 0x00,
    ],
};
const FOCUSED_FLAG: u64 = 0x1c1;
/// `(widget) -> non-null for a panel`: only a panel's +0x16c/+0x170 are
/// children. Optional; without it, the known container classes.
const IS_PANEL: Code = Code {
    rva: 0x059_3240,
    entry: &[
        0x56, 0x57, 0x48, 0x83, 0xec, 0x28, 0x48, 0x8d, 0x7c, 0x24, 0x24, 0x48, 0x89, 0xce, 0x48,
        0x89, 0xf9,
    ],
};

// --- Classes (vtable offsets) and what their first slot must be ----------

const ROW_VTABLE: usize = 0x0631_0470;
const FOCUS_GAINED_VTABLE: usize = 0x0631_7300;
const FOCUS_LOST_VTABLE: usize = 0x0631_7340;
const EVENT_A_VTABLE: usize = 0x0631_8160;
const TEXT_VTABLE: usize = 0x061a_2c90;
const TEXT_DERIVED_VTABLE: usize = 0x061a_38e0;
const CONTAINER_VTABLES: [usize; 6] = [
    0x061a_1ac0,
    0x0631_ad00,
    ROW_VTABLE,
    0x0631_00a0,
    0x061a_0f90,
    0x061a_7660,
];
const VTABLE_CHECKS: [(usize, usize); 6] = [
    (ROW_VTABLE, 0x022c_c910),
    (FOCUS_GAINED_VTABLE, 0x02a8_5380),
    (FOCUS_LOST_VTABLE, 0x02a8_53d0),
    (EVENT_A_VTABLE, 0x02a5_06a0),
    (TEXT_VTABLE, 0x022b_8540),
    (TEXT_DERIVED_VTABLE, 0x022b_9440),
];

// --- Layouts --------------------------------------------------------------

/// Layout source: first child, next sibling.
const SOURCE_FIRST_CHILD: u64 = 0x48;
const SOURCE_NEXT_SIBLING: u64 = 0x30;
/// The pause list's source: six rows, then the hidden stack panel.
const SOURCE_CHILDREN: usize = 7;
const SETTINGS_INDEX: usize = 5;
const STACK_PANEL_TYPE: &CStr = c"rage__fwuiStackPanel";
/// Widgets: child count and array (panels only), text label hash and its
/// resolved text.
const CHILD_COUNT: u64 = 0x16c;
const CHILD_ARRAY: u64 = 0x170;
const TEXT_LABEL: u64 = 0x198;
const TEXT_RESOLVED: u64 = 0x190;
const CHILDREN_MAX: u32 = 512;
const WALK_DEPTH_MAX: usize = 32;
const WALK_NODES_MAX: usize = 4096;
const LABEL_DEPTH_MAX: usize = 8;
/// The stock Settings row's label.
const SETTINGS_LABEL: u32 = 0x2226_fb22;
/// Warning screen button events: handle at +8, action at +0x10. The five
/// buttons' actions (A, B, X, Y, fifth); anything else is not a press.
const ACTION_A: u32 = 0xbecd_815a;
const BUTTON_ACTIONS: [u32; 5] = [ACTION_A, 0x946f_81f8, 0x2c7a_6cd3, 0x8980_cfab, 0xb93b_4f98];
/// An A this soon after the warning screen opened may be the press that
/// opened it: it cancels instead of quitting.
const CONFIRM_SETTLE: Duration = Duration::from_millis(300);
/// The image's size (`SizeOfImage` of build 1.0.2.1): a widget's class must
/// lie inside it before the walk reads the widget as one.
const IMAGE_SIZE: u64 = 0x0b06_d000;
/// The title's "any table" id, which makes our text count as loaded.
const TEXT_ANY_TABLE: u64 = 0xffff_fffe_a5b6_7fd4;

// --- Our words --------------------------------------------------------------

/// Hashes of our own words ("VODK" + n); no title text is answered.
const TEXT_BASE: u32 = 0x564f_444b;
const LABEL_HASH: u32 = TEXT_BASE + 1;
const HEADING_HASH: u32 = TEXT_BASE + 2;
const QUIT_HASH: u32 = TEXT_BASE + 3;
const CANCEL_HASH: u32 = TEXT_BASE + 4;
const WORDS: [&CStr; 4] = [c"Exit game", c"Exit game?", c"Quit", c"Cancel"];
/// The warning screen's body (the title hashes the literal for its handle).
const BODY: &CStr = c"Quit to the desktop? Progress since your last save will be lost.";

/// The hash's word, if it is one of ours.
fn word(hash: u32) -> Option<usize> {
    hash.checked_sub(LABEL_HASH)
        .map(|i| i as usize)
        .filter(|&i| i < WORDS.len())
}

type TextFn = unsafe extern "C" fn(*const TextEntry, i32, *mut u8) -> bool;

/// A text entry as the title's lookup returns one: its +8 method writes
/// the string to `record + 0x18`.
#[repr(C)]
struct TextEntry {
    vtable: &'static [TextFn; 6],
    text: *const c_char,
}
// SAFETY: immutable statics of string literals.
unsafe impl Sync for TextEntry {}

unsafe extern "C" fn text_get(entry: *const TextEntry, _: i32, record: *mut u8) -> bool {
    if entry.is_null() || record.is_null() {
        return false;
    }
    // SAFETY: the title passes one of our entries and its record.
    unsafe { (record.add(0x18) as *mut *const c_char).write_unaligned((*entry).text) };
    true
}

unsafe extern "C" fn text_other(_: *const TextEntry, _: i32, _: *mut u8) -> bool {
    false
}

static TEXT_ENTRY_VTABLE: [TextFn; 6] = [
    text_other, text_get, text_other, text_other, text_other, text_other,
];
static TEXT_ENTRIES: [TextEntry; 4] = [
    TextEntry {
        vtable: &TEXT_ENTRY_VTABLE,
        text: WORDS[0].as_ptr(),
    },
    TextEntry {
        vtable: &TEXT_ENTRY_VTABLE,
        text: WORDS[1].as_ptr(),
    },
    TextEntry {
        vtable: &TEXT_ENTRY_VTABLE,
        text: WORDS[2].as_ptr(),
    },
    TextEntry {
        vtable: &TEXT_ENTRY_VTABLE,
        text: WORDS[3].as_ptr(),
    },
];

/// The warning screen's buttons: five label hashes (A, B, X, Y, fifth)
/// and hold flags.
#[repr(C)]
struct ButtonConfig {
    labels: [u32; 5],
    hold_flags: u8,
    pad: [u8; 3],
}
const _: () = assert!(size_of::<ButtonConfig>() == 0x18);

/// The art behind the warning screen: the one the title's own warnings use
/// (without one the screen is white on white).
const WARNING_BACKGROUND: u32 = 0x9e28_94f1;

/// A Quit, B Cancel.
fn confirm_buttons() -> ButtonConfig {
    ButtonConfig {
        labels: [QUIT_HASH, CANCEL_HASH, 0, 0, 0],
        hold_flags: 0,
        pad: [0; 3],
    }
}

// --- Memory -----------------------------------------------------------------

/// Reads of memory the title owns, which may be anything.
trait Peek {
    fn u64(&self, at: u64) -> Option<u64>;
    fn u32(&self, at: u64) -> Option<u32>;
}

/// Through the kernel: an unmapped address is `None`, not a fault.
struct Kernel;

impl Kernel {
    fn read<const N: usize>(at: u64) -> Option<[u8; N]> {
        use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;
        if at < 0x1_0000 || at >> 47 != 0 {
            return None;
        }
        let mut bytes = [0u8; N];
        let mut done = 0usize;
        // SAFETY: the kernel checks the source; `bytes` is ours.
        let ok = unsafe {
            ReadProcessMemory(
                GetCurrentProcess(),
                at as *const c_void,
                bytes.as_mut_ptr().cast(),
                N,
                &mut done,
            )
        };
        (ok != 0 && done == N).then_some(bytes)
    }
}

impl Peek for Kernel {
    fn u64(&self, at: u64) -> Option<u64> {
        Self::read::<8>(at).map(u64::from_le_bytes)
    }
    fn u32(&self, at: u64) -> Option<u32> {
        Self::read::<4>(at).map(u32::from_le_bytes)
    }
}

/// A live widget's class, read through the kernel.
fn class_of(base: usize, widget: u64) -> Option<u64> {
    class(&Kernel, base as u64, widget)
}

/// The first `max` children of a layout-source node.
fn source_children(mem: &impl Peek, node: u64, max: usize) -> Vec<u64> {
    let mut children = Vec::new();
    let mut child = mem.u64(node + SOURCE_FIRST_CHILD).unwrap_or(0);
    while child != 0 && children.len() < max {
        children.push(child);
        child = mem.u64(child + SOURCE_NEXT_SIBLING).unwrap_or(0);
    }
    children
}

/// The Settings row and the stack panel of what may be the pause list's
/// layout source: exactly seven children, each with children of its own.
/// The stack panel's `type` is still to be checked.
fn pause_source(mem: &impl Peek, element: u64) -> Option<(u64, u64)> {
    let children = source_children(mem, element, SOURCE_CHILDREN + 1);
    if children.len() != SOURCE_CHILDREN {
        return None;
    }
    if children
        .iter()
        .any(|&c| source_children(mem, c, 1).is_empty())
    {
        return None;
    }
    Some((children[SETTINGS_INDEX], children[SOURCE_CHILDREN - 1]))
}

/// The widget's class (its vtable's offset in the image).
fn class(mem: &impl Peek, base: u64, widget: u64) -> Option<u64> {
    mem.u64(widget).and_then(|vtable| vtable.checked_sub(base))
}

fn is_text(mem: &impl Peek, base: u64, widget: u64) -> bool {
    class(mem, base, widget)
        .is_some_and(|c| c == TEXT_VTABLE as u64 || c == TEXT_DERIVED_VTABLE as u64)
}

/// A panel's children; none for anything else, or for anything whose
/// class is not one of the image's.
fn widget_children(
    mem: &impl Peek,
    base: u64,
    panel: &dyn Fn(u64) -> bool,
    widget: u64,
) -> Vec<u64> {
    if !class(mem, base, widget).is_some_and(|c| c < IMAGE_SIZE) || !panel(widget) {
        return Vec::new();
    }
    let count = mem.u32(widget + CHILD_COUNT).unwrap_or(0);
    let Some(array) = mem.u64(widget + CHILD_ARRAY).filter(|&a| a != 0) else {
        return Vec::new();
    };
    if count == 0 || count > CHILDREN_MAX {
        return Vec::new();
    }
    (0..u64::from(count))
        .filter_map(|i| mem.u64(array + i * 8))
        .collect()
}

/// The text widgets under `widget` labelled `hash`.
fn labelled(
    mem: &impl Peek,
    base: u64,
    panel: &dyn Fn(u64) -> bool,
    widget: u64,
    hash: u32,
) -> Vec<u64> {
    fn walk(
        mem: &impl Peek,
        base: u64,
        panel: &dyn Fn(u64) -> bool,
        widget: u64,
        hash: u32,
        depth: usize,
        found: &mut Vec<u64>,
    ) {
        if widget == 0 || depth > LABEL_DEPTH_MAX {
            return;
        }
        if is_text(mem, base, widget) && mem.u32(widget + TEXT_LABEL) == Some(hash) {
            found.push(widget);
        }
        for child in widget_children(mem, base, panel, widget) {
            walk(mem, base, panel, child, hash, depth + 1, found);
        }
    }
    let mut found = Vec::new();
    walk(mem, base, panel, widget, hash, 0, &mut found);
    found
}

/// What an attach found: the pause list, and our row after Settings if it
/// was built.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum PauseList {
    NotHere,
    Found { ours: Option<u64> },
}

/// Finds the pause list under `root`: a panel whose children of the row
/// class number six or more, the sixth labelled Settings. The seventh is
/// ours only while it carries the Settings label (our copy) or ours.
fn find_pause_list(
    mem: &impl Peek,
    base: u64,
    panel: &dyn Fn(u64) -> bool,
    root: u64,
) -> PauseList {
    let mut stack = vec![(root, 0usize)];
    let mut nodes = 0;
    while let Some((node, depth)) = stack.pop() {
        nodes += 1;
        if node == 0 || depth > WALK_DEPTH_MAX || nodes > WALK_NODES_MAX {
            continue;
        }
        let children = widget_children(mem, base, panel, node);
        let rows: Vec<u64> = children
            .iter()
            .copied()
            .filter(|&c| class(mem, base, c) == Some(ROW_VTABLE as u64))
            .collect();
        if rows.len() > SETTINGS_INDEX
            && !labelled(mem, base, panel, rows[SETTINGS_INDEX], SETTINGS_LABEL).is_empty()
        {
            let ours = rows.get(SETTINGS_INDEX + 1).copied().filter(|&row| {
                [SETTINGS_LABEL, LABEL_HASH]
                    .iter()
                    .any(|&label| !labelled(mem, base, panel, row, label).is_empty())
            });
            return PauseList::Found { ours };
        }
        stack.extend(children.into_iter().rev().map(|c| (c, depth + 1)));
    }
    PauseList::NotHere
}

// --- What the hooks decide ------------------------------------------------

/// The sources the parser copied our row into since the last attach (the
/// sizing and fill passes see the same one).
#[derive(Default)]
struct Seen {
    ring: [u64; 8],
    next: usize,
}

impl Seen {
    /// True the first time `element` is seen.
    fn first(&mut self, element: u64) -> bool {
        if self.ring.contains(&element) {
            return false;
        }
        self.ring[self.next % self.ring.len()] = element;
        self.next += 1;
        true
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

/// What A does on the pause menu.
#[derive(Debug, PartialEq, Eq)]
enum Accept {
    /// Not ours: the title's.
    Pass,
    /// Our row kept the focus, but the pause menu is not up: a focus left
    /// over from it (or a missed pause check). The title's, and the focus dropped.
    Stale,
    /// Ours, with the warning screen already up: swallowed.
    Swallow,
    /// Ours: open the warning screen.
    Confirm,
}

/// What a warning-screen button does.
#[derive(Debug, PartialEq, Eq)]
enum Button {
    /// Not our screen.
    Ignore,
    /// Quit: end the run.
    Quit,
    /// Any other button: take the screen down.
    Close,
}

#[derive(Default)]
struct State {
    seen: Seen,
    /// Our row in the built pause list.
    row: u64,
    /// Our row has the focus.
    focused: bool,
    /// Our warning screen's handle, while it is up, and when it opened.
    confirm: u64,
    opened: Option<Instant>,
}

impl State {
    /// An attach: a built pause list starts over (its source may be parsed
    /// again on the next opening); other screens change nothing.
    fn attached(&mut self, list: PauseList) {
        if let PauseList::Found { ours } = list {
            self.seen.clear();
            self.row = ours.unwrap_or(0);
            self.focused = false;
        }
    }

    /// A focus message to `widget`; `is_row` if it is of the row class. The
    /// focus moving to any other row is ours lost, even unannounced.
    fn focus(&mut self, widget: u64, gained: bool, is_row: bool) {
        if widget != 0 && widget == self.row {
            self.focused = gained;
        } else if gained && is_row {
            self.focused = false;
        }
    }

    /// A outside the pause menu also drops a focus left over from it.
    fn accept(&mut self, pause_open: bool) -> Accept {
        if !self.focused || self.row == 0 {
            Accept::Pass
        } else if !pause_open {
            self.focused = false;
            Accept::Stale
        } else if self.confirm != 0 {
            Accept::Swallow
        } else {
            Accept::Confirm
        }
    }

    fn opened(&mut self, handle: u64, now: Instant) {
        self.confirm = handle;
        self.opened = (handle != 0).then_some(now);
    }

    fn button(&mut self, handle: u64, action: u32, now: Instant) -> Button {
        if handle == 0 || handle != self.confirm || !BUTTON_ACTIONS.contains(&action) {
            return Button::Ignore;
        }
        let settled = self
            .opened
            .is_some_and(|at| now.saturating_duration_since(at) >= CONFIRM_SETTLE);
        self.confirm = 0;
        self.opened = None;
        if action == ACTION_A && settled {
            Button::Quit
        } else {
            Button::Close
        }
    }
}

// --- Installation -----------------------------------------------------------

/// Whether VISE is in this process or set up to load beside the runtime
/// (its `xinput1_4.dll` proxy and `vise_core.dll`).
fn vise_present(runtime_dir: Option<&Path>, core_loaded: bool) -> bool {
    core_loaded
        || runtime_dir.is_some_and(|dir| {
            dir.join("vise_core.dll").is_file() && dir.join("xinput1_4.dll").is_file()
        })
}

fn switched_off(value: Option<&str>) -> bool {
    value.is_some_and(|v| {
        matches!(
            v.trim().to_ascii_lowercase().as_str(),
            "0" | "off" | "false" | "no"
        )
    })
}

static BASE: AtomicUsize = AtomicUsize::new(0);
static READY: AtomicBool = AtomicBool::new(false);
static HAS_IS_PANEL: AtomicBool = AtomicBool::new(false);
static STATE: Mutex<Option<State>> = Mutex::new(None);

static TEXT_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static BUTTON_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static PARSE_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static ATTACH_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static SEND_ORIGINAL: AtomicUsize = AtomicUsize::new(0);
static ROUTE_ORIGINAL: AtomicUsize = AtomicUsize::new(0);

fn state<R>(f: impl FnOnce(&mut State) -> R) -> R {
    let mut guard = STATE.lock().unwrap_or_else(|e| e.into_inner());
    f(guard.get_or_insert_with(State::default))
}

/// Whether the image holds `code` where it should.
///
/// # Safety
/// `base` is the mapped title image.
unsafe fn matches(base: usize, code: &Code) -> bool {
    // SAFETY: inside the mapped image (the caller).
    unsafe {
        std::slice::from_raw_parts((base + code.rva) as *const u8, code.entry.len()) == code.entry
    }
}

/// Adds the pause menu's Exit game row when the image (`blake3_hex`) is
/// build 1.0.2.1, `LARP_PAUSE_EXIT` does not turn it off and VISE is not
/// installed. Call before the title runs.
pub fn install_for(blake3_hex: &str, base: usize) {
    if switched_off(std::env::var(ENV_SWITCH).ok().as_deref()) {
        tracing::info!("pause exit: off ({ENV_SWITCH})");
        return;
    }
    if !blake3_hex.to_ascii_lowercase().starts_with(BUILD_1_0_2_1) {
        tracing::info!("pause exit: not for this build, the pause menu is left as it is");
        return;
    }
    let runtime_dir = std::env::current_exe()
        .ok()
        .and_then(|exe| exe.parent().map(Path::to_path_buf));
    // SAFETY: a lookup by name; the handle is not used.
    let core_loaded = unsafe {
        !windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(windows_sys::w!(
            "vise_core.dll"
        ))
        .is_null()
    };
    if vise_present(runtime_dir.as_deref(), core_loaded) {
        tracing::info!(
            "pause exit: VISE is installed and owns the pause rows; not adding Exit game"
        );
        return;
    }
    // SAFETY: the image of build 1.0.2.1 at `base`, before the title runs.
    match unsafe { install(base) } {
        Ok(()) => tracing::info!("pause exit: Exit game added to the pause menu"),
        Err(why) => tracing::warn!("pause exit: not added ({why})"),
    }
}

/// # Safety
/// `base` is the mapped title image of build 1.0.2.1; no title thread runs.
unsafe fn install(base: usize) -> Result<(), String> {
    let called = [
        &ALERT_MANAGER,
        &ALERT_PUSH,
        &ALERT_REMOVE,
        &COPY_ELEMENT,
        &INSERT_AFTER,
        &FIND_ATTRIBUTE,
        &SET_FOCUSED,
    ];
    let hooked: [(&Code, usize, &AtomicUsize); 6] = [
        (
            &TEXT_LOOKUP,
            text_lookup as *const () as usize,
            &TEXT_ORIGINAL,
        ),
        (
            &ALERT_BUTTON,
            alert_button as *const () as usize,
            &BUTTON_ORIGINAL,
        ),
        (
            &PARSE_ARRAY,
            parse_array as *const () as usize,
            &PARSE_ORIGINAL,
        ),
        (&ATTACH, attach as *const () as usize, &ATTACH_ORIGINAL),
        (&SEND, send as *const () as usize, &SEND_ORIGINAL),
        (&ROUTE, route as *const () as usize, &ROUTE_ORIGINAL),
    ];
    // SAFETY (all reads below): inside the mapped image (the caller).
    for code in called.iter().copied().chain(hooked.iter().map(|h| h.0)) {
        if !unsafe { matches(base, code) } {
            return Err(format!(
                "the code at {:#x} is not the code this was written for",
                code.rva
            ));
        }
    }
    for (vtable, first) in VTABLE_CHECKS {
        if unsafe { ((base + vtable) as *const u64).read_unaligned() } != (base + first) as u64 {
            return Err(format!(
                "the class at {vtable:#x} is not the one this was written for"
            ));
        }
    }
    // Without the pause-menu check, A on our row would run the copied
    // Settings action outside our confirmation (`mouselook::install_for` first).
    if !crate::mouselook::pad_screens_supported() {
        return Err("the pause-menu check is not available".to_owned());
    }
    HAS_IS_PANEL.store(unsafe { matches(base, &IS_PANEL) }, Ordering::Release);
    BASE.store(base, Ordering::Release);
    for (code, hook, original) in hooked {
        // SAFETY: whole instructions with nothing relative, compared above;
        // the hooks have the functions' signatures; no title thread runs.
        unsafe { larp_loader::detour(base + code.rva, code.entry, &[], hook, original) }
            .map_err(|e| format!("detour at {:#x}: {e}", code.rva))?;
    }
    READY.store(true, Ordering::Release);
    Ok(())
}

// --- Calls into the title ---------------------------------------------------

/// Whether `widget` may hold children (+0x16c/+0x170).
fn is_panel(base: usize, widget: u64) -> bool {
    if widget == 0 {
        return false;
    }
    if HAS_IS_PANEL.load(Ordering::Acquire) {
        // SAFETY: compared at install; the title's own test of its widgets.
        let test: unsafe extern "C" fn(u64) -> *mut c_void =
            unsafe { std::mem::transmute(base + IS_PANEL.rva) };
        return !unsafe { test(widget) }.is_null();
    }
    class(&Kernel, base as u64, widget)
        .is_some_and(|c| CONTAINER_VTABLES.iter().any(|&v| v as u64 == c))
}

/// Whether the source node's `type` is the stack panel.
///
/// # Safety
/// `node` is a layout-source element (passed [`pause_source`]).
unsafe fn is_stack_panel(base: usize, node: u64) -> bool {
    // SAFETY: compared at install.
    let find: unsafe extern "C" fn(u64, *const c_char) -> u64 =
        unsafe { std::mem::transmute(base + FIND_ATTRIBUTE.rva) };
    let attribute = unsafe { find(node, c"type".as_ptr()) };
    if attribute == 0 {
        return false;
    }
    let mem = Kernel;
    if mem.u32(attribute + 0x10).map(|k| k & 0xff) != Some(0) {
        return false;
    }
    let Some(text) = mem.u64(attribute + 8).filter(|&t| t != 0) else {
        return false;
    };
    let wanted = STACK_PANEL_TYPE.to_bytes_with_nul();
    let mut at = 0;
    while at < wanted.len() {
        let n = (wanted.len() - at).min(8);
        let Some(chunk) = mem.u64(text + at as u64).map(u64::to_le_bytes) else {
            return false;
        };
        if chunk[..n] != wanted[at..at + n] {
            return false;
        }
        at += n;
    }
    true
}

/// Opens the warning screen: its handle, 0 if the title gave none.
fn open_confirm(base: usize) -> u64 {
    // SAFETY: compared at install; the arguments as the title's own callers pass them.
    unsafe {
        let manager: unsafe extern "C" fn() -> u64 = std::mem::transmute(base + ALERT_MANAGER.rva);
        let push: unsafe extern "C" fn(
            u64,
            u32,
            *const c_char,
            *const ButtonConfig,
            u8,
            u32,
        ) -> u64 = std::mem::transmute(base + ALERT_PUSH.rva);
        let m = manager();
        if m == 0 {
            return 0;
        }
        let buttons = confirm_buttons();
        push(
            m,
            HEADING_HASH,
            BODY.as_ptr(),
            &buttons,
            0,
            WARNING_BACKGROUND,
        )
    }
}

fn close_confirm(base: usize, handle: u64) {
    // SAFETY: compared at install; removing a stale handle does nothing.
    unsafe {
        let manager: unsafe extern "C" fn() -> u64 = std::mem::transmute(base + ALERT_MANAGER.rva);
        let remove: unsafe extern "C" fn(u64, u64) = std::mem::transmute(base + ALERT_REMOVE.rva);
        let m = manager();
        if m != 0 {
            remove(m, handle);
        }
    }
}

// --- The detours ------------------------------------------------------------

fn ready() -> Option<usize> {
    READY
        .load(Ordering::Acquire)
        .then(|| BASE.load(Ordering::Acquire))
}

unsafe extern "C" fn text_lookup(
    table: *mut u64,
    hash: u32,
    exact: u8,
    found: *mut u64,
) -> *const c_void {
    if let Some(i) = word(hash).filter(|_| READY.load(Ordering::Acquire)) {
        // SAFETY: the title's out-words, when given.
        unsafe {
            if !table.is_null() {
                table.write_unaligned(TEXT_ANY_TABLE);
            }
            if !found.is_null() {
                found.write_unaligned(TEXT_ANY_TABLE);
            }
        }
        return (&raw const TEXT_ENTRIES[i]).cast();
    }
    // SAFETY: the trampoline of the function this replaced.
    let original: unsafe extern "C" fn(*mut u64, u32, u8, *mut u64) -> *const c_void =
        unsafe { std::mem::transmute(TEXT_ORIGINAL.load(Ordering::Acquire)) };
    unsafe { original(table, hash, exact, found) }
}

unsafe extern "C" fn alert_button(manager: *mut c_void, payload: *const u8) {
    let (mut handle, mut action) = (0u64, 0u32);
    if !payload.is_null() {
        // SAFETY: the title's button event.
        unsafe {
            handle = (payload.add(8) as *const u64).read_unaligned();
            action = (payload.add(0x10) as *const u32).read_unaligned();
        }
    }
    // SAFETY: the trampoline of the function this replaced.
    let original: unsafe extern "C" fn(*mut c_void, *const u8) =
        unsafe { std::mem::transmute(BUTTON_ORIGINAL.load(Ordering::Acquire)) };
    unsafe { original(manager, payload) };
    let Some(base) = ready() else { return };
    match state(|s| s.button(handle, action, Instant::now())) {
        Button::Ignore => {}
        Button::Close => close_confirm(base, handle),
        Button::Quit => {
            tracing::info!("pause exit: Exit game confirmed; ending the title");
            crate::modules::lifecycle::end_title("pause menu Exit game", Box::new(|| {}));
        }
    }
}

unsafe extern "C" fn parse_array(parser: *mut c_void, element: u64, destination: *mut c_void) {
    // SAFETY: the trampoline of the function this replaced.
    let original: unsafe extern "C" fn(*mut c_void, u64, *mut c_void) =
        unsafe { std::mem::transmute(PARSE_ORIGINAL.load(Ordering::Acquire)) };
    if let Some(base) = ready()
        && let Some((settings, stack)) = pause_source(&Kernel, element)
        // SAFETY: a source element of seven, read through the kernel.
        && unsafe { is_stack_panel(base, stack) }
        && state(|s| s.seen.first(element))
    {
        // SAFETY: compared at install; a copy of the Settings row, after it.
        unsafe {
            let copy: unsafe extern "C" fn(u64) -> u64 =
                std::mem::transmute(base + COPY_ELEMENT.rva);
            let insert: unsafe extern "C" fn(u64, u64) =
                std::mem::transmute(base + INSERT_AFTER.rva);
            let row = copy(settings);
            if row != 0 {
                insert(row, settings);
            }
        }
    }
    unsafe { original(parser, element, destination) }
}

unsafe extern "C" fn attach(node: *mut c_void, root: u64, first: u8) {
    // Walk only while a copy waits for its widgets or the pause menu is up,
    // not on every screen of the game.
    if let Some(base) = ready()
        && root != 0
        && (state(|s| s.seen.next > 0) || crate::mouselook::pause_menu_open())
    {
        let panel = |w: u64| is_panel(base, w);
        let list = find_pause_list(&Kernel, base as u64, &panel, root);
        if let PauseList::Found { ours } = list {
            if let Some(row) = ours {
                for text in labelled(&Kernel, base as u64, &panel, row, SETTINGS_LABEL) {
                    // SAFETY: a live text widget of our row, read just now.
                    unsafe {
                        ((text + TEXT_LABEL) as *mut u32).write_unaligned(LABEL_HASH);
                        ((text + TEXT_RESOLVED) as *mut u64).write_unaligned(0);
                    }
                }
            }
            let open = state(|s| {
                s.opened = None;
                std::mem::take(&mut s.confirm)
            });
            if open != 0 {
                close_confirm(base, open);
            }
        }
        state(|s| s.attached(list));
    }
    // SAFETY: the trampoline of the function this replaced.
    let original: unsafe extern "C" fn(*mut c_void, u64, u8) =
        unsafe { std::mem::transmute(ATTACH_ORIGINAL.load(Ordering::Acquire)) };
    unsafe { original(node, root, first) }
}

unsafe extern "C" fn send(widget: u64, message: u64) {
    let mut unfocus = 0;
    if let Some(base) = ready()
        && widget != 0
        && message != 0
    {
        // SAFETY: the title's message object.
        let class = unsafe { (message as *const u64).read_unaligned() }.wrapping_sub(base as u64);
        if class == FOCUS_GAINED_VTABLE as u64 || class == FOCUS_LOST_VTABLE as u64 {
            let gained = class == FOCUS_GAINED_VTABLE as u64;
            let is_row = class_of(base, widget) == Some(ROW_VTABLE as u64);
            let row = state(|s| {
                let row = s.row;
                s.focus(widget, gained, is_row);
                row
            });
            // Another row of the open pause list took the focus: our row,
            // still flagged focused, gets the title's own unfocus.
            if gained && is_row && row != 0 && row != widget && still_focused(base, row) {
                unfocus = row;
            }
        }
    }
    // SAFETY: the trampoline of the function this replaced.
    let original: unsafe extern "C" fn(u64, u64) =
        unsafe { std::mem::transmute(SEND_ORIGINAL.load(Ordering::Acquire)) };
    unsafe { original(widget, message) };
    if unfocus != 0
        && let Some(base) = ready()
    {
        // SAFETY: compared at install; a live row of the pause list (checked
        // just before), as the title's own focus changes call it.
        unsafe {
            let set: unsafe extern "C" fn(u64, u32) -> u8 =
                std::mem::transmute(base + SET_FOCUSED.rva);
            set(unfocus, 0);
        }
    }
}

/// Our row is still a live row of the open pause menu with its focus flag set.
fn still_focused(base: usize, row: u64) -> bool {
    crate::mouselook::pause_menu_open()
        && class_of(base, row) == Some(ROW_VTABLE as u64)
        && Kernel::read::<1>(row + FOCUSED_FLAG).is_some_and(|[flag]| flag != 0)
}

unsafe extern "C" fn route(router: *mut c_void, event: u64) -> i32 {
    if let Some(base) = ready()
        && event != 0
        // SAFETY: the title's event object.
        && unsafe { (event as *const u64).read_unaligned() }.wrapping_sub(base as u64) == EVENT_A_VTABLE as u64
    {
        match state(|s| s.accept(crate::mouselook::pause_menu_open())) {
            Accept::Pass => {}
            Accept::Stale => {
                tracing::debug!(
                    "pause exit: A with our row focused outside the pause menu, passed on"
                );
            }
            Accept::Swallow => return 1,
            Accept::Confirm => {
                let handle = open_confirm(base);
                if handle == 0 {
                    tracing::warn!("pause exit: the warning screen did not open");
                }
                state(|s| s.opened(handle, Instant::now()));
                // Handled: the copied Settings action never runs.
                return 1;
            }
        }
    }
    // SAFETY: the trampoline of the function this replaced.
    let original: unsafe extern "C" fn(*mut c_void, u64) -> i32 =
        unsafe { std::mem::transmute(ROUTE_ORIGINAL.load(Ordering::Acquire)) };
    unsafe { original(router, event) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[derive(Default)]
    struct Fake(HashMap<u64, u64>);

    impl Fake {
        fn set(&mut self, at: u64, value: u64) {
            self.0.insert(at, value);
        }
        /// A layout-source node with `children` (linked by first child and sibling).
        fn source(&mut self, node: u64, children: &[u64]) {
            if let Some(&first) = children.first() {
                self.set(node + SOURCE_FIRST_CHILD, first);
            }
            for pair in children.windows(2) {
                self.set(pair[0] + SOURCE_NEXT_SIBLING, pair[1]);
            }
        }
        /// A widget of `class` with `children`.
        fn widget(&mut self, base: u64, node: u64, class: usize, children: &[u64]) {
            self.set(node, base + class as u64);
            if !children.is_empty() {
                let array = node + 0x10_000;
                self.set(node + CHILD_COUNT, children.len() as u64);
                self.set(node + CHILD_ARRAY, array);
                for (i, &c) in children.iter().enumerate() {
                    self.set(array + i as u64 * 8, c);
                }
            }
        }
        fn text(&mut self, base: u64, node: u64, label: u32) {
            self.set(node, base + TEXT_VTABLE as u64);
            self.set(node + TEXT_LABEL, u64::from(label));
        }
    }

    impl Peek for Fake {
        fn u64(&self, at: u64) -> Option<u64> {
            self.0.get(&at).copied()
        }
        fn u32(&self, at: u64) -> Option<u32> {
            self.0.get(&at).map(|&v| v as u32)
        }
    }

    /// A source of `n` children, each with `grand[i]` children.
    fn source_list(fake: &mut Fake, element: u64, grand: &[usize]) -> Vec<u64> {
        let children: Vec<u64> = (0..grand.len() as u64)
            .map(|i| element + 0x1000 * (i + 1))
            .collect();
        fake.source(element, &children);
        for (&c, &g) in children.iter().zip(grand) {
            let kids: Vec<u64> = (0..g as u64).map(|j| c + 0x100 * (j + 1)).collect();
            fake.source(c, &kids);
        }
        children
    }

    #[test]
    fn the_pause_source_is_seven_children_each_with_children() {
        let mut fake = Fake::default();
        // The live list's rows: 5,4,5,5,5,4 children, then the stack panel's 5.
        let children = source_list(&mut fake, 0x10_0000, &[5, 4, 5, 5, 5, 4, 5]);
        assert_eq!(
            pause_source(&fake, 0x10_0000),
            Some((children[5], children[6]))
        );
    }

    #[test]
    fn other_arrays_are_not_the_pause_source() {
        let mut fake = Fake::default();
        source_list(&mut fake, 0x10_0000, &[5, 4, 5, 5, 5, 4]);
        source_list(&mut fake, 0x20_0000, &[5, 4, 5, 5, 5, 4, 5, 5]);
        source_list(&mut fake, 0x30_0000, &[5, 4, 0, 5, 5, 4, 5]);
        source_list(&mut fake, 0x40_0000, &[5, 4, 5, 5, 5, 4, 0]);
        for element in [0x10_0000, 0x20_0000, 0x30_0000, 0x40_0000, 0x50_0000] {
            assert_eq!(pause_source(&fake, element), None, "{element:#x}");
        }
    }

    #[test]
    fn a_source_gets_its_row_once_per_attach() {
        let mut seen = Seen::default();
        assert!(seen.first(1));
        assert!(!seen.first(1), "the fill pass after the sizing pass");
        assert!(seen.first(2));
        seen.clear();
        assert!(seen.first(1), "the next opening");
    }

    #[test]
    fn only_the_pause_list_s_attach_starts_the_copies_over() {
        let mut s = State::default();
        assert!(s.seen.first(1));
        s.attached(PauseList::NotHere);
        assert!(
            !s.seen.first(1),
            "another screen attached between the two passes"
        );
        s.attached(PauseList::Found { ours: Some(0x700) });
        assert!(s.seen.first(1));
    }

    #[test]
    fn only_our_hashes_are_our_words() {
        assert_eq!(word(LABEL_HASH), Some(0));
        assert_eq!(word(CANCEL_HASH), Some(3));
        for hash in [0, TEXT_BASE, CANCEL_HASH + 1, SETTINGS_LABEL, u32::MAX] {
            assert_eq!(word(hash), None, "{hash:#x}");
        }
        assert_eq!(WORDS.len(), TEXT_ENTRIES.len());
    }

    #[test]
    fn a_text_entry_writes_its_string_to_the_record() {
        let mut record = [0u8; 0x20];
        // SAFETY: our entry and a record of 0x20 bytes.
        assert!(unsafe { text_get(&TEXT_ENTRIES[0], 0, record.as_mut_ptr()) });
        let written = u64::from_le_bytes(record[0x18..].try_into().unwrap()) as *const c_char;
        // SAFETY: one of our literals.
        assert_eq!(unsafe { CStr::from_ptr(written) }, c"Exit game");
    }

    const BASE_ADDR: u64 = 0x1_4000_0000;

    fn pause_tree(fake: &mut Fake, rows: usize) -> (u64, Vec<u64>) {
        let root = 0x50_0000;
        let list = 0x60_0000;
        let row_ids: Vec<u64> = (0..rows as u64).map(|i| 0x70_0000 + i * 0x2_0000).collect();
        fake.widget(BASE_ADDR, root, CONTAINER_VTABLES[0], &[list]);
        fake.widget(BASE_ADDR, list, CONTAINER_VTABLES[1], &row_ids);
        for (i, &row) in row_ids.iter().enumerate() {
            let text = row + 0x8000;
            fake.widget(BASE_ADDR, row, ROW_VTABLE, &[text]);
            let label = if i == SETTINGS_INDEX || i == SETTINGS_INDEX + 1 {
                SETTINGS_LABEL
            } else {
                0x1000 + i as u32
            };
            fake.text(BASE_ADDR, text, label);
        }
        (root, row_ids)
    }

    fn container(fake: &Fake) -> impl Fn(u64) -> bool + '_ {
        |w| {
            class(fake, BASE_ADDR, w)
                .is_some_and(|c| CONTAINER_VTABLES.iter().any(|&v| v as u64 == c))
        }
    }

    #[test]
    fn the_attach_finds_our_row_after_settings() {
        let mut fake = Fake::default();
        let (root, rows) = pause_tree(&mut fake, 7);
        let panel = container(&fake);
        assert_eq!(
            find_pause_list(&fake, BASE_ADDR, &panel, root),
            PauseList::Found {
                ours: Some(rows[6])
            }
        );
        assert_eq!(
            labelled(&fake, BASE_ADDR, &panel, rows[6], SETTINGS_LABEL),
            vec![rows[6] + 0x8000]
        );
    }

    #[test]
    fn the_attach_knows_the_list_without_our_row() {
        let mut fake = Fake::default();
        let (root, _) = pause_tree(&mut fake, 6);
        assert_eq!(
            find_pause_list(&fake, BASE_ADDR, &container(&fake), root),
            PauseList::Found { ours: None }
        );
    }

    #[test]
    fn a_seventh_row_is_ours_only_by_its_label() {
        let mut fake = Fake::default();
        let (root, rows) = pause_tree(&mut fake, 7);
        // Already relabelled on an earlier attach.
        fake.text(BASE_ADDR, rows[6] + 0x8000, LABEL_HASH);
        assert_eq!(
            find_pause_list(&fake, BASE_ADDR, &container(&fake), root),
            PauseList::Found {
                ours: Some(rows[6])
            }
        );
        // A row of the title's own, never our copy.
        fake.text(BASE_ADDR, rows[6] + 0x8000, 0x1234);
        assert_eq!(
            find_pause_list(&fake, BASE_ADDR, &container(&fake), root),
            PauseList::Found { ours: None }
        );
    }

    #[test]
    fn a_child_whose_class_is_not_the_image_s_is_not_walked() {
        let mut fake = Fake::default();
        let (root, _) = pause_tree(&mut fake, 7);
        // The list's class points outside the image: a freed or foreign object.
        fake.set(0x60_0000, BASE_ADDR + IMAGE_SIZE + 0x10);
        let any = |_: u64| true;
        assert_eq!(
            find_pause_list(&fake, BASE_ADDR, &any, root),
            PauseList::NotHere
        );
    }

    #[test]
    fn other_lists_are_not_the_pause_list() {
        let mut fake = Fake::default();
        let (root, rows) = pause_tree(&mut fake, 7);
        // The sixth row labelled something else: a phone or shop list.
        fake.text(BASE_ADDR, rows[5] + 0x8000, 0x1234);
        assert_eq!(
            find_pause_list(&fake, BASE_ADDR, &container(&fake), root),
            PauseList::NotHere
        );
    }

    #[test]
    fn a_leaf_s_children_are_not_read() {
        let mut fake = Fake::default();
        let (root, rows) = pause_tree(&mut fake, 7);
        let no_panels = |_: u64| false;
        assert_eq!(
            find_pause_list(&fake, BASE_ADDR, &no_panels, root),
            PauseList::NotHere
        );
        assert!(labelled(&fake, BASE_ADDR, &no_panels, rows[6], SETTINGS_LABEL).is_empty());
    }

    fn focused() -> State {
        let mut s = State::default();
        s.attached(PauseList::Found { ours: Some(0x700) });
        s.focus(0x700, true, true);
        s
    }

    #[test]
    fn a_on_our_row_in_the_pause_menu_asks_first() {
        assert_eq!(focused().accept(true), Accept::Confirm);
    }

    #[test]
    fn a_left_over_focus_outside_the_pause_menu_is_dropped() {
        let mut s = focused();
        assert_eq!(
            s.accept(false),
            Accept::Stale,
            "the phone after the pause menu closed"
        );
        assert_eq!(
            s.accept(true),
            Accept::Pass,
            "and not ours on the next opening"
        );
    }

    #[test]
    fn a_elsewhere_is_the_title_s() {
        let mut s = focused();
        s.focus(0x700, false, true);
        assert_eq!(s.accept(true), Accept::Pass);
        let mut moved = focused();
        moved.focus(0x800, true, true);
        assert_eq!(
            moved.accept(true),
            Accept::Pass,
            "another row took the focus unannounced"
        );
        let mut other = focused();
        other.focus(0x800, false, true);
        other.focus(0x900, true, false);
        assert_eq!(
            other.accept(true),
            Accept::Confirm,
            "a focus change that is not a row's"
        );
        let mut rebuilt = focused();
        rebuilt.attached(PauseList::Found { ours: Some(0x900) });
        assert_eq!(
            rebuilt.accept(true),
            Accept::Pass,
            "focus is not carried into a rebuilt list"
        );
        let mut unrelated = focused();
        unrelated.attached(PauseList::NotHere);
        assert_eq!(
            unrelated.accept(true),
            Accept::Confirm,
            "another screen's attach"
        );
    }

    #[test]
    fn only_a_later_quit_on_our_screen_ends_the_run() {
        let t0 = Instant::now();
        let later = t0 + CONFIRM_SETTLE;
        let mut s = focused();
        s.opened(0xabc, t0);
        assert_eq!(s.accept(true), Accept::Swallow, "no second screen");
        assert_eq!(
            s.button(0xdef, ACTION_A, later),
            Button::Ignore,
            "another warning screen"
        );
        assert_eq!(
            s.button(0xabc, 0, later),
            Button::Ignore,
            "not a button press"
        );
        assert_eq!(
            s.button(0xabc, BUTTON_ACTIONS[1], later),
            Button::Close,
            "B cancels"
        );
        assert_eq!(s.accept(true), Accept::Confirm, "and the row asks again");
        s.opened(0xabc, t0);
        assert_eq!(s.button(0xabc, ACTION_A, later), Button::Quit);
        assert_eq!(s.button(0xabc, ACTION_A, later), Button::Ignore, "once");
        assert_eq!(s.button(0, ACTION_A, later), Button::Ignore);
    }

    #[test]
    fn the_press_that_opened_the_screen_does_not_quit() {
        let t0 = Instant::now();
        let mut s = focused();
        s.opened(0xabc, t0);
        assert_eq!(
            s.button(0xabc, ACTION_A, t0 + Duration::from_millis(50)),
            Button::Close
        );
        assert_eq!(s.accept(true), Accept::Confirm, "the row can ask again");
        let mut none = focused();
        none.opened(0, t0);
        assert_eq!(
            none.accept(true),
            Accept::Confirm,
            "a screen that never opened"
        );
    }

    #[test]
    fn vise_beside_the_runtime_keeps_this_off() {
        let dir = std::env::temp_dir().join(format!("pause-exit-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert!(!vise_present(Some(&dir), false));
        assert!(vise_present(Some(&dir), true));
        std::fs::write(dir.join("vise_core.dll"), b"").unwrap();
        assert!(!vise_present(Some(&dir), false), "its proxy switched off");
        std::fs::write(dir.join("xinput1_4.dll"), b"").unwrap();
        assert!(vise_present(Some(&dir), false));
        assert!(!vise_present(None, false));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_switch_turns_it_off() {
        for v in ["0", "off", "FALSE", " no "] {
            assert!(switched_off(Some(v)), "{v}");
        }
        for v in [None, Some("1"), Some("on"), Some("")] {
            assert!(!switched_off(v), "{v:?}");
        }
    }

    #[test]
    fn the_entries_match_what_the_detour_displaces() {
        for code in [
            &TEXT_LOOKUP,
            &ALERT_BUTTON,
            &PARSE_ARRAY,
            &ATTACH,
            &SEND,
            &ROUTE,
        ] {
            assert!((5..=19).contains(&code.entry.len()), "{:#x}", code.rva);
        }
    }
}
