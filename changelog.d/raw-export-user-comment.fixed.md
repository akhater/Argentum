- **A RAW's export no longer carries a comment made of hex digits.** When the camera had written
  a UserComment as a block of zero bytes (Canon) or spaces (Nikon), the exported file got a comment
  reading `0x0000...`. Such a value, an empty one and the `...` placeholder now write no comment;
  a typed comment is still written. (`src-tauri/src/exif_processing.rs`.)
