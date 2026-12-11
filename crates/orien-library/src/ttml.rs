use orien_core::{LyricLine, LyricSpan};
use std::collections::{BTreeSet, HashMap};
use std::fmt::Write as _;

/// Returns true if `raw` looks like a TTML XML document.
pub fn looks_like_ttml(raw: &str) -> bool {
    let trimmed = raw.trim_start_matches('\u{FEFF}').trim_start();
    if !trimmed.starts_with('<') {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.contains("<tt ")
        || lower.contains("<tt>")
        || lower.contains("<tt\n")
        || lower.contains("<tt\r")
}

/// Parses TTML timestamps (`HH:MM:SS.fff`, `MM:SS.fff`, `SS.fff`, `12.5s`, `1250ms`, `1.5m`, `0.5h`).
pub fn parse_ttml_timestamp(raw: &str) -> Option<u64> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }

    if let Some(ms_str) = s.strip_suffix("ms") {
        let val: f64 = ms_str.trim().parse().ok()?;
        return (val >= 0.0).then_some(val.round() as u64);
    }
    if let Some(s_str) = s.strip_suffix('s') {
        let val: f64 = s_str.trim().parse().ok()?;
        return (val >= 0.0).then_some((val * 1_000.0).round() as u64);
    }
    if let Some(m_str) = s.strip_suffix('m') {
        let val: f64 = m_str.trim().parse().ok()?;
        return (val >= 0.0).then_some((val * 60_000.0).round() as u64);
    }
    if let Some(h_str) = s.strip_suffix('h') {
        let val: f64 = h_str.trim().parse().ok()?;
        return (val >= 0.0).then_some((val * 3_600_000.0).round() as u64);
    }

    let parts: Vec<&str> = s.split(':').collect();
    match parts.len() {
        1 => parse_seconds_with_frac(parts[0]),
        2 => {
            let mins: u64 = parts[0].trim().parse().ok()?;
            let sec_ms = parse_seconds_with_frac(parts[1])?;
            Some(mins * 60_000 + sec_ms)
        }
        3 => {
            let hours: u64 = parts[0].trim().parse().ok()?;
            let mins: u64 = parts[1].trim().parse().ok()?;
            let sec_ms = parse_seconds_with_frac(parts[2])?;
            Some(hours * 3_600_000 + mins * 60_000 + sec_ms)
        }
        _ => None,
    }
}

fn parse_seconds_with_frac(raw: &str) -> Option<u64> {
    let trimmed = raw.trim();
    if let Some((sec_str, frac_str)) = trimmed.split_once('.') {
        let secs: u64 = sec_str.trim().parse().ok()?;
        let frac = frac_str.trim();
        let ms = match frac.len() {
            0 => 0,
            1 => frac.parse::<u64>().ok()? * 100,
            2 => frac.parse::<u64>().ok()? * 10,
            _ => frac[..3].parse::<u64>().ok()?,
        };
        Some(secs * 1_000 + ms)
    } else {
        let secs: u64 = trimmed.parse().ok()?;
        Some(secs * 1_000)
    }
}

/// Parses TTML XML lyrics into time-sorted `LyricLine` entries.
pub fn parse_ttml(raw: &str) -> Vec<LyricLine> {
    let doc = parse_xml_document(raw);
    let Some(tt_root) = find_first_element(&doc, "tt") else {
        return Vec::new();
    };

    let mut translations_by_key: HashMap<String, String> = HashMap::new();
    let mut transliterations_by_key: HashMap<String, String> = HashMap::new();

    if let Some(head) = find_child_element(tt_root, "head") {
        collect_itunes_metadata(head, &mut translations_by_key, &mut transliterations_by_key);
    }

    let mut out = Vec::new();
    if let Some(body) = find_child_element(tt_root, "body") {
        collect_paragraphs_recursive(
            body,
            &translations_by_key,
            &transliterations_by_key,
            &mut out,
        );
    }

    out.sort_by_key(|l| l.time_ms);
    out
}

