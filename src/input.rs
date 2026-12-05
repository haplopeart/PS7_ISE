//! Keyboard behaviour of the console pane: input, history, completion, interrupt,
//! and running the script pane.
//!
//! All live text lives inside `AppState.draft`. The control itself only receives a
//! full WM_SETTEXT refresh once per pump tick via [`state::sync_console`].

use crate::state::{
    beep, console_len, console_write, read, utf16_prefix_bytes, utf16_units_before_bytes, write,
};

pub const CONSOLE_FG: [u8; 3] = [0xCC, 0xCC, 0xCC];
pub const DIM_FG: [u8; 3] = [0x9B, 0x9B, 0x9B];

fn is_boundary(c: char) -> bool {
    c.is_whitespace() || matches!(c, ';' | '|' | ',' | '(' | ')' | '{' | '}' | '&' | '=' | '@')
}

/// The line currently being typed plus the caret column inside it.
fn current_line() -> (i32, String, usize) {
    read(|s| {
        let prompt_start = s.prompt_start;
        let first_line: String = s.draft.lines().next().unwrap_or("").to_string();
        let col = s.draft_caret.min(first_line.chars().count());
        (prompt_start, first_line, col)
    })
    .unwrap_or((0, String::new(), 0))
}

/// Sets the draft to `text` and moves the caret to its end.
fn replace_input(text: &str) {
    let chars = text.chars().count();
    write(|s| {
        s.draft = text.to_string();
        s.draft_caret = chars;
    });
    crate::state::sync_console();
}

/// Replaces the UTF-16 code-point range `[start, end)` inside the draft with `text`,
/// moving the caret to after the inserted text.
pub fn replace_range(start: usize, end: usize, text: &str) {
    write(|s| {
        let d = &s.draft;
        let u16_total = d.encode_utf16().count();
        let u16_start = start.min(u16_total);
        let u16_end = end.min(u16_total);
        let byte_start = utf16_prefix_bytes(d, u16_start);
        let byte_end = utf16_prefix_bytes(d, u16_end);
        let before = &d[..byte_start];
        let after = &d[byte_end..];
        s.draft = format!("{}{}{}", before, text, after);
        s.draft_caret = u16_start + text.chars().count();
    });
    crate::state::sync_console();
}

/// Locks the input line and queues each non-empty line for the shell.
fn hand_to_shell(lines: &[String]) {
    // Read before the flag is cleared below: a password is not a command to remember.
    let remember = read(|s| !s.masked).unwrap_or(true);
    write(|s| {
        s.input_open = false;
        s.masked = false;
        s.candidates.clear();
        s.candidate_pos = 0;
        s.last_completion = None;
        s.draft.clear();
        s.draft_caret = 0;
    });
    crate::state::sync_console();
    for line in lines {
        write(|s| {
            if remember
                && !line.trim().is_empty()
                && s.history.last().map(|last| last != line).unwrap_or(true)
            {
                s.history.push(line.clone());
                // A day at the prompt is thousands of lines, and a long session holds every one of
                // them next to the completion candidates built from it. Nobody scrolls back that
                // far, so the oldest go: the position is set from the length below, so a line
                // dropped from the front cannot leave the recall cursor past the end.
                const MAX_HISTORY: usize = 500;
                if s.history.len() > MAX_HISTORY {
                    s.history.remove(0);
                }
            }
            s.history_pos = s.history.len();
        });
        write(|s| {
            if let Some(engine) = s.engine.as_mut() {
                engine.execute(line);
            }
        });
    }
}

pub fn submit_input() {
    if !read(|s| s.input_open).unwrap_or(false) {
        beep();
        return;
    }
    let (raw, masked) = read(|s| (s.draft.clone(), s.masked)).unwrap_or_default();

    let mut lines: Vec<String> = raw.split('\n').filter(|l| !l.is_empty()).map(str::to_string).collect();
    if lines.is_empty() {
        lines.push(String::new());
    }

    // The line that was just typed becomes scroll-back here, in this one place. The control shows
    // the buffer plus the draft and the draft is cleared a line below, so without this the command
    // vanished from the pane the moment Enter was pressed: an exchange of nothing but prompts,
    // with no record of what was run. A masked line is echoed as the stars that were on the screen
    // and never as the words behind them, because this buffer is the scroll-back a copy from the
    // pane reads and a session's worth of text that outlives the prompt.
    let echo = if masked {
        "*".repeat(raw.encode_utf16().count())
    } else {
        raw.clone()
    };
    // The Enter key belongs to the shell, so the control never receives its line break; this is
    // the only newline the submitted line gets.
    console_write(
        &format!("{}\n", echo.trim_end_matches(['\r', '\n'])),
        CONSOLE_FG,
    );
    hand_to_shell(&lines);
}

