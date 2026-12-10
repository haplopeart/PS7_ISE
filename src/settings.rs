//! The settings file, and the most-recently-used script list that is its first occupant.
//!
//! XML, because a PowerShell user opens this file to look at it or fix it and there XML's comments
//! and quoting beat JSON's, and because its reader - `roxmltree`, which iced's `svg` feature already
//! pulls in through `usvg` - costs this application no new dependency. The writing is twelve lines of
//! `format!` rather than a crate, for the reason recorded on `save`. The shape leaves room for the
//! settings this file may grow (a theme, a window size); nothing but the history is stored yet.
//!
//! Nothing here fails a launch. A missing, unreadable or malformed file is an empty list, and an
//! unwritable folder is a line on stderr: a convenience that stops the application opening has
//! become a bug.

use std::path::{Path, PathBuf};

/// How many scripts the File menu offers.
pub const LIMIT: usize = 5;

/// Where the settings file lives: `%APPDATA%\ps7ise` on Windows, `~/Library/Application Support` on
/// macOS, `$XDG_CONFIG_HOME` or `~/.config` elsewhere. `None` only when the environment gives no
/// place to put it, which leaves the session running without memory of the last one.
pub fn file() -> Option<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("APPDATA").map(PathBuf::from);
    #[cfg(target_os = "macos")]
    let base = std::env::var_os("HOME").map(|home| {
        PathBuf::from(home)
            .join("Library")
            .join("Application Support")
    });
    #[cfg(not(any(windows, target_os = "macos")))]
    let base = std::env::var_os("XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".config")));
    base.map(|dir| dir.join("ps7ise").join("settings.xml"))
}

/// The saved list, newest first. What is past `LIMIT` is dropped on the way in as well as out, so a
/// hand-edited file cannot grow the menu past what the window is for.
pub fn load(path: &Path) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(path) else {
        return Vec::new();
    };
    let Ok(doc) = roxmltree::Document::parse(&text) else {
        eprintln!(
            "ps7ise: {} is not readable as XML, starting with no list",
            path.display()
        );
        return Vec::new();
    };
    // `root_element` is not used because it panics rather than reporting a document with no element
    // in it - see the test for exactly that file.
    let Some(root) = doc.root().children().find(|node| node.is_element()) else {
        return Vec::new();
    };
    root.children()
        .filter(|node| node.has_tag_name("MostRecentlyUsed"))
        .flat_map(|group| group.children().filter(|node| node.has_tag_name("File")))
        .filter_map(|entry| entry.attribute("path"))
        .take(LIMIT)
        .map(str::to_owned)
        .collect()
}

/// Write the list back, making the folder on a first run. Everything we do not understand is not
/// written, which is why the file says to edit it while the application is closed.
pub fn save(path: &Path, mru: &[String]) {
    // Written here rather than with an XML writer: `xmlwriter`, the one already in the binary, does
    // not escape attribute values, and a path containing `&` - legal on Windows, and what a real
    // `C:\R&D` folder is - came out as a settings file nothing can parse, this one included. The
    // shape is three elements deep and ours, so there is nothing to gain from a crate.
    let mut xml = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!-- PS7 ISE settings. The application writes this file, so edit it while it is closed: a\n\
              running one overwrites it. Deleting it is safe: the next run starts with an empty list. -->\n\
         <PS7ISESettings version=\"1\">\n    <MostRecentlyUsed>",
    );
    for entry in mru.iter().take(LIMIT) {
        xml.push_str(&format!("\n        <File path=\"{}\" />", escape(entry)));
    }
    xml.push_str("\n    </MostRecentlyUsed>\n</PS7ISESettings>\n");

    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = std::fs::write(path, xml) {
        eprintln!("ps7ise: could not write {}: {e}", path.display());
    }
}

/// The four characters that must not appear raw in an attribute value. A path is only refused for
/// control characters (see `remember`), which XML has no legal raw form for at all.
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(c),
        }
    }
    out
}