fn collect_itunes_metadata(
    node: &XmlElement,
    translations: &mut HashMap<String, String>,
    transliterations: &mut HashMap<String, String>,
) {
    for child in &node.children {
        if let XmlNode::Element(el) = child {
            match local_name(&el.name) {
                "translations" => {
                    for tr in &el.children {
                        if let XmlNode::Element(tr_el) = tr
                            && local_name(&tr_el.name) == "translation"
                        {
                            collect_keyed_texts(tr_el, translations);
                        }
                    }
                }
                "transliterations" => {
                    for tr in &el.children {
                        if let XmlNode::Element(tr_el) = tr
                            && local_name(&tr_el.name) == "transliteration"
                        {
                            collect_keyed_texts(tr_el, transliterations);
                        }
                    }
                }
                _ => collect_itunes_metadata(el, translations, transliterations),
            }
        }
    }
}

fn collect_keyed_texts(container: &XmlElement, map: &mut HashMap<String, String>) {
    for child in &container.children {
        if let XmlNode::Element(el) = child
            && local_name(&el.name) == "text"
            && let Some(key) = attr_value(el, "for")
        {
            let text = collect_plain_text(el).trim().to_string();
            if !text.is_empty() {
                map.entry(key.to_string()).or_insert(text);
            }
        }
    }
}

fn collect_paragraphs_recursive(
    node: &XmlElement,
    translations: &HashMap<String, String>,
    transliterations: &HashMap<String, String>,
    out: &mut Vec<LyricLine>,
) {
    for child in &node.children {
        if let XmlNode::Element(el) = child {
            if local_name(&el.name) == "p" {
                if let Some(line) = parse_paragraph(el, translations, transliterations) {
                    out.push(line);
                }
            } else {
                collect_paragraphs_recursive(el, translations, transliterations, out);
            }
        }
    }
}

fn parse_paragraph(
    p: &XmlElement,
    translations: &HashMap<String, String>,
    transliterations: &HashMap<String, String>,
) -> Option<LyricLine> {
    let p_begin = attr_value(p, "begin").and_then(parse_ttml_timestamp);
    let p_end = attr_value(p, "end").and_then(parse_ttml_timestamp);
    let agent = attr_value(p, "agent")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string);
    let key = attr_value(p, "key")
        .map(str::trim)
        .filter(|s| !s.is_empty());

    let mut main_spans = Vec::new();
    let mut main_text = String::new();
    let mut bg_spans = Vec::new();
    let mut bg_text = String::new();
    let mut inline_translation: Option<String> = None;
    let mut inline_romanization: Option<String> = None;

    extract_inline_nodes(
        &p.children,
        &mut main_spans,
        &mut main_text,
        &mut bg_spans,
        &mut bg_text,
        &mut inline_translation,
        &mut inline_romanization,
    );

    normalize_span_edge_spaces(&mut main_spans);
    normalize_span_edge_spaces(&mut bg_spans);

    let main_trimmed = normalize_line_whitespace(&main_text);
    let bg_trimmed = normalize_line_whitespace(&bg_text);

    if main_trimmed.is_empty() && bg_trimmed.is_empty() {
        return None;
    }

    let time_ms = p_begin
        .or_else(|| main_spans.first().map(|s| s.begin_ms))
        .or_else(|| bg_spans.first().map(|s| s.begin_ms))?;

    let p_dur = attr_value(p, "dur").and_then(parse_ttml_timestamp);
    let end_ms = p_end
        .or_else(|| p_dur.map(|d| time_ms.saturating_add(d)))
        .or_else(|| main_spans.last().map(|s| s.end_ms))
        .or_else(|| bg_spans.last().map(|s| s.end_ms));

    infer_missing_span_ends(&mut main_spans, end_ms);
    infer_missing_span_ends(&mut bg_spans, end_ms);

    let translation = inline_translation.or_else(|| key.and_then(|k| translations.get(k).cloned()));
    let romanization =
        inline_romanization.or_else(|| key.and_then(|k| transliterations.get(k).cloned()));

    Some(LyricLine {
        time_ms,
        text: main_trimmed,
        end_ms,
        spans: main_spans,
        bg_text: (!bg_trimmed.is_empty()).then_some(bg_trimmed),
        bg_spans,
        agent,
        translation,
        romanization,
    })
}