pub fn recall_history(up: bool) {
    if !read(|s| s.input_open).unwrap_or(false) {
        beep();
        return;
    }
    let _ = current_line();
    let index = write(|s| {
        if s.draft.is_empty() {
            s.draft = s
                .console_view
                .as_ref()
                .map(|v| v.text_from(s.prompt_start))
                .unwrap_or_default();
        }
        if up {
            if s.history_pos > 0 { s.history_pos -= 1; }
        } else if s.history_pos < s.history.len() {
            s.history_pos += 1;
        }
        s.history_pos
    })
    .unwrap_or(0);

    let total = read(|s| s.history.len()).unwrap_or(0);
    let text = if index >= total {
        read(|s| s.draft.clone()).unwrap_or_default()
    } else {
        read(|s| s.history.get(index).cloned().unwrap_or_default()).unwrap_or_default()
    };
    let text = text.lines().next().unwrap_or("").to_string();
    replace_input(&text);
}

pub fn clear_line() {
    replace_input("");
}

pub fn stop_execution() {
    // Ctrl+C usually means stop what is running. While a breakpoint is holding the script there
    // is nothing running to interrupt — the interrupt would only reach a shell that was busy —
    // and what the user wants is out, which is the debugger's `q`.
    if read(|s| {
        s.engine
            .as_ref()
            .map(|engine| engine.is_stopped())
            .unwrap_or(false)
    })
    .unwrap_or(false)
    {
        write(|s| {
            if let Some(engine) = s.engine.as_mut() {
                engine.debug_resume("q");
            }
        });
        console_write("^C\n", DIM_FG);
        return;
    }

    write(|s| {
        if let Some(engine) = s.engine.as_mut() {
            engine.stop();
        }
    });
    console_write("^C\n", DIM_FG);
}

fn common_prefix(items: &[String]) -> String {
    let Some(first) = items.first() else { return String::new(); };
    let chars: Vec<char> = first.chars().collect();
    let mut len = chars.len();
    for item in items.iter().skip(1) {
        let other: Vec<char> = item.chars().collect();
        let mut i = 0;
        while i < len && i < other.len() && chars[i] == other[i] { i += 1; }
        len = i;
    }
    chars[..len].iter().collect()
}

/// The token the caret sits in, as (absolute control offset start, absolute end, text).
fn token_at_caret() -> (i32, i32, String) {
    read(|s| {
        let prompt_start = s.prompt_start;
        let draft = &s.draft;
        let byte_off = utf16_prefix_bytes(draft, s.draft_caret);
        let u16_at = utf16_units_before_bytes(draft, byte_off);
        let units: Vec<u16> = draft.encode_utf16().collect();
        let at = u16_at.min(units.len());

        let boundary = |c: u16| -> bool {
            is_boundary(char::from_u32(c as u32).unwrap_or(' '))
        };

        let mut start = at;
        while start > 0 && !boundary(units[start - 1]) { start -= 1; }
        let mut end = at;
        while end < units.len() && !boundary(units[end]) { end += 1; }
        let text = String::from_utf16_lossy(&units[start..end]);
        (prompt_start + start as i32, prompt_start + end as i32, text)
    })
    .unwrap_or((0, 0, String::new()))
}

