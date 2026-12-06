//! Command completion for the script pane: a short list of what the session can run - PowerShell
//! commands and DOS batch commands - that filters as you type and drops the choice under the
//! caret.
//!
//! It is a plain list box the program owns, not a second editor framework. The script pane stays
//! the native rich edit it always was; this only floats a one-item-at-a-time suggestion next to the
//! caret. The list box is a child of the script pane, so it moves with it and is disposed with it,
//! and it takes its colours from the same `theme` answers as every other control, light or dark.

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};

use crate::console;
use crate::state::{read, wide};

/// The completion list. -1 until [`create`]; a window handle from then on, for the life of the
/// process, the same bargain the rest of the state makes with the controls it hands Windows.
static LISTBOX: AtomicIsize = AtomicIsize::new(-1);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_word_is_the_run_of_command_chars_that_ends_at_the_caret() {
        assert_eq!(word_before("Get-", 4), "Get-");
        assert_eq!(word_before("abc Get-ChildItem", 8), "Get-");
        assert_eq!(word_before("hello", 5), "hello");
        assert_eq!(word_before("a b c", 5), "c");
        // A space is a boundary, so the run stops at the word the caret sits on; `$` is not a
        // command character, so the word is what follows it.
        assert_eq!(word_before("echo $x", 7), "x");
    }

    #[test]
    fn an_empty_word_completes_to_nothing() {
        assert_eq!(word_before(" ", 1), "");
        assert_eq!(word_before("", 0), "");
        assert_eq!(word_before("x ", 2), "");
    }

    #[test]
    fn a_batch_word_is_offered_when_typed() {
        // No state in a unit test, so the list is the batch vocabulary: IF, and its case.
        assert!(matches("IF").iter().any(|n| n == "IF"));
        assert!(matches("if").iter().any(|n| n.to_lowercase() == "if"));
    }

    #[test]
    fn a_word_nothing_starts_with_is_not_invented() {
        assert!(matches("qqqqqqqq").is_empty());
    }
}

const VK_UP: u32 = 0x26;
const VK_DOWN: u32 = 0x28;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;
const VK_RETURN: u32 = 0x0D;
const VK_TAB: u32 = 0x09;
const VK_ESCAPE: u32 = 0x1B;

/// The list box messages, the ones `console::send_message` has no name for. All are `WM_USER + n`;
/// `WM_USER` is 0x0400, so `LB_GETCURSEL` (the +40 one) is 0x0428 and the others follow from it.
const WM_USER: u32 = 0x0400;
const EM_REPLACESEL: u32 = 0x00B2;
const EM_POSFROMCHAR: u32 = WM_USER + 71;
const LB_ADDSTRING: u32 = WM_USER + 17;
const LB_GETCOUNT: u32 = WM_USER + 26;
const LB_SETCURSEL: u32 = WM_USER + 28;
const LB_GETCURSEL: u32 = WM_USER + 40;
const LB_GETTEXT: u32 = WM_USER + 41;
const LB_RESETCONTENT: u32 = WM_USER + 46;

/// The DOS batch vocabulary. The original ISE's completion only knew PowerShell, but a `.bat`
/// script runs against the same shell and its own commands are not among them, so the list offers
/// both: whatever the session can see, plus the words `cmd.exe` would answer. A batch script that
/// mixes the two - a `for` over `Get-ChildItem` is not rare - finds its words either way.
const BATCH_COMMANDS: &[&str] = &[
    "IF", "ELSE", "FOR", "SET", "SETLOCAL", "ENDLOCAL", "ECHO", "GOTO", "CALL", "REM", "SHIFT",
    "CD", "PUSHD", "POPD", "DIR", "TYPE", "FIND", "FINDSTR", "SORT", "MORE", "COPY", "XCOPY",
    "MOVE", "DEL", "ERASE", "REN", "RENAME", "MKDIR", "MD", "RMDIR", "RD", "CLS", "PAUSE",
    "CHOICE", "TIMEOUT", "TIME", "DATE", "VER", "VERIFY", "PATH", "SETX", "LABEL", "PROMPT",
    "TITLE", "START", "EXIT", "PUSHD", "POP", "SHIFT",
];

#[link(name = "user32")]
extern "system" {
    fn CreateWindowExW(
        ex: u32,
        class: *const u16,
        name: *const u16,
        style: u32,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        parent: *mut c_void,
        menu: *mut c_void,
        instance: *mut c_void,
        params: *mut c_void,
    ) -> *mut c_void;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    fn ShowWindow(hwnd: *mut c_void, how: i32) -> i32;
    fn SetWindowPos(
        hwnd: *mut c_void,
        after: *mut c_void,
        x: i32,
        y: i32,
        cx: i32,
        cy: i32,
        flags: u32,
    ) -> i32;
    fn MapWindowPoints(from: *mut c_void, to: *mut c_void, points: *mut i32, count: u32) -> i32;
}