fn extract_inline_nodes(
    nodes: &[XmlNode],
    main_spans: &mut Vec<LyricSpan>,
    main_text: &mut String,
    bg_spans: &mut Vec<LyricSpan>,
    bg_text: &mut String,
    inline_translation: &mut Option<String>,
    inline_romanization: &mut Option<String>,
) {
    for node in nodes {
        match node {
            XmlNode::Text(raw) => {
                let has_ws = raw.chars().any(char::is_whitespace);
                let collapsed = collapse_whitespace(raw);
                if collapsed.is_empty() {
                    if has_ws && !main_text.is_empty() && !main_text.ends_with(' ') {
                        main_text.push(' ');
                        if let Some(last) = main_spans.last_mut()
                            && !last.text.ends_with(' ')
                        {
                            last.text.push(' ');
                        }
                    }
                } else {
                    if raw.starts_with(char::is_whitespace)
                        && !main_text.is_empty()
                        && !main_text.ends_with(' ')
                    {
                        main_text.push(' ');
                        if let Some(last) = main_spans.last_mut()
                            && !last.text.ends_with(' ')
                        {
                            last.text.push(' ');
                        }
                    }
                    main_text.push_str(&collapsed);
                    if raw.ends_with(char::is_whitespace) && !main_text.ends_with(' ') {
                        main_text.push(' ');
                    }
                }
            }
            XmlNode::Element(el) => {
                let tag = local_name(&el.name);
                if tag == "br" {
                    if !main_text.is_empty() && !main_text.ends_with(' ') {
                        main_text.push(' ');
                    }
                    continue;
                }
                if tag != "span" {
                    extract_inline_nodes(
                        &el.children,
                        main_spans,
                        main_text,
                        bg_spans,
                        bg_text,
                        inline_translation,
                        inline_romanization,
                    );
                    continue;
                }

                match attr_value(el, "role") {
                    Some("x-bg") => {
                        let mut dummy_t = None;
                        let mut dummy_r = None;
                        let mut dummy_bg_spans = Vec::new();
                        let mut dummy_bg_text = String::new();
                        extract_inline_nodes(
                            &el.children,
                            bg_spans,
                            bg_text,
                            &mut dummy_bg_spans,
                            &mut dummy_bg_text,
                            &mut dummy_t,
                            &mut dummy_r,
                        );
                    }
                    Some("x-translation") => {
                        let text = normalize_line_whitespace(&collect_plain_text(el));
                        if !text.is_empty() {
                            *inline_translation = Some(text);
                        }
                    }
                    Some("x-roman") => {
                        let text = normalize_line_whitespace(&collect_plain_text(el));
                        if !text.is_empty() {
                            *inline_romanization = Some(text);
                        }
                    }
                    _ => {
                        let begin = attr_value(el, "begin").and_then(parse_ttml_timestamp);
                        let has_child_elements =
                            el.children.iter().any(|c| matches!(c, XmlNode::Element(_)));
                        if begin.is_none() && has_child_elements {
                            extract_inline_nodes(
                                &el.children,
                                main_spans,
                                main_text,
                                bg_spans,
                                bg_text,
                                inline_translation,
                                inline_romanization,
                            );
                            continue;
                        }
                        let end = attr_value(el, "end")
                            .and_then(parse_ttml_timestamp)
                            .or_else(|| {
                                begin
                                    .zip(attr_value(el, "dur").and_then(parse_ttml_timestamp))
                                    .map(|(b, d)| b.saturating_add(d))
                            });
                        let raw_span_text = collect_plain_text(el);
                        let trailing_ws = raw_span_text.ends_with(char::is_whitespace);
                        let leading_ws = raw_span_text.starts_with(char::is_whitespace);
                        let mut cleaned = collapse_whitespace(&raw_span_text);
                        if !cleaned.is_empty() {
                            if leading_ws
                                && !main_text.is_empty()
                                && !main_text.ends_with(' ')
                                && let Some(last) = main_spans.last_mut()
                                && !last.text.ends_with(' ')
                            {
                                last.text.push(' ');
                            }
                            if leading_ws && !main_text.is_empty() && !main_text.ends_with(' ') {
                                main_text.push(' ');
                            }
                            main_text.push_str(&cleaned);
                            if trailing_ws {
                                main_text.push(' ');
                                cleaned.push(' ');
                            }
                            if let Some(b) = begin {
                                main_spans.push(LyricSpan {
                                    begin_ms: b,
                                    end_ms: end.unwrap_or(b),
                                    text: cleaned,
                                });
                            }
                        }
                    }
                }
            }
        }
    }
}