/// Tab: completes the token under the caret. Repeating Tab cycles through the matches.
pub fn complete() {
    if !read(|s| s.input_open).unwrap_or(false) {
        beep();
        return;
    }
    // Tab asks the shell to expand the line, which sends a second copy of it over the pipe and
    // into whatever completion history the shell keeps. For a password that is the secret handed
    // to a second place for no benefit: there is nothing to complete on a line nobody is meant to
    // read back.
    if read(|s| s.masked).unwrap_or(false) {
        return;
    }

    let previous = read(|s| s.last_completion.clone()).unwrap_or_default();
    let candidates = read(|s| s.candidates.clone()).unwrap_or_default();
    let reuse = previous.as_deref() == Some(token_at_caret().2.as_str()) && !candidates.is_empty();
    if reuse { cycle_candidate(); return; }

    let buffer = read(|s| s.draft.clone()).unwrap_or_default();
    let buffer = buffer.lines().next().unwrap_or("").to_string();
    let (_tok_abs_start, tok_abs_end, token) = token_at_caret();
    let buf_len = console_len();
    let caret_col = (tok_abs_end - buf_len).max(0) as usize;

    let items = write(|s| match s.engine.as_mut() {
        Some(engine) => engine.completions(&buffer, caret_col),
        None => Vec::new(),
    }).unwrap_or_default();

    if items.is_empty() { beep(); return; }

    let prefix = common_prefix(&items);
    let (insert, pos) = if prefix.len() > token.len() {
        (prefix, usize::MAX)
    } else {
        (items[0].clone(), 0)
    };

    let (tok_abs_start, tok_abs_end, _) = token_at_caret();
    let u16_start = (tok_abs_start - buf_len).max(0) as usize;
    let u16_end = (tok_abs_end - buf_len).max(0) as usize;
    replace_range(u16_start, u16_end, &insert);
    write(|s| {
        s.candidates = items;
        s.candidate_pos = pos;
        s.last_completion = Some(token);
    });
}

fn cycle_candidate() {
    let (items, next) = write(|s| {
        if s.candidates.is_empty() { return (Vec::new(), 0); }
        s.candidate_pos = (s.candidate_pos + 1) % s.candidates.len();
        (s.candidates.clone(), s.candidate_pos)
    }).unwrap_or((Vec::new(), 0));

    let Some(text) = items.get(next) else { return; };
    let (start, end, _) = token_at_caret();
    let buf_len = console_len();
    let u16_start = (start - buf_len).max(0) as usize;
    let u16_end = (end - buf_len).max(0) as usize;
    replace_range(u16_start, u16_end, text);
}

pub fn control_c() {
    let has_selection = read(|s| {
        s.console_view.as_ref().map(|view| {
            let sel = view.selection();
            sel.start != sel.end
        }).unwrap_or(false)
    }).unwrap_or(false);

    if has_selection {
        copy_selection(); return;
    }

    if read(|s| s.busy).unwrap_or(false) {
        stop_execution();
    } else {
        clear_line();
        console_write("^C", DIM_FG);
    }
}

/// What a right click on the console pane means: the highlighted text goes to the clipboard, and
/// when nothing is highlighted, the clipboard comes back the other way into the prompt.
///
/// Two verbs on one button rather than a menu, which is what a console has always done and what
/// this pane can actually honour. A Cut/Copy/Paste menu would be the honest interface, but the
/// pane is not a normal edit control — its text lives in memory here and is rewritten after every
/// run, and the standard write messages do nothing to it — so a menu item for each verb would
/// have to be wired to this module one way or another anyway.
///
/// Paste goes through the same path as typing, so it lands in the command being written rather
/// than somewhere in the transcript above it, and a right click during a run does nothing at all,
/// because there is no prompt to put anything into.
pub fn console_right_click() {
    let has_selection = read(|s| {
        s.console_view
            .as_ref()
            .map(|view| {
                let sel = view.selection();
                sel.start != sel.end
            })
            .unwrap_or(false)
    })
    .unwrap_or(false);

    if has_selection {
        copy_selection();
    } else {
        paste();
    }

    if crate::state::debug_enabled() {
        // Which of the two verbs the click chose is the whole of what this function decides, and
        // neither the clipboard nor the pane's text can be read from a test process, so the log
        // is where a test looks. See also `editor_right_click`.
        crate::state::log_line(&format!(
            "right click console: {}",
            if has_selection { "copy" } else { "paste" }
        ));
    }
}

