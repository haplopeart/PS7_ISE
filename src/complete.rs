//! Command completion for the script pane: instant, context-aware intellisense powered by
//! PowerShell's own `TabExpansion2` engine, offering cmdlets, parameters, variables, and paths
//! as you type.

use std::ffi::c_void;
use std::sync::atomic::{AtomicIsize, Ordering};

use crate::console;
use crate::state::{read, write, wide};

static LISTBOX: AtomicIsize = AtomicIsize::new(-1);

const VK_UP: u32 = 0x26;
const VK_DOWN: u32 = 0x28;
const VK_LEFT: u32 = 0x25;
const VK_RIGHT: u32 = 0x27;
const VK_RETURN: u32 = 0x0D;
const VK_TAB: u32 = 0x09;
const VK_ESCAPE: u32 = 0x1B;

const WM_USER: u32 = 0x0400;
const EM_REPLACESEL: u32 = 0x00B2;
const EM_POSFROMCHAR: u32 = WM_USER + 71;
const LB_ADDSTRING: u32 = WM_USER + 17;
const LB_GETCOUNT: u32 = WM_USER + 26;
const LB_SETCURSEL: u32 = WM_USER + 28;
const LB_GETCURSEL: u32 = WM_USER + 40;
const LB_GETTEXT: u32 = WM_USER + 41;
const LB_RESETCONTENT: u32 = WM_USER + 46;

const BATCH_COMMANDS: &[&str] = &[
    "IF", "ELSE", "FOR", "SET", "SETLOCAL", "ENDLOCAL", "ECHO", "GOTO", "CALL", "REM", "SHIFT",
    "CD", "PUSHD", "POPD", "DIR", "TYPE", "FIND", "FINDSTR", "SORT", "MORE", "COPY", "XCOPY",
    "MOVE", "DEL", "ERASE", "REN", "RENAME", "MKDIR", "MD", "RMDIR", "RD", "CLS", "PAUSE",
    "CHOICE", "TIMEOUT", "TIME", "DATE", "VER", "VERIFY", "PATH", "SETX", "LABEL", "PROMPT",
    "TITLE", "START", "EXIT", "PUSHD", "POP", "SHIFT",
];

#[link(name = "user32")]
extern "system" {
    fn CreateWindowExW(ex: u32, class: *const u16, name: *const u16, style: u32, x: i32, y: i32, w: i32, h: i32,
        parent: *mut c_void, menu: *mut c_void, instance: *mut c_void, params: *mut c_void) -> *mut c_void;
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
    fn IsWindowVisible(hwnd: *mut c_void) -> i32;
    fn ShowWindow(hwnd: *mut c_void, how: i32) -> i32;
    fn SetWindowPos(hwnd: *mut c_void, after: *mut c_void, x: i32, y: i32, cx: i32, cy: i32, flags: u32) -> i32;
    fn MapWindowPoints(from: *mut c_void, to: *mut c_void, points: *mut i32, count: u32) -> i32;
}

const WS_CHILD: u32 = 0x0000_0040;
const WS_VSCROLL: u32 = 0x0020_0000;
const LBS_HASSTRINGS: u32 = 0x0000_0004;
const LBS_NOINTEGRALHEIGHT: u32 = 0x0000_0010;
const SW_HIDE: i32 = 0;
const SW_SHOWNOACTIVATE: i32 = 4;
const HWND_TOPMOST: *mut c_void = 1 as *mut c_void;
const SWP_NOZORDER: u32 = 0x0004;

fn listbox() -> *mut c_void {
    LISTBOX.load(Ordering::SeqCst) as *mut c_void
}

fn is_visible() -> bool {
    let lb = listbox();
    !lb.is_null() && unsafe { IsWindowVisible(lb) } != 0
}