fn normalize_span_edge_spaces(spans: &mut [LyricSpan]) {
    if let Some(last) = spans.last_mut() {
        while last.text.ends_with(' ') {
            last.text.pop();
        }
    }
}

fn infer_missing_span_ends(spans: &mut [LyricSpan], line_end_ms: Option<u64>) {
    let len = spans.len();
    for i in 0..len {
        if spans[i].end_ms <= spans[i].begin_ms {
            let next_begin = spans.get(i + 1).map(|s| s.begin_ms).or(line_end_ms);
            if let Some(end) = next_begin
                && end > spans[i].begin_ms
            {
                spans[i].end_ms = end;
            }
        }
    }
}

fn collect_plain_text(el: &XmlElement) -> String {
    let mut buf = String::new();
    for child in &el.children {
        match child {
            XmlNode::Text(t) => buf.push_str(t),
            XmlNode::Element(sub) => {
                let role = attr_value(sub, "role");
                if matches!(role, Some("x-translation" | "x-roman" | "x-bg")) {
                    continue;
                }
                buf.push_str(&collect_plain_text(sub));
            }
        }
    }
    buf
}

fn collapse_whitespace(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn normalize_line_whitespace(raw: &str) -> String {
    raw.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Formats `LyricLine` entries as an Apple Music / W3C TTML document with `offset_ms` baked in.
pub fn format_ttml_content(lines: &[LyricLine], offset_ms: i64) -> Option<String> {
    if lines.is_empty() {
        return None;
    }

    let has_word_timing = lines
        .iter()
        .any(|l| !l.spans.is_empty() || !l.bg_spans.is_empty());
    let timing_attr = if has_word_timing { "Word" } else { "Line" };

    let mut agents = BTreeSet::new();
    for line in lines {
        if let Some(ref agent) = line.agent
            && !agent.trim().is_empty()
        {
            agents.insert(agent.trim().to_string());
        }
    }

    let has_translations = lines.iter().any(|l| l.translation.is_some());
    let has_transliterations = lines.iter().any(|l| l.romanization.is_some());

    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        out,
        "<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\" xmlns:itunes=\"http://music.apple.com/lyric-ttml-internal\" itunes:timing=\"{timing_attr}\">"
    );

    if !agents.is_empty() || has_translations || has_transliterations {
        out.push_str("  <head>\n    <metadata>\n");
        for (idx, agent) in agents.iter().enumerate() {
            let kind = if idx == 0 { "person" } else { "other" };
            let _ = writeln!(
                out,
                "      <ttm:agent type=\"{kind}\" xml:id=\"{}\"/>",
                escape_xml_attr(agent)
            );
        }
        if has_translations || has_transliterations {
            out.push_str(
                "      <iTunesMetadata xmlns=\"http://music.apple.com/lyric-ttml-internal\">\n",
            );
            if has_translations {
                out.push_str("        <translations>\n          <translation>\n");
                for (idx, line) in lines.iter().enumerate() {
                    if let Some(ref tr) = line.translation {
                        let _ = writeln!(
                            out,
                            "            <text for=\"L{}\">{}</text>",
                            idx + 1,
                            escape_xml_text(tr)
                        );
                    }
                }
                out.push_str("          </translation>\n        </translations>\n");
            }
            if has_transliterations {
                out.push_str("        <transliterations>\n          <transliteration>\n");
                for (idx, line) in lines.iter().enumerate() {
                    if let Some(ref rm) = line.romanization {
                        let _ = writeln!(
                            out,
                            "            <text for=\"L{}\">{}</text>",
                            idx + 1,
                            escape_xml_text(rm)
                        );
                    }
                }
                out.push_str("          </transliteration>\n        </transliterations>\n");
            }
            out.push_str("      </iTunesMetadata>\n");
        }
        out.push_str("    </metadata>\n  </head>\n");
    }

    out.push_str("  <body>\n    <div>\n");
    for (idx, line) in lines.iter().enumerate() {
        let shifted = line.with_offset(offset_ms);
        let begin_str = format_ttml_timestamp(shifted.time_ms);
        let end_str = shifted
            .end_ms
            .map(format_ttml_timestamp)
            .unwrap_or_else(|| format_ttml_timestamp(shifted.time_ms));
        let mut attrs = format!("begin=\"{begin_str}\" end=\"{end_str}\"");
        if let Some(ref agent) = shifted.agent {
            let _ = write!(attrs, " ttm:agent=\"{}\"", escape_xml_attr(agent));
        }
        if shifted.translation.is_some() || shifted.romanization.is_some() {
            let _ = write!(attrs, " itunes:key=\"L{}\"", idx + 1);
        }

        let _ = write!(out, "      <p {attrs}>");
        if !shifted.spans.is_empty() {
            for span in &shifted.spans {
                let _ = write!(
                    out,
                    "<span begin=\"{}\" end=\"{}\">{}</span>",
                    format_ttml_timestamp(span.begin_ms),
                    format_ttml_timestamp(span.end_ms),
                    escape_xml_text(&span.text)
                );
            }
        } else {
            out.push_str(&escape_xml_text(&shifted.text));
        }

        if !shifted.bg_spans.is_empty() || shifted.bg_text.is_some() {
            out.push_str("<span ttm:role=\"x-bg\">");
            if !shifted.bg_spans.is_empty() {
                for span in &shifted.bg_spans {
                    let _ = write!(
                        out,
                        "<span begin=\"{}\" end=\"{}\">{}</span>",
                        format_ttml_timestamp(span.begin_ms),
                        format_ttml_timestamp(span.end_ms),
                        escape_xml_text(&span.text)
                    );
                }
            } else if let Some(ref bg) = shifted.bg_text {
                out.push_str(&escape_xml_text(bg));
            }
            out.push_str("</span>");
        }
        out.push_str("</p>\n");
    }
    out.push_str("    </div>\n  </body>\n</tt>\n");
    Some(out)
}

fn format_ttml_timestamp(ms: u64) -> String {
    let millis = ms % 1_000;
    let total_secs = ms / 1_000;
    let secs = total_secs % 60;
    let total_mins = total_secs / 60;
    let mins = total_mins % 60;
    let hours = total_mins / 60;
    format!("{hours:02}:{mins:02}:{secs:02}.{millis:03}")
}

fn escape_xml_text(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            _ => out.push(ch),
        }
    }
    out
}