/// The same two verbs for the script pane. This one *is* a Rich Edit control, so it is the two
/// messages the control answers by itself — `WM_COPY` when something is highlighted, `WM_PASTE`
/// when nothing is — rather than code here moving text about. Using the control's own messages is
/// what keeps its undo history sane: text this window inserted on the user's behalf is one undo
/// step they never asked for, and pasting is something they will want to take back.
pub fn editor_right_click() {
    let Some((hwnd, selected)) = read(|s| {
        let hwnd = s.editor.handle.hwnd()?;
        let sel = s.editor.selection();
        Some((hwnd, sel.start != sel.end))
    })
    .flatten() else {
        return;
    };

    let message = if selected {
        crate::console::WM_COPY
    } else {
        crate::console::WM_PASTE
    };
    crate::console::send_message(hwnd as *mut std::ffi::c_void, message, 0, 0);

    if crate::state::debug_enabled() {
        // The message is what the control was told and the log is what a test can read: a Rich
        // Edit's contents are not readable from another process, and which of its two messages
        // went in is the entire decision this function makes.
        crate::state::log_line(&format!(
            "right click editor: {}",
            if selected { "copy" } else { "paste" }
        ));
    }
}

/// Copies the console pane's selection, if it has one. An empty selection leaves the clipboard
/// alone rather than clearing it, because a right click that loses what was copied an hour ago is
/// a right click the user did not ask for.
///
/// The control does the copying. `WM_COPY` takes the highlighted range and puts it on the clipboard,
/// so the range and the text come from the same place. Slicing a string here instead could not work:
/// a selection's offsets count a line break as one character, while the text read back out of this
/// control spells every break `\r\n` - two - so a copy arrived from the lines above what was
/// highlighted and stopped short of the end of it, one character for every line the selection
/// crossed. Measured with `harness\test_console_copy.ps1`: selecting the last seventeen characters of
/// a 256-character document (261 units when read back, five line breaks) handed over the end of the
/// prompt line instead.
pub fn copy_selection() {
    let Some(hwnd) = read(|s| s.console_view.as_ref().map(|v| v.hwnd())).flatten() else {
        return;
    };
    let view = crate::console::ConsoleView::new(hwnd);
    let sel = view.selection();
    if sel.start == sel.end {
        return;
    }
    crate::console::send_message(hwnd, crate::console::WM_COPY, 0, 0);
}

/// Opens the clipboard, retrying for about a tenth of a second before giving up.
///
/// `OpenClipboard` fails while another process still owns the clipboard, which is the normal
/// state a moment after something was copied in another window. That is a condition to wait out,
/// not a reason to do nothing: a right click that silently pastes nothing looks exactly like a
/// clipboard with nothing on it, and this window lost a paste in its own test that way.
fn clipboard_open() -> bool {
    use std::ffi::c_void;
    #[link(name = "user32")] extern "system" {
        fn OpenClipboard(hwnd: *mut c_void) -> i32;
    }
    for _ in 0..8 {
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(15));
    }
    false
}

/// Puts text on the clipboard as Unicode text. Also used by the Commands column's Copy
/// button, which is the one place a command line leaves this program without being run.
pub fn write_clipboard(text: &str) {
    use std::ffi::c_void;
    #[link(name = "user32")] extern "system" {
        fn EmptyClipboard() -> i32;
        fn CloseClipboard() -> i32;
        fn SetClipboardData(format: u32, data: *mut c_void) -> *mut c_void;
    }
    #[link(name = "kernel32")] extern "system" {
        fn GlobalAlloc(flags: u32, bytes: usize) -> *mut c_void;
        fn GlobalLock(handle: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(handle: *mut c_void) -> i32;
    }
    const CF_UNICODE_TEXT: u32 = 13;
    const GMEM_MOVEABLE: u32 = 0x2;
    let units: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    let bytes = units.len() * 2;
    if !clipboard_open() {
        if crate::state::debug_enabled() {
            crate::state::log_line("clipboard: busy, the selection was not copied");
        }
        return;
    }
    unsafe {
        EmptyClipboard();
        let handle = GlobalAlloc(GMEM_MOVEABLE, bytes);
        if !handle.is_null() {
            let dst = GlobalLock(handle);
            if !dst.is_null() {
                std::ptr::copy_nonoverlapping(units.as_ptr() as *const u8, dst as *mut u8, bytes);
                GlobalUnlock(handle);
                SetClipboardData(CF_UNICODE_TEXT, handle);
            }
        }
        CloseClipboard();
    }
}

pub fn clear_console() {
    crate::state::console_reset();
    write(|s| {
        s.draft.clear();
        s.draft_caret = 0;
    });
    crate::state::sync_console();
    // The prompt was part of the text that just went away, so have the shell print it
    // again rather than leaving an empty pane to type into.
    write(|s| {
        if let Some(engine) = s.engine.as_mut() {
            engine.redraw_prompt();
        }
    });
}

