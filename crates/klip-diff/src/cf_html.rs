//! Bidirectional CF_HTML <-> UTF-8 Translation.
//! Windows uses CF_HTML with byte offset headers:
//! Version:0.9
//! StartHTML:0000000000
//! EndHTML:0000000000
//! StartFragment:0000000000
//! EndFragment:0000000000

pub const CF_HTML_HEADER_PREFIX: &str = "Version:0.9\r\n";
pub const FRAGMENT_START_MARKER: &str = "<!--StartFragment-->";
pub const FRAGMENT_END_MARKER: &str = "<!--EndFragment-->";

/// Extracts clean UTF-8 HTML from Windows CF_HTML clipboard format.
pub fn cf_html_to_utf8(cf_html: &str) -> String {
    // Attempt marker-based extraction first (using rfind for end marker so literal
    // `<!--EndFragment-->` inside the HTML payload does not truncate early).
    if let (Some(start_idx), Some(end_idx)) = (
        cf_html.find(FRAGMENT_START_MARKER),
        cf_html.rfind(FRAGMENT_END_MARKER),
    ) {
        let content_start = start_idx + FRAGMENT_START_MARKER.len();
        if content_start <= end_idx {
            if let Some(slice) = cf_html.get(content_start..end_idx) {
                return slice.to_string();
            }
        }
    }

    // Fallback: parse StartFragment/EndFragment strictly from header lines (before body/blank line).
    let mut start_off: Option<usize> = None;
    let mut end_off: Option<usize> = None;
    for line in cf_html.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with('<') {
            break;
        }
        if let Some(s) = trimmed.strip_prefix("StartFragment:") {
            start_off = s.trim().parse::<usize>().ok();
        } else if let Some(s) = trimmed.strip_prefix("EndFragment:") {
            end_off = s.trim().parse::<usize>().ok();
        }
    }
    if let (Some(start), Some(end)) = (start_off, end_off) {
        if start <= end
            && end <= cf_html.len()
            && cf_html.is_char_boundary(start)
            && cf_html.is_char_boundary(end)
        {
            if let Some(slice) = cf_html.get(start..end) {
                return slice.to_string();
            }
        }
    }

    // Return as-is if no valid CF_HTML envelope detected.
    cf_html.to_string()
}

/// Converts clean UTF-8 HTML into Windows CF_HTML format with calculated byte offsets.
pub fn utf8_to_cf_html(html: &str) -> String {
    let dummy_header = "Version:0.9\r\nStartHTML:0000000000\r\nEndHTML:0000000000\r\nStartFragment:0000000000\r\nEndFragment:0000000000\r\n";
    let prefix = "<html><body><!--StartFragment-->";
    let suffix = "<!--EndFragment--></body></html>";

    let header_len = dummy_header.len();
    let start_html = header_len;
    let start_fragment = header_len + prefix.len();
    let end_fragment = start_fragment + html.len();
    let end_html = end_fragment + suffix.len();

    format!(
        "Version:0.9\r\nStartHTML:{:010}\r\nEndHTML:{:010}\r\nStartFragment:{:010}\r\nEndFragment:{:010}\r\n{}{}{}",
        start_html, end_html, start_fragment, end_fragment, prefix, html, suffix
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cf_html_roundtrip() {
        let original_html = "<b>Bold Klip Architecture</b> <a href=\"https://github.com\">Link</a>";
        let cf_format = utf8_to_cf_html(original_html);

        assert!(cf_format.contains("Version:0.9"));
        assert!(cf_format.contains("StartFragment:"));

        let extracted = cf_html_to_utf8(&cf_format);
        assert_eq!(extracted, original_html);
    }

    #[test]
    fn test_cf_html_inner_end_marker_and_body_header_safety() {
        let inner = "<pre><!--EndFragment--></pre>";
        let cf = utf8_to_cf_html(inner);
        assert_eq!(cf_html_to_utf8(&cf), inner);

        let body_text = "<p>Example</p>\nStartFragment:0\nEndFragment:5\n";
        assert_eq!(cf_html_to_utf8(body_text), body_text);
    }
}