fn escape_xml_attr(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            _ => out.push(ch),
        }
    }
    out
}

#[derive(Debug)]
struct XmlElement {
    name: String,
    attrs: Vec<(String, String)>,
    children: Vec<XmlNode>,
}

#[derive(Debug)]
enum XmlNode {
    Element(XmlElement),
    Text(String),
}

fn local_name(name: &str) -> &str {
    name.rsplit_once(':')
        .map(|(_, local)| local)
        .unwrap_or(name)
}

fn attr_value<'a>(el: &'a XmlElement, key_local: &str) -> Option<&'a str> {
    el.attrs
        .iter()
        .find(|(k, _)| local_name(k) == key_local)
        .map(|(_, v)| v.as_str())
}

fn find_first_element<'a>(nodes: &'a [XmlNode], target_local: &str) -> Option<&'a XmlElement> {
    for node in nodes {
        if let XmlNode::Element(el) = node {
            if local_name(&el.name) == target_local {
                return Some(el);
            }
            if let Some(found) = find_first_element(&el.children, target_local) {
                return Some(found);
            }
        }
    }
    None
}

fn find_child_element<'a>(el: &'a XmlElement, target_local: &str) -> Option<&'a XmlElement> {
    el.children.iter().find_map(|n| match n {
        XmlNode::Element(child) if local_name(&child.name) == target_local => Some(child),
        _ => None,
    })
}