// ------------------------------------------------------------------ keystrokes

fn insert_typed(text: &str) {
    let before = text.chars().count();
    write(|s| {
        let caret = s.draft_caret.min(s.draft.chars().count());
        s.draft.insert_str(caret, text);
        s.draft_caret = caret + before;
    });
    crate::state::sync_console();
}

fn caret_pos() -> i32 {
    read(|s| s.prompt_start + s.draft_caret as i32).unwrap_or(0)
}

pub fn on_char(ch: char) -> bool {
    if !read(|s| s.input_open).unwrap_or(false) { return true; }

    match ch {
        '\r' | '\n' => { submit_input(); true }
        '\t' => { complete(); true }
        '\u{1b}' => { clear_line(); true }
        '\u{3}' => { control_c(); true }
        '\u{8}' => {
            let buf_len = console_len();
            if caret_pos() > buf_len {
                write(|s| {
                    if s.draft_caret > 0 {
                        let idx = s.draft_caret - 1;
                        let byte_idx = utf16_prefix_bytes(&s.draft, idx);
                        // String::remove takes a byte index and drops the whole Unicode
                        // scalar value that starts there.
                        s.draft.remove(byte_idx);
                        s.draft_caret -= 1;
                    } else {
                        beep();
                    }
                });
                crate::state::sync_console();
                true
            } else {
                beep();
                true
            }
        }
        '\u{7f}' => { delete_word_back(); true }
        c if c.is_control() => {
            match c { 'v' => paste(), 'l' => clear_console(), _ => {} }
            true
        }
        c => { insert_typed(&c.to_string()); true }
    }
}

fn delete_word_back() {
    let buf_len = console_len();
    if caret_pos() <= buf_len { beep(); return; }
    let draft_caret = read(|s| s.draft_caret).unwrap_or(0);
    if draft_caret == 0 { return; }
    let draft = read(|s| s.draft.clone()).unwrap_or_default();
    let byte_off = utf16_prefix_bytes(&draft, draft_caret);
    // Walk back past whitespace, then past word chars.
    let mut at = byte_off;
    while at > 0 {
        let prev = draft.chars().nth(at.saturating_sub(1)).unwrap_or(' ');
        if !is_boundary_char(prev) { break; }
        at -= 1;
    }
    while at > 0 {
        let prev = draft.chars().nth(at.saturating_sub(1)).unwrap_or(' ');
        if is_boundary_char(prev) { break; }
        at -= 1;
    }
    let new_caret = utf16_units_before_bytes(&draft, at);
    write(|s| {
        s.draft.drain(at..byte_off);
        s.draft_caret = new_caret;
    });
    crate::state::sync_console();
}

fn is_boundary_char(c: char) -> bool {
    is_boundary(c)
}

pub fn on_keydown(vk: u32) -> bool {
    use crate::console::{ctrl_pressed, shift_pressed};

    if ctrl_pressed() {
        match vk {
            VK_C => { control_c(); return true; }
            VK_V => { paste(); return true; }
            VK_A => {
                // What pwsh's own console does: jump to the start of the line without
                // touching the scroll-back, which a real "select all" would.
                write(|s| { s.draft_caret = 0; });
                crate::state::sync_console();
                return true;
            }
            _ => return false,
        }
    }

    if !read(|s| s.input_open).unwrap_or(false) {
        return matches!(vk, VK_PRIOR | VK_NEXT | VK_UP | VK_DOWN);
    }

    match vk {
        VK_UP | VK_DOWN => {
            recall_history(vk == VK_UP);
            true
        }
        VK_LEFT => {
            if shift_pressed() { false }
            else {
                write(|s| {
                    if s.draft_caret > 0 {
                        s.draft_caret -= 1;
                    } else {
                        beep();
                    }
                });
                crate::state::sync_console();
                true
            }
        }
        VK_RIGHT => {
            let max = read(|s| s.draft.chars().count()).unwrap_or(0);
            write(|s| {
                if s.draft_caret < max {
                    s.draft_caret += 1;
                }
            });
            crate::state::sync_console();
            true
        }
        VK_HOME => {
            write(|s| { s.draft_caret = 0; });
            crate::state::sync_console();
            true
        }
        VK_END => {
            let max = read(|s| s.draft.chars().count()).unwrap_or(0);
            write(|s| { s.draft_caret = max; });
            crate::state::sync_console();
            true
        }
        VK_DELETE => {
            let max = read(|s| s.draft.chars().count()).unwrap_or(0);
            write(|s| {
                if s.draft_caret >= max {
                    beep();
                } else {
                    let idx = s.draft_caret;
                    s.draft.remove(idx);
                }
            });
            crate::state::sync_console();
            true
        }
        VK_BACK => {
            // Backspace is never swallowed by the RichEdit default here: its WM_CHAR still
            // reaches `on_char`, which edits `draft` only inside the draft area and beeps at
            // the prompt boundary. Returning true stops the control's own deletion from running
            // first and eating the prompt text or banner behind it.
            true
        }
        VK_PRIOR | VK_NEXT => false,
        _ => false,
    }
}

