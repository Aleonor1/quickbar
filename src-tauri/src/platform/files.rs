//! Whether the OS marks a path hidden.

use std::path::Path;

/// True when the Windows hidden attribute is set on `path`.
#[cfg(windows)]
pub fn is_hidden(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 0x2;
    std::fs::metadata(path).is_ok_and(|meta| meta.file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0)
}

/// Elsewhere only dot names are hidden, and the core already skips those.
#[cfg(not(windows))]
pub fn is_hidden(_path: &Path) -> bool {
    false
}