fn parse_xml_document(raw: &str) -> Vec<XmlNode> {
    let mut input = raw.trim_start_matches('\u{FEFF}');
    let mut root_nodes: Vec<XmlNode> = Vec::new();
    let mut stack: Vec<XmlElement> = Vec::new();

    while !input.is_empty() {
        if let Some(lt) = input.find('<') {
            if lt > 0 {
                let text = decode_xml_entities(&input[..lt]);
                push_node(&mut stack, &mut root_nodes, XmlNode::Text(text));
                input = &input[lt..];
            }

            if input.starts_with("<!--") {
                if let Some(end) = input.find("-->") {
                    input = &input[end + 3..];
                } else {
                    break;
                }
            } else if input.starts_with("<![CDATA[") {
                if let Some(end) = input.find("]]>") {
                    let cdata = &input[9..end];
                    push_node(
                        &mut stack,
                        &mut root_nodes,
                        XmlNode::Text(cdata.to_string()),
                    );
                    input = &input[end + 3..];
                } else {
                    break;
                }
            } else if input.starts_with("<?") {
                if let Some(end) = input.find("?>") {
                    input = &input[end + 2..];
                } else {
                    break;
                }
            } else if input.starts_with("<!") {
                if let Some(end) = input.find('>') {
                    input = &input[end + 1..];
                } else {
                    break;
                }
            } else if let Some(after_slash) = input.strip_prefix("</") {
                let Some(end) = after_slash.find('>') else {
                    break;
                };
                let close_name = after_slash[..end].trim();
                let close_local = local_name(close_name);
                if let Some(pos) = stack
                    .iter()
                    .rposition(|el| local_name(&el.name) == close_local)
                {
                    while stack.len() > pos {
                        let finished = stack.pop().expect("len > pos");
                        push_node(&mut stack, &mut root_nodes, XmlNode::Element(finished));
                    }
                }
                input = &after_slash[end + 1..];
            } else if let Some((tag_content, self_closing, rest)) = scan_open_tag(input) {
                let (name, attrs) = parse_tag_header(tag_content);
                if !name.is_empty() {
                    let el = XmlElement {
                        name,
                        attrs,
                        children: Vec::new(),
                    };
                    if self_closing {
                        push_node(&mut stack, &mut root_nodes, XmlNode::Element(el));
                    } else {
                        stack.push(el);
                    }
                }
                input = rest;
            } else {
                break;
            }
        } else {
            let text = decode_xml_entities(input);
            push_node(&mut stack, &mut root_nodes, XmlNode::Text(text));
            break;
        }
    }

    while let Some(finished) = stack.pop() {
        push_node(&mut stack, &mut root_nodes, XmlNode::Element(finished));
    }

    root_nodes
}

