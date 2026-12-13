
fn highlight(text: &str, search: Option<&Search<'_>>, font: &FontId, is_dark: bool, custom_fg: Option<[u8; 3]>) -> LayoutJob {
    let mut job = LayoutJob::default();
    let normal = if let Some([r, g, b]) = custom_fg { Color32::from_rgb(r, g, b) } else if is_dark { Color32::from_rgb(210, 215, 225) } else { Color32::from_rgb(45, 50, 60) };
    let keyword = Color32::from_rgb(198, 120, 221);
    let ty = Color32::from_rgb(86, 182, 194);
    let string = Color32::from_rgb(152, 195, 121);
    let comment = Color32::from_rgb(120, 135, 125);
    let number = Color32::from_rgb(209, 154, 102);
    let mut i = 0;
    let bytes = text.as_bytes();
    while i < bytes.len() {
        let start = i;
        let color;
        if bytes[i] == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            i += 2;
            while i < bytes.len() && bytes[i] != b'\n' { i += 1; }
            color = comment;
        } else if bytes[i] == b'"' || bytes[i] == b'\'' {
            let quote = bytes[i]; i += 1;
            while i < bytes.len() {
                if bytes[i] == b'\\' { i = (i + 2).min(bytes.len()); continue; }
                let done = bytes[i] == quote; i += 1; if done { break; }
            }
            color = string;
        } else if bytes[i].is_ascii_alphabetic() || bytes[i] == b'_' {
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') { i += 1; }
            let word = &text[start..i];
            color = if ["int","char","void","float","double","long","short","unsigned","signed","const","static","struct","enum","typedef","return","if","else","for","while","do","switch","case","break","continue","sizeof","include","define"].contains(&word) { keyword }
                else if ["printf","scanf","malloc","free","NULL","FILE","size_t"].contains(&word) { ty }
                else { normal };
        } else if bytes[i].is_ascii_digit() {
            i += 1;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || b".xX_".contains(&bytes[i])) { i += 1; }
            color = number;
        } else {
            i += text[i..].chars().next().map(char::len_utf8).unwrap_or(1);
            color = normal;
        }
        let segment = &text[start..i];
        let mut fmt = TextFormat { font_id: font.clone(), color, ..Default::default() };
        if let Some(s) = search {
            if !s.q.is_empty() {
                let hay = if s.case { segment.to_string() } else { segment.to_lowercase() };
                let needle = if s.case { s.q.to_string() } else { s.q.to_lowercase() };
                if hay.contains(&needle) {
                    fmt.background = Color32::from_rgb(105, 83, 25);
                    fmt.color = Color32::WHITE;
                }
            }
        }
        job.append(segment, 0.0, fmt);
    }
    job
}