const WS_CHILD: u32 = 0x0000_0040;
const WS_VSCROLL: u32 = 0x0020_0000;
const LBS_HASSTRINGS: u32 = 0x0000_0004;
const LBS_NOINTEGRALHEIGHT: u32 = 0x0000_0010;
const SW_HIDE: i32 = 0;
const SW_SHOWNOACTIVATE: i32 = 4;
/// The topmost handle: `SetWindowPos` reads a null handle as "keep the z-order", so the list stays
/// on top of its siblings without ever moving the window behind it.
const HWND_TOPMOST: *mut c_void = 1 as *mut c_void;
const SWP_NOZORDER: u32 = 0x0004;

fn listbox() -> *mut c_void {
    LISTBOX.load(Ordering::SeqCst) as *mut c_void
}

fn is_visible() -> bool {
    let lb = listbox();
    !lb.is_null() && unsafe { IsWindowVisible(lb) } != 0
}

/// Creates the list box as a child of the window, hidden. A child of the window rather than of the
/// pane, because the colours a list box is painted in are decided by the window that owns its
/// `WM_CTLCOLORLISTBOX` - and a child of the pane would answer that with the pane, which is a rich
/// edit and answers nothing. Made once from `build_ui`, so it is made with the window and dies
/// with it, and its colours ride the same `theme` answers as the rest of the columns.
pub fn create(parent: *mut c_void) {
    if parent.is_null() || LISTBOX.load(Ordering::SeqCst) != -1 {
        return;
    }
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null_mut());
        let class = wide("LISTBOX");
        let title = wide("");
        let lb = CreateWindowExW(
            0,
            class.as_ptr(),
            title.as_ptr(),
            WS_CHILD | WS_VSCROLL | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT,
            0,
            0,
            260,
            200,
            parent,
            std::ptr::null_mut(),
            instance,
            std::ptr::null_mut(),
        );
        if lb.is_null() {
            return;
        }
        ShowWindow(lb, SW_HIDE);
        LISTBOX.store(lb as isize, Ordering::SeqCst);
    }
}

/// Hides the list. Idempotent, so a key that closes it and a repaint that reopens it cannot argue.
fn hide() {
    let lb = listbox();
    if !lb.is_null() && unsafe { IsWindowVisible(lb) } != 0 {
        unsafe { ShowWindow(lb, SW_HIDE) };
    }
}

/// Everything the session can run: its commands, whatever the panel's list holds, plus the batch
/// words, deduplicated case-insensitively so a name that is both is offered once.
fn vocabulary() -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    let mut out: Vec<String> = Vec::new();
    let mut push = |name: &str| {
        let key = name.to_lowercase();
        if seen.insert(key) {
            out.push(name.to_string());
        }
    };
    if let Some(entries) =
        read(|s| s.commands.store.entries().iter().map(|e| e.name.clone()).collect::<Vec<_>>())
    {
        for name in &entries {
            push(name);
        }
    }
    for word in BATCH_COMMANDS {
        push(word);
    }
    out
}

/// The command characters, the run of letters, digits, `-`, `.` and `_` that ends at `caret`.
fn word_before(text: &str, caret: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let caret = caret.min(chars.len());
    let is_word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_');
    let mut start = caret;
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    chars[start..caret].iter().collect()
}

/// The entries the `prefix` would complete to: those that begin with it first, and when none do,
/// the ones it lands inside of. A cap keeps a one-letter prefix from drawing five hundred rows.
fn matches(prefix: &str) -> Vec<String> {
    let prefix = prefix.to_lowercase();
    let all = vocabulary();
    let by_prefix: Vec<String> = all
        .iter()
        .filter(|n| n.to_lowercase().starts_with(&prefix))
        .take(50)
        .cloned()
        .collect();
    if !by_prefix.is_empty() {
        return by_prefix;
    }
    all.iter()
        .filter(|n| n.to_lowercase().contains(&prefix))
        .take(20)
        .cloned()
        .collect()
}

/// Asked after the script pane's text changed. Recomputes the run the caret sits on and shows the
/// list if that run names something, otherwise keeps it out of the way.
pub fn refresh() {
    let (editor, window) = read(|s| {
        (
            s.editor.handle.hwnd().map(|h| h as *mut c_void),
            s.window.handle.hwnd().map(|h| h as *mut c_void),
        )
    })
    .unwrap_or((None, None));
    let (Some(editor), Some(window)) = (editor, window) else {
        return;
    };
    let (text, caret) = read(|s| (s.editor.text(), s.editor.selection().start as usize))
        .unwrap_or_default();
    let prefix = word_before(&text, caret);
    if prefix.is_empty() {
        hide();
        return;
    }
    let items = matches(&prefix);
    if items.is_empty() {
        hide();
        return;
    }
    show(&items, caret, editor, window);
}