/// Make `path` the newest entry: an earlier copy of it is removed from where it was, and what falls
/// off the end is forgotten. A path that is not valid UTF-8, or carries a control character, is not
/// remembered: the file is text, and skipping one path is cheaper than an escape hatch for a path no
/// launcher offers.
pub fn remember(mru: &mut Vec<String>, path: &Path) {
    let Some(text) = path.to_str() else { return };
    if text.chars().any(char::is_control) {
        return;
    }
    // Case-insensitive, because Windows and macOS treat `Foo.ps1` and `foo.ps1` as one script and it
    // should be one row. On Linux a pair differing only in case shares a row, which costs a menu
    // entry and nothing else.
    mru.retain(|kept| !kept.eq_ignore_ascii_case(text));
    mru.insert(0, text.to_owned());
    mru.truncate(LIMIT);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_path(name: &str) -> PathBuf {
        std::env::temp_dir().join(format!(
            "ps7ise-settings-test-{}-{name}",
            std::process::id()
        ))
    }

    #[test]
    fn a_saved_list_comes_back_in_order() {
        let path = test_path("roundtrip.xml");
        let mru = vec!["M:\\work\\first.ps1".to_string(), "M:\\work\\second.ps1".to_string()];
        save(&path, &mru);
        assert_eq!(load(&path), mru);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn characters_xml_cares_about_survive_the_file() {
        // The one `&` is not hypothetical: `C:\R&D` is an ordinary folder name, and writing it raw
        // produces a settings file nothing can read, our own reader included - which is what the
        // first version of `save` did, and why it does not use a crate for the writing.
        let path = test_path("escaping.xml");
        let mru = vec![
            "M:\\R&D\\Get-Stuff.ps1".to_string(),
            "/tmp/we<ird>\"name.ps1".to_string(),
        ];
        save(&path, &mru);
        assert_eq!(load(&path), mru);
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_path_with_a_control_character_is_not_remembered() {
        // XML has no raw form for most control characters, so writing one would corrupt the file for
        // every later entry as well. Such a path cannot be chosen by a file dialog anyway.
        let mut mru = Vec::new();
        remember(&mut mru, Path::new("/tmp/bad\u{7}bell.ps1"));
        assert!(mru.is_empty());
    }

    #[test]
    fn the_newest_wins_and_the_list_holds_five() {
        let mut mru = Vec::new();
        for i in 0..7 {
            remember(&mut mru, Path::new(&format!("/tmp/script{i}.ps1")));
        }
        assert_eq!(mru.len(), LIMIT, "what falls off the end is forgotten");
        assert_eq!(mru[0], "/tmp/script6.ps1");

        // Re-opening one in the middle moves it up rather than adding a row.
        remember(&mut mru, Path::new("/tmp/script4.ps1"));
        assert_eq!(mru.len(), LIMIT);
        assert_eq!(mru[0], "/tmp/script4.ps1");
        assert_eq!(
            mru.iter().filter(|kept| kept.ends_with("script4.ps1")).count(),
            1,
            "no duplicate rows"
        );
    }

    #[test]
    fn the_same_path_in_another_case_is_one_entry() {
        let mut mru = Vec::new();
        remember(&mut mru, Path::new("/tmp/Foo.ps1"));
        remember(&mut mru, Path::new("/tmp/foo.ps1"));
        assert_eq!(mru, vec!["/tmp/foo.ps1".to_string()]);
    }

    #[test]
    fn a_file_that_is_not_xml_is_an_empty_list() {
        let path = test_path("broken.xml");
        std::fs::write(&path, "this is not xml <<<<").unwrap();
        assert!(load(&path).is_empty());
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_document_with_no_element_is_an_empty_list() {
        // Valid XML, and the shape a hand-edited file becomes when everything is deleted from it.
        let path = test_path("comment-only.xml");
        std::fs::write(&path, "<!-- PS7 ISE settings -->\n").unwrap();
        assert!(load(&path).is_empty());
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn entries_written_past_the_limit_by_hand_are_not_loaded() {
        let path = test_path("too-many.xml");
        let entries: String = (0..9)
            .map(|i| format!("<File path=\"/tmp/s{i}.ps1\" />"))
            .collect();
        std::fs::write(
            &path,
            format!("<PS7ISESettings version=\"1\"><MostRecentlyUsed>{entries}</MostRecentlyUsed></PS7ISESettings>"),
        )
        .unwrap();
        let loaded = load(&path);
        assert_eq!(loaded.len(), LIMIT);
        assert_eq!(loaded[0], "/tmp/s0.ps1", "the file's order is kept");
        std::fs::remove_file(&path).ok();
    }

    #[test]
    fn a_missing_file_is_an_empty_list_and_saving_creates_the_folder() {
        let dir = test_path("folder");
        let path = dir.join("nested").join("settings.xml");
        let _ = std::fs::remove_dir_all(&dir);
        assert!(load(&path).is_empty(), "no file yet is not an error");
        save(&path, &["/tmp/new.ps1".to_string()]);
        assert_eq!(load(&path), vec!["/tmp/new.ps1".to_string()]);
        std::fs::remove_dir_all(&dir).ok();
    }
}