pub fn create(parent: *mut c_void) {
    if parent.is_null() || LISTBOX.load(Ordering::SeqCst) != -1 {
        return;
    }
    unsafe {
        let instance = GetModuleHandleW(std::ptr::null_mut());
        let class = wide("LISTBOX");
        let title = wide("");
        let lb = CreateWindowExW(
            0, class.as_ptr(), title.as_ptr(),
            WS_CHILD | WS_VSCROLL | LBS_HASSTRINGS | LBS_NOINTEGRALHEIGHT,
            0, 0, 280, 200, parent, std::ptr::null_mut(), instance, std::ptr::null_mut(),
        );
        if lb.is_null() { return; }
        ShowWindow(lb, SW_HIDE);
        LISTBOX.store(lb as isize, Ordering::SeqCst);
    }
}

fn hide() {
    let lb = listbox();
    if !lb.is_null() && unsafe { IsWindowVisible(lb) } != 0 {
        unsafe { ShowWindow(lb, SW_HIDE) };
    }
}

/// Asks the engine for context-aware completions (TabExpansion2) for the current cursor position.
fn fetch_suggestions(text: &str, caret: usize) -> Vec<String> {
    // If the shell is busy, it *might* be unable to complete, but let's try anyway.
    // PowerShell's TabExpansion2 usually runs fine while a command is running, but
    // completion queries are sent over the same pipe as output.
    
    // Split text into lines and find caret line/column
    let text_chars: Vec<char> = text.chars().collect();
    let caret = caret.min(text_chars.len());
    let line_start = text_chars[..caret].iter().rposition(|&c| c == '\n').map(|idx| idx + 1).unwrap_or(0);
    let line: String = text_chars[line_start..caret].iter().collect();
    let column = line.chars().count();

    // Query the real PowerShell engine TabExpansion2
    let mut items = write(|s| {
        match s.engine.as_mut() {
            Some(e) => e.completions(&line, column),
            None => Vec::new(),
        }
    }).unwrap_or_default();

    // If no engine completions, try matching DOS batch commands if we're at the start of a line
    if items.is_empty() && column > 1 {
        let word = word_before_caret(&line).to_lowercase();
        if !word.is_empty() {
            items = BATCH_COMMANDS.iter()
                .filter(|n| n.to_lowercase().starts_with(&word))
                .take(30)
                .map(|n| n.to_string())
                .collect();
        }
    }

    items
}

fn word_before_caret(line_before: &str) -> String {
    let chars: Vec<char> = line_before.chars().collect();
    let is_word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '.' | '_');
    let mut start = chars.len();
    while start > 0 && is_word(chars[start - 1]) {
        start -= 1;
    }
    chars[start..].iter().collect()
}

pub fn refresh() {
    let (editor, window, text, caret) = match read(|s| {
        (
            s.editor.handle.hwnd().map(|h| h as *mut c_void),
            s.window.handle.hwnd().map(|h| h as *mut c_void),
            s.editor.text(),
            s.editor.selection().start as usize,
        )
    }) {
        Some((Some(e), Some(w), t, c)) => (e, w, t, c),
        _ => return,
    };

    // Only query if the word before caret is at least 2 chars or starts with '-' (parameter)
    let text_chars: Vec<char> = text.chars().collect();
    let c = caret.min(text_chars.len());
    let line_start = text_chars[..c].iter().rposition(|&c| c == '\n').map(|idx| idx + 1).unwrap_or(0);
    let line_before: String = text_chars[line_start..c].iter().collect();
    let word = word_before_caret(&line_before);

    if word.is_empty() || (word.len() < 2 && !word.starts_with('-')) {
        hide();
        return;
    }

    let items = fetch_suggestions(&text, caret);
    if items.is_empty() {
        hide();
        return;
    }
    show(&items, caret, editor, window);
}