fn push_node(stack: &mut [XmlElement], root_nodes: &mut Vec<XmlNode>, node: XmlNode) {
    if let Some(parent) = stack.last_mut() {
        parent.children.push(node);
    } else {
        root_nodes.push(node);
    }
}

fn scan_open_tag(input: &str) -> Option<(&str, bool, &str)> {
    let bytes = input.as_bytes();
    let mut i = 1;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == b'>' {
            let inside = &input[1..i];
            let trimmed = inside.trim_end();
            if let Some(stripped) = trimmed.strip_suffix('/') {
                return Some((stripped, true, &input[i + 1..]));
            }
            return Some((inside, false, &input[i + 1..]));
        }
        i += 1;
    }
    None
}

fn parse_tag_header(header: &str) -> (String, Vec<(String, String)>) {
    let mut s = header.trim();
    let name_end = s
        .find(|c: char| c.is_whitespace() || c == '/')
        .unwrap_or(s.len());
    let name = s[..name_end].to_string();
    s = s[name_end..].trim_start();

    let mut attrs = Vec::new();
    while !s.is_empty() {
        let Some(eq) = s.find('=') else {
            break;
        };
        let key = s[..eq].trim().to_string();
        s = s[eq + 1..].trim_start();
        let Some(first) = s.chars().next() else {
            break;
        };
        if first == '"' || first == '\'' {
            let after_q = &s[1..];
            let Some(close_q) = after_q.find(first) else {
                break;
            };
            let val = decode_xml_entities(&after_q[..close_q]);
            attrs.push((key, val));
            s = after_q[close_q + 1..].trim_start();
        } else {
            let val_end = s.find(char::is_whitespace).unwrap_or(s.len());
            let val = decode_xml_entities(&s[..val_end]);
            attrs.push((key, val));
            s = s[val_end..].trim_start();
        }
    }

    (name, attrs)
}