pub fn paste() {
    // Both refusals are written down, because from outside the window a paste that did nothing
    // looks exactly like a paste that has not arrived yet: the pane shows no text either way, and
    // its text cannot be read from another process to find out which.
    if !read(|s| s.input_open).unwrap_or(false) {
        if crate::state::debug_enabled() {
            crate::state::log_line("paste: refused, the prompt is not open");
        }
        return;
    }
    let text = match read_clipboard() {
        None => {
            if crate::state::debug_enabled() {
                crate::state::log_line("paste: refused, the clipboard is busy");
            }
            return;
        }
        Some(text) if text.is_empty() => {
            if crate::state::debug_enabled() {
                crate::state::log_line("paste: refused, the clipboard holds no text");
            }
            return;
        }
        Some(text) => text,
    };
    let text = text.replace('\r', "");
    if !text.contains('\n') {
        insert_typed(&text); return;
    }
    let mut lines: Vec<String> = text.split('\n').map(|l| l.to_string()).collect();
    while lines.last().map(|l| l.is_empty()).unwrap_or(false) { lines.pop(); }
    let (Some(last), rest) = (lines.pop(), lines) else { return; };
    for line in rest {
        insert_typed(&line);
        submit_input();
    }
    insert_typed(&last);
}

/// The clipboard's text, or `None` when the clipboard could not be read at all.
///
/// The two are not the same answer and must not be reported as one: `None` is another process
/// still holding the clipboard, which a moment later will not be, while an empty string is the
/// clipboard genuinely having nothing text-shaped on it.
fn read_clipboard() -> Option<String> {
    use std::ffi::c_void;
    #[link(name = "user32")] extern "system" {
        fn CloseClipboard() -> i32;
        fn IsClipboardFormatAvailable(format: u32) -> i32;
        fn GetClipboardData(format: u32) -> *mut c_void;
    }
    #[link(name = "kernel32")] extern "system" {
        fn GlobalLock(handle: *mut c_void) -> *mut c_void;
        fn GlobalUnlock(handle: *mut c_void) -> i32;
    }
    const CF_UNICODE_TEXT: u32 = 13;
    if !clipboard_open() {
        return None;
    }
    let result = unsafe {
        let mut text = String::new();
        if IsClipboardFormatAvailable(CF_UNICODE_TEXT) != 0 {
            let handle = GetClipboardData(CF_UNICODE_TEXT);
            if !handle.is_null() {
                let ptr = GlobalLock(handle) as *const u16;
                if !ptr.is_null() {
                    let mut len = 0usize;
                    while *ptr.add(len) != 0 {
                        len += 1;
                    }
                    text = String::from_utf16_lossy(std::slice::from_raw_parts(ptr, len));
                    GlobalUnlock(handle);
                }
            }
        }
        CloseClipboard();
        text
    };
    Some(result)
}

pub const VK_C: u32 = 0x43;
pub const VK_V: u32 = 0x56;
pub const VK_A: u32 = 0x41;
pub const VK_BACK: u32 = 0x08;
pub const VK_UP: u32 = 0x26;
pub const VK_DOWN: u32 = 0x28;
pub const VK_LEFT: u32 = 0x25;
pub const VK_RIGHT: u32 = 0x27;
pub const VK_HOME: u32 = 0x24;
pub const VK_END: u32 = 0x23;
pub const VK_PRIOR: u32 = 0x21;
pub const VK_NEXT: u32 = 0x22;
pub const VK_DELETE: u32 = 0x2E;

// ------------------------------------------------------------------ scripted input