fn show(items: &[String], caret: usize, editor: *mut c_void, window: *mut c_void) {
    let lb = listbox();
    if lb.is_null() { return; }
    
    console::send_message(lb, LB_RESETCONTENT, 0, 0);
    for item in items {
        let w = wide(item);
        console::send_message(lb, LB_ADDSTRING, 0, w.as_ptr() as isize);
    }
    console::send_message(lb, LB_SETCURSEL, 0, 0);

    let (x, y) = caret_client(editor, window, caret as i32);
    let height = (items.len().min(12) * 18 + 6) as i32;
    unsafe {
        SetWindowPos(lb, HWND_TOPMOST, x, y, 280, height, SWP_NOZORDER);
        ShowWindow(lb, SW_SHOWNOACTIVATE);
    }
}

fn caret_client(editor: *mut c_void, window: *mut c_void, caret: i32) -> (i32, i32) {
    let mut point = [0i32; 2];
    unsafe {
        console::send_message(editor, EM_POSFROMCHAR, caret as usize, &mut point as *mut i32 as isize);
        MapWindowPoints(editor, window, point.as_mut_ptr(), 1);
    }
    (point[0], point[1] + 20)
}

pub fn on_editor_key(vk: u32) -> bool {
    if !is_visible() { return false; }
    let lb = listbox();
    match vk {
        VK_UP => { nudge_selection(lb, -1); true }
        VK_DOWN => { nudge_selection(lb, 1); true }
        VK_RETURN | VK_TAB => { insert_selected(lb); hide(); true }
        VK_ESCAPE | VK_LEFT | VK_RIGHT => { hide(); false }
        _ => { hide(); false }
    }
}

fn nudge_selection(lb: *mut c_void, step: i32) {
    let count = console::send_message(lb, LB_GETCOUNT, 0, 0) as i32;
    let current = console::send_message(lb, LB_GETCURSEL, 0, 0) as i32;
    if count <= 0 { return; }
    let base = if current < 0 { 0 } else { current };
    let next = (base + step).clamp(0, count - 1);
    console::send_message(lb, LB_SETCURSEL, next as usize, 0);
}

fn insert_selected(lb: *mut c_void) {
    let index = console::send_message(lb, LB_GETCURSEL, 0, 0) as i32;
    if index < 0 { return; }
    let mut buffer = vec![0u16; 128];
    let n = console::send_message(lb, LB_GETTEXT, index as usize, buffer.as_mut_ptr() as isize) as usize;
    let entry = String::from_utf16_lossy(&buffer[..n.max(1).min(buffer.len() - 1)]);
    if entry.is_empty() { return; }

    let (editor, caret, text) = match read(|s| {
        (
            s.editor.handle.hwnd().map(|h| h as *mut c_void),
            s.editor.selection().start as i32,
            s.editor.text()
        )
    }) {
        Some((Some(e), c, t)) => (e, c, t),
        _ => return,
    };

    let start = {
        let text_chars: Vec<char> = text.chars().collect();
        let c = (caret.max(0) as usize).min(text_chars.len());
        let line_start = text_chars[..c].iter().rposition(|&c| c == '\n').map(|idx| idx + 1).unwrap_or(0);
        let line_before: String = text_chars[line_start..c].iter().collect();
        let word = word_before_caret(&line_before);
        caret - word.chars().count() as i32
    };

    let editor_view = crate::console::ConsoleView::new(editor);
    editor_view.select(start, caret);
    let wide_entry = wide(&entry);
    console::send_message(editor, EM_REPLACESEL, 1, wide_entry.as_ptr() as isize);
    editor_view.select(start + entry.chars().count() as i32, start + entry.chars().count() as i32);
    crate::docs::repaint_editor();
}

pub fn debug_demo() {
    let snippet = "Get-Process -";
    let len = snippet.chars().count() as u32;
    read(|s| {
        s.editor.set_text(snippet);
        s.editor.set_selection(len..len);
    });
    crate::docs::repaint_editor();
    refresh();
    let count = fetch_suggestions(snippet, len as usize).len();
    crate::state::log_line(&format!("completion demo: {} matches shown", count));
}