fn decode_xml_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after_amp = &rest[amp + 1..];
        if let Some(semi) = after_amp.find(';')
            && semi <= 12
        {
            let entity = &after_amp[..semi];
            let decoded = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = decoded {
                out.push(ch);
                rest = &after_amp[semi + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after_amp;
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ttml_timestamps_in_all_formats() {
        assert_eq!(parse_ttml_timestamp("00:01:02.500"), Some(62_500));
        assert_eq!(parse_ttml_timestamp("01:02.50"), Some(62_500));
        assert_eq!(parse_ttml_timestamp("12.5"), Some(12_500));
        assert_eq!(parse_ttml_timestamp("12.5s"), Some(12_500));
        assert_eq!(parse_ttml_timestamp("1250ms"), Some(1_250));
        assert_eq!(parse_ttml_timestamp("1.5m"), Some(90_000));
        assert_eq!(parse_ttml_timestamp("0.5h"), Some(1_800_000));
    }

    #[test]
    fn parses_apple_music_syllable_word_bg_duet_and_metadata() {
        let xml = "\u{FEFF}<?xml version=\"1.0\" encoding=\"UTF-8\"?>
<!-- comment -->
<tt xmlns=\"http://www.w3.org/ns/ttml\" xmlns:ttm=\"http://www.w3.org/ns/ttml#metadata\" xmlns:itunes=\"http://music.apple.com/lyric-ttml-internal\" itunes:timing=\"Word\">
  <head>
    <metadata>
      <ttm:agent type=\"person\" xml:id=\"v1\"/>
      <ttm:agent type=\"person\" xml:id=\"v2\"/>
      <iTunesMetadata xmlns=\"http://music.apple.com/lyric-ttml-internal\">
        <translations>
          <translation xml:lang=\"en\">
            <text for=\"L1\">Together &amp; forever</text>
          </translation>
        </translations>
        <transliterations>
          <transliteration xml:lang=\"ja-Latn\">
            <text for=\"L1\">Issho ni</text>
          </transliteration>
        </transliterations>
      </iTunesMetadata>
    </metadata>
  </head>
  <body>
    <div>
      <p begin=\"00:01.000\" end=\"00:03.000\" ttm:agent=\"v1\" itunes:key=\"L1\">
        <span begin=\"00:01.000\" end=\"00:01.400\">To</span><span begin=\"00:01.400\" end=\"00:01.800\">ge</span><span begin=\"00:01.800\" end=\"00:02.200\">ther</span> <span begin=\"00:02.200\" end=\"00:02.800\">now&#x21;</span>
        <span ttm:role=\"x-bg\"><span begin=\"00:02.500\" end=\"00:03.000\">(oh yeah)</span></span>
      </p>
      <p begin=\"00:04.000\" end=\"00:05.500\" ttm:agent=\"v2\">
        Duet &apos;reply&apos;
        <span ttm:role=\"x-translation\">Balasan duet</span>
        <span ttm:role=\"x-roman\">Romanized reply</span>
      </p>
    </div>
  </body>
</tt>";

        assert!(looks_like_ttml(xml));
        let lines = parse_ttml(xml);
        assert_eq!(lines.len(), 2);

        let l1 = &lines[0];
        assert_eq!(l1.time_ms, 1_000);
        assert_eq!(l1.end_ms, Some(3_000));
        assert_eq!(l1.text, "Together now!");
        assert_eq!(l1.agent.as_deref(), Some("v1"));
        assert_eq!(l1.translation.as_deref(), Some("Together & forever"));
        assert_eq!(l1.romanization.as_deref(), Some("Issho ni"));
        assert_eq!(l1.spans.len(), 4);
        assert_eq!(l1.spans[0].text, "To");
        assert_eq!(l1.spans[1].text, "ge");
        assert_eq!(l1.spans[2].text, "ther ");
        assert_eq!(l1.spans[3].text, "now!");
        assert_eq!(l1.bg_text.as_deref(), Some("(oh yeah)"));
        assert_eq!(l1.bg_spans.len(), 1);
        assert_eq!(l1.bg_spans[0].begin_ms, 2_500);

        let l2 = &lines[1];
        assert_eq!(l2.time_ms, 4_000);
        assert_eq!(l2.text, "Duet 'reply'");
        assert_eq!(l2.agent.as_deref(), Some("v2"));
        assert_eq!(l2.translation.as_deref(), Some("Balasan duet"));
        assert_eq!(l2.romanization.as_deref(), Some("Romanized reply"));

        // Round-trip serialization with +500ms offset
        let serialized = format_ttml_content(&lines, 500).expect("ttml output");
        assert!(looks_like_ttml(&serialized));
        let reparsed = parse_ttml(&serialized);
        assert_eq!(reparsed.len(), 2);
        assert_eq!(reparsed[0].time_ms, 1_500);
        assert_eq!(reparsed[0].spans[2].text, "ther ");
        assert_eq!(reparsed[0].bg_spans[0].begin_ms, 3_000);
        assert_eq!(
            reparsed[0].translation.as_deref(),
            Some("Together & forever")
        );
        assert_eq!(reparsed[1].time_ms, 4_500);
        assert_eq!(reparsed[1].agent.as_deref(), Some("v2"));
    }

    #[test]
    fn parses_dur_attributes_nested_spans_and_point_span_ends() {
        let xml = r#"<tt xmlns="http://www.w3.org/ns/ttml"><body><div>
          <p begin="1.0s" dur="2.0s">
            <span><span begin="1.0s">One </span><span begin="1.8s" dur="0.7s">Two</span></span>
          </p>
        </div></body></tt>"#;
        let lines = parse_ttml(xml);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].end_ms, Some(3_000));
        assert_eq!(lines[0].spans.len(), 2);
        assert_eq!(lines[0].spans[0].begin_ms, 1_000);
        assert_eq!(lines[0].spans[0].end_ms, 1_800);
        assert_eq!(lines[0].spans[1].begin_ms, 1_800);
        assert_eq!(lines[0].spans[1].end_ms, 2_500);
    }
}