/// Feeds scripted text through the same handlers the keyboard uses.
///
/// Windows refuses input that another process posts to a window which does not own the
/// keyboard focus, so the console pane cannot be driven from a test in any other way.
/// `state::drain_input_file` calls this with the contents of `%TEMP%\ps7ise-inject.txt`,
/// and only while `PS7ISE_INJECT=1` is set - a switch of its own, because replaying a file as
/// typed input is a way to run code and should not come along with a request for a log file.
///
/// Plain characters go through [`on_char`]. `{NAME}` tokens stand for the keys that arrive
/// as WM_KEYDOWN rather than as a character, so `{UP}`, `{TAB}`, `{CTRL_C}` and friends
/// behave exactly as if they had been pressed. `{MENU:n}` runs the menu command with id
/// `n`, which is how a test presses an entry that has no key of its own. A brace that does
/// not open a known token is typed literally, which keeps PowerShell hashtables like
/// `@{a=1}` intact.
pub fn inject(script: &str) {
    let chars: Vec<char> = script.chars().collect();
    let mut i = 0usize;
    while i < chars.len() {
        if chars[i] == '{' {
            if let Some(len) = chars[i + 1..].iter().position(|&c| c == '}') {
                let name: String = chars[i + 1..i + 1 + len].iter().collect();
                if inject_key(&name) {
                    i += len + 2;
                    continue;
                }
            }
        }
        on_char(chars[i]);
        i += 1;
    }
    crate::state::sync_console();
}

/// Types the keystroke a `{NAME}` token stands for. Returns false for unknown names.
fn inject_key(name: &str) -> bool {
    let vk = match name.to_ascii_uppercase().as_str() {
        // Presses a menu item by command id - the way a test reaches View, File and
        // Help entries that have no key of their own.
        _ if name.to_ascii_uppercase().starts_with("MENU:") => {
            if let Ok(id) = name[5..].trim().parse::<u32>() {
                crate::invoke_command(id);
            }
            return true;
        }
        // Puts the caret on a line of the script pane, so the keys that work on the caret - F9
        // above all - can be tested against a line the test chose rather than line 1.
        _ if name.to_ascii_uppercase().starts_with("LINE:") => {
            if let Ok(line) = name[5..].trim().parse::<i32>() {
                crate::state::caret_to_line(line);
            }
            return true;
        }
        // Asks the stopped frame an expression, the way the Evaluate button does. Reaching it
        // this way rather than by typing into the box keeps the test on the request and its
        // answer, which is what could go wrong; the box is only a way to get there.
        _ if name.to_ascii_uppercase().starts_with("EVAL:") => {
            crate::debug_pane::evaluate(&name[5..]);
            return true;
        }
        // Presses a function key the way the panes' own handlers do, so a test exercises the
        // same routing as the keyboard: F5 runs the script or lets a stopped one go on, and
        // which of the two it is depends on the state the shell is in.
        "F1" => return crate::shortcut(nwg::keys::F1, true),
        "F5" => return crate::shortcut(nwg::keys::F5, true),
        "F8" => return crate::shortcut(nwg::keys::F8, true),
        "F9" => return crate::shortcut(nwg::keys::F9, true),
        "F10" => return crate::shortcut(nwg::keys::F10, true),
        "F11" => return crate::shortcut(nwg::keys::F11, true),
        "TAB" => return on_char('\t'),
        // Writes what the Debugger column is holding into the log. The column's labels and lists
        // cannot be read from another process any more than the panes can, so without this a test
        // can only photograph the window and guess; with it, it reads the same strings `repaint`
        // handed the controls.
        "DUMP" => {
            crate::debug_pane::dump_to_log();
            return true;
        }
        "ENTER" => {
            submit_input();
            return true;
        }
        "ESC" => return on_char('\u{1b}'),
        "BS" => return on_char('\u{8}'),
        "CTRL_C" => {
            control_c();
            return true;
        }
        "CTRL_V" => {
            paste();
            return true;
        }
        "UP" => VK_UP,
        "DOWN" => VK_DOWN,
        "LEFT" => VK_LEFT,
        "RIGHT" => VK_RIGHT,
        "HOME" => VK_HOME,
        "END" => VK_END,
        "PGUP" => VK_PRIOR,
        "PGDN" => VK_NEXT,
        "DEL" => VK_DELETE,
        _ => return false,
    };
    on_keydown(vk)
}