/// Fills the list, parks it under the caret's row and shows it, first entry chosen.
fn show(items: &[String], caret: usize, editor: *mut c_void, window: *mut c_void) {
    let lb = listbox();
    if lb.is_null() {
        return;
    }
    console::send_message(lb, LB_RESETCONTENT, 0, 0);
    for item in items {
        let w = wide(item);
        console::send_message(lb, LB_ADDSTRING, 0, w.as_ptr() as isize);
    }
    console::send_message(lb, LB_SETCURSEL, 0, 0);
    let (x, y) = caret_client(editor, window, caret as i32);
    let height = (items.len().min(20) * 16 + 6) as i32;
    unsafe {
        // Move without showing, then show without taking focus: the editor keeps the caret, which
        // is what makes the arrow keys keep landing in the list rather than the text.
        SetWindowPos(lb, HWND_TOPMOST, x, y, 260, height, SWP_NOZORDER);
        ShowWindow(lb, SW_SHOWNOACTIVATE);
    }
}

/// The caret's pixel position, in the main window's client space: the rich edit's character to a
/// point in *its* client area, mapped out to the main window via `MapWindowPoints`.
fn caret_client(editor: *mut c_void, window: *mut c_void, caret: i32) -> (i32, i32) {
    let mut point = [0i32; 2];
    unsafe {
        console::send_message(editor, EM_POSFROMCHAR, caret as usize, &mut point as *mut i32 as isize);
        MapWindowPoints(editor, window, point.as_mut_ptr(), 1);
    }
    (point[0], point[1] + 2)
}

/// What the script pane's keys mean while the list is up: arrows walk it, the choice keys take it,
/// Escape and any caret move put it away. Returns true when the key was the list's, which is what
/// stops it also reaching the editor underneath.
pub fn on_editor_key(vk: u32) -> bool {
    if !is_visible() {
        return false;
    }
    let lb = listbox();
    match vk {
        VK_UP => {
            nudge_selection(lb, -1);
            true
        }
        VK_DOWN => {
            nudge_selection(lb, 1);
            true
        }
        VK_RETURN | VK_TAB => {
            insert_selected(lb);
            hide();
            true
        }
        VK_ESCAPE | VK_LEFT | VK_RIGHT => {
            hide();
            false
        }
        _ => {
            hide();
            false
        }
    }
}

fn nudge_selection(lb: *mut c_void, step: i32) {
    let count = console::send_message(lb, LB_GETCOUNT, 0, 0) as i32;
    let current = console::send_message(lb, LB_GETCURSEL, 0, 0) as i32;
    if count <= 0 {
        return;
    }
    let base = if current < 0 { 0 } else { current };
    let next = (base + step).clamp(0, count - 1);
    console::send_message(lb, LB_SETCURSEL, next as usize, 0);
}

/// A test-only way to make the list appear without a human typing: the pane is given a short
/// line that ends in a command word, the caret parked after it, and the list asked to build. Gated
/// behind the debug switch so it is a probe a harness reaches, not a menu a user would find.
pub fn debug_demo() {
    let snippet = "Get-ChildItem -Path 'M:\\' | Out-Null\nGet-";
    let len = snippet.chars().count() as u32;
    read(|s| {
        s.editor.set_text(snippet);
        s.editor.set_selection(len..len);
    });
    crate::docs::repaint_editor();
    refresh();
    crate::state::log_line(&format!(
        "completion demo: {} matches for the typed word",
        matches("Get-").len()
    ));
}

/// Takes the chosen entry and drops it under the caret in place of the run it completed.
fn insert_selected(lb: *mut c_void) {
    let index = console::send_message(lb, LB_GETCURSEL, 0, 0) as i32;
    if index < 0 {
        return;
    }
        let mut buffer = vec![0u16; 128];
        let n = console::send_message(lb, LB_GETTEXT, index as usize, buffer.as_mut_ptr() as isize) as usize;
        let entry = String::from_utf16_lossy(&buffer[..n.max(1).min(buffer.len() - 1)]);
        if entry.is_empty() {
            return;
        }
        let (editor_opt, caret) = read(|s| {
            (
                s.editor.handle.hwnd().map(|h| h as *mut c_void),
                s.editor.selection().start as i32,
            )
        })
        .unwrap_or((None, 0));
        let Some(editor) = editor_opt else {
            return;
        };
        let start = {
            let text = read(|s| s.editor.text()).unwrap_or_default();
            let word = word_before(&text, caret.max(0) as usize);
            caret - word.chars().count() as i32
        };
        // Replace the run with the choice. The run's start to the caret is the selection, and
        // `EM_REPLACESEL` puts the choice in its place.
        let editor_view = crate::console::ConsoleView::new(editor);
        editor_view.select(start, caret);
        let wide_entry = wide(&entry);
        console::send_message(editor, EM_REPLACESEL, 1, wide_entry.as_ptr() as isize);
        editor_view.select(start + entry.chars().count() as i32, start + entry.chars().count() as i32);
    crate::docs::repaint_editor();
}
