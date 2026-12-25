use std::collections::BTreeMap;

use crate::models::{payload_types, ClipboardPayload};

/// Converts clipboard payloads into plain text with exact parity to macOS `ClipboardTextDecoder.swift`.
///
/// Rules:
/// 1. Payloads are grouped by `item_index` in ascending order.
/// 2. Every item MUST have a safe plain-text representation (UTF-8, UTF-16, URL, or RTF).
///    If ANY item lacks one (e.g. mixed text + file, image-only, HTML-only without text),
///    returns `None` so mixed copies never silently lose files/images and HTML is never
///    loaded through a browser/WebKit engine.
/// 3. Multiple text items are joined with `"\n"` in ascending `item_index` order.
pub struct PlainTextConverter;

impl PlainTextConverter {
    pub fn plain_text(payloads: &[ClipboardPayload]) -> Option<String> {
        if payloads.is_empty() {
            return None;
        }

        let mut grouped: BTreeMap<i32, Vec<&ClipboardPayload>> = BTreeMap::new();
        for payload in payloads {
            grouped.entry(payload.item_index).or_default().push(payload);
        }

        let mut texts = Vec::with_capacity(grouped.len());
        for (_item_index, item_payloads) in grouped {
            let text = Self::plain_text_from_item(&item_payloads)?;
            texts.push(text);
        }

        Some(texts.join("\n"))
    }

    fn plain_text_from_item(payloads: &[&ClipboardPayload]) -> Option<String> {
        // 1. UTF-8 plain text (canonical macOS UTI + common MIME alias)
        for ty in [payload_types::UTF8_TEXT, "text/plain"] {
            if let Some(payload) = payloads.iter().find(|p| p.payload_type == ty) {
                if let Ok(text) = std::str::from_utf8(&payload.data) {
                    return Some(text.to_string());
                }
            }
        }

        // 2. UTF-16 plain text
        if let Some(payload) = payloads
            .iter()
            .find(|p| p.payload_type == payload_types::UTF16_TEXT)
        {
            if let Some(text) = decode_utf16(&payload.data) {
                return Some(text);
            }
        }

        // 3. URL string
        if let Some(payload) = payloads
            .iter()
            .find(|p| p.payload_type == payload_types::URL)
        {
            if let Ok(text) = std::str::from_utf8(&payload.data) {
                return Some(text.to_string());
            }
        }

        // 4. RTF (canonical macOS UTI + Windows "Rich Text Format" alias)
        for ty in [payload_types::RTF, "Rich Text Format"] {
            if let Some(payload) = payloads.iter().find(|p| p.payload_type == ty) {
                if let Some(text) = decode_rtf_to_plain_text(&payload.data) {
                    return Some(text);
                }
            }
        }

        // HTML-only records intentionally return None (parity with ClipboardTextDecoder.swift).
        None
    }
}

fn decode_utf16(bytes: &[u8]) -> Option<String> {
    if bytes.is_empty() {
        return Some(String::new());
    }
    if !bytes.len().is_multiple_of(2) {
        return None;
    }

    let (big_endian, start) = match bytes {
        [0xFE, 0xFF, ..] => (true, 2),
        [0xFF, 0xFE, ..] => (false, 2),
        _ => (false, 0),
    };

    let units: Vec<u16> = bytes[start..]
        .as_chunks::<2>()
        .0
        .iter()
        .map(|chunk| {
            if big_endian {
                u16::from_be_bytes(*chunk)
            } else {
                u16::from_le_bytes(*chunk)
            }
        })
        .collect();

    String::from_utf16(&units).ok()
}

#[derive(Debug, Clone, Copy)]
struct RtfGroupState {
    uc: usize,
    skip: bool,
}

const SKIP_DESTINATIONS: &[&str] = &[
    "aftncn",
    "aftnsep",
    "aftnsepc",
    "annotation",
    "atnauthor",
    "atndate",
    "atnicn",
    "atnid",
    "atnparent",
    "atnref",
    "atntime",
    "atrfend",
    "atrfstart",
    "author",
    "background",
    "bkmkend",
    "bkmkstart",
    "buptim",
    "category",
    "colorschememapping",
    "colortbl",
    "comment",
    "company",
    "creatim",
    "datafield",
    "datastore",
    "defchp",
    "defpap",
    "do",
    "doccomm",
    "docvar",
    "dptxbxtext",
    "ebcend",
    "ebcstart",
    "factoidname",
    "file",
    "filetbl",
    "fldinst",
    "fldrslt_skip_none",
    "fonttbl",
    "footer",
    "footerf",
    "footerl",
    "footerr",
    "footnote",
    "formfield",
    "ftncn",
    "ftnsep",
    "ftnsepc",
    "g",
    "generator",
    "gridtbl",
    "header",
    "headerf",
    "headerl",
    "headerr",
    "hl",
    "hlfr",
    "hlinkbase",
    "hlloc",
    "hlsrc",
    "hsv",
    "htmltag",
    "info",
    "keycode",
    "keywords",
    "latentstyles",
    "lchars",
    "levelnumbers",
    "leveltext",
    "lfolevel",
    "linkval",
    "list",
    "listlevel",
    "listname",
    "listoverride",
    "listoverridetable",
    "listpicture",
    "liststylename",
    "listtable",
    "listtext",
    "lsdlockedexcept",
    "macc",
    "maccPr",
    "mailmerge",
    "maln",
    "malnScr",
    "manager",
    "margPr",
    "mbar",
    "mbarPr",
    "mbaseJc",
    "mbegChr",
    "mborderBox",
    "mborderBoxPr",
    "mbox",
    "mboxPr",
    "mchr",
    "mcount",
    "mctrlPr",
    "md",
    "mdeg",
    "mdegHide",
    "mden",
    "mdiff",
    "mdPr",
    "me",
    "mendChr",
    "meqArr",
    "meqArrPr",
    "mf",
    "mfName",
    "mfPr",
    "mfunc",
    "mfuncPr",
    "mgroupChr",
    "mgroupChrPr",
    "mgrow",
    "mhideBot",
    "mhideLeft",
    "mhideRight",
    "mhideTop",
    "mhtmltag",
    "mlim",
    "mlimloc",
    "mlimlow",
    "mlimlowPr",
    "mlimupp",
    "mlimuppPr",
    "mm",
    "mmaddfieldname",
    "mmath",
    "mmathPict",
    "mmathPr",
    "mmaxdist",
    "mmc",
    "mmcJc",
    "mmconnectstr",
    "mmconnectstrdata",
    "mmcPr",
    "mmcs",
    "mmdatasource",
    "mmheadersource",
    "mmmailsubject",
    "mmodso",
    "mmodsofilter",
    "mmodsofldmpdata",
    "mmodsomappedname",
    "mmodsoname",
    "mmodsorecipdata",
    "mmodsosort",
    "mmodsosrc",
    "mmodsotable",
    "mmodsoudl",
    "mmodsoudldata",
    "mmodsouniquetag",
    "mmPr",
    "mmquery",
    "mmr",
    "mnary",
    "mnaryPr",
    "mnoBreak",
    "mnum",
    "mobjDist",
    "moMath",
    "moMathPara",
    "moMathParaPr",
    "mopEmu",
    "mphant",
    "mphantPr",
    "mplcHide",
    "mpos",
    "mr",
    "mrad",
    "mradPr",
    "mrPr",
    "msepChr",
    "mshow",
    "mshp",
    "msPre",
    "msPrePr",
    "msSub",
    "msSubPr",
    "msSubSup",
    "msSubSupPr",
    "msSup",
    "msSupPr",
    "mstrikeBLTR",
    "mstrikeH",
    "mstrikeTLBR",
    "mstrikeV",
    "msub",
    "msubHide",
    "msup",
    "msupHide",
    "mtransp",
    "mtype",
    "mvertJc",
    "mvfmf",
    "mvfml",
    "mvtof",
    "mvtol",
    "mzeroAsc",
    "mzeroDesc",
    "mzeroWid",
    "nesttableprops",
    "nextfile",
    "nonesttables",
    "objalias",
    "objclass",
    "objdata",
    "object",
    "objname",
    "objsect",
    "objtime",
    "oldcprops",
    "oldpprops",
    "oldsprops",
    "oldtprops",
    "oleclsid",
    "operator",
    "panose",
    "password",
    "passwordhash",
    "pgp",
    "pgptbl",
    "picprop",
    "pict",
    "pn",
    "pnseclvl",
    "pntext",
    "pntxta",
    "pntxtb",
    "printim",
    "private",
    "propname",
    "protend",
    "protstart",
    "protusertbl",
    "pxe",
    "result",
    "revtbl",
    "revtim",
    "rsidtbl",
    "rxe",
    "shp",
    "shpgrp",
    "shpinst",
    "shppict",
    "shprslt",
    "shptxt",
    "sn",
    "sp",
    "staticval",
    "stylesheet",
    "subject",
    "sv",
    "svb",
    "tc",
    "template",
    "themedata",
    "title",
    "txe",
    "ud",
    "upr",
    "userprops",
    "wgrffmtfilter",
    "windowcaption",
    "writereservation",
    "writereservhash",
    "xe",
    "xform",
    "xmlattrname",
    "xmlattrvalue",
    "xmlclose",
    "xmlname",
    "xmlnstbl",
    "xmlopen",
];

/// Decodes an RTF byte buffer into plain text.
/// Returns `None` if the input does not begin with a valid `{\rtf` header.
pub fn decode_rtf_to_plain_text(data: &[u8]) -> Option<String> {
    let start = data
        .iter()
        .position(|b| !b.is_ascii_whitespace())
        .unwrap_or(data.len());
    let slice = &data[start..];
    if !slice.starts_with(b"{\\rtf") {
        return None;
    }

    let mut stack: Vec<RtfGroupState> = Vec::new();
    let mut current = RtfGroupState { uc: 1, skip: false };
    let mut output = String::new();
    let mut pending_surrogate: Option<u16> = None;
    let mut skip_fallback_chars: usize = 0;

    let mut i = 0usize;
    let len = slice.len();

    while i < len {
        let b = slice[i];
        match b {
            b'{' => {
                stack.push(current);
                i += 1;
            }
            b'}' => {
                if let Some(prev) = stack.pop() {
                    current = prev;
                }
                i += 1;
            }
            b'\r' | b'\n' => {
                i += 1;
            }
            b'\\' => {
                i += 1;
                if i >= len {
                    break;
                }
                let next = slice[i];
                match next {
                    b'\\' | b'{' | b'}' => {
                        i += 1;
                        if skip_fallback_chars > 0 {
                            skip_fallback_chars -= 1;
                        } else if !current.skip {
                            flush_surrogate(&mut pending_surrogate, &mut output);
                            output.push(next as char);
                        }
                    }
                    b'*' => {
                        current.skip = true;
                        i += 1;
                    }
                    b'~' => {
                        i += 1;
                        if skip_fallback_chars > 0 {
                            skip_fallback_chars -= 1;
                        } else if !current.skip {
                            flush_surrogate(&mut pending_surrogate, &mut output);
                            output.push('\u{00A0}');
                        }
                    }
                    b'_' => {
                        i += 1;
                        if skip_fallback_chars > 0 {
                            skip_fallback_chars -= 1;
                        } else if !current.skip {
                            flush_surrogate(&mut pending_surrogate, &mut output);
                            output.push('-');
                        }
                    }
                    b'-' => {
                        i += 1;
                    }
                    b'\r' | b'\n' => {
                        i += 1;
                        if !current.skip {
                            flush_surrogate(&mut pending_surrogate, &mut output);
                            output.push('\n');
                        }
                    }
                    b'\'' => {
                        i += 1;
                        if i + 2 <= len {
                            let hex_byte = hex_val(slice[i])
                                .zip(hex_val(slice[i + 1]))
                                .map(|(hi, lo)| (hi << 4) | lo);
                            i += 2;
                            if skip_fallback_chars > 0 {
                                skip_fallback_chars -= 1;
                            } else if !current.skip {
                                if let Some(byte) = hex_byte {
                                    flush_surrogate(&mut pending_surrogate, &mut output);
                                    output.push(cp1252_to_char(byte));
                                }
                            }
                        }
                    }
                    c if c.is_ascii_alphabetic() => {
                        let word_start = i;
                        while i < len && slice[i].is_ascii_alphabetic() {
                            i += 1;
                        }
                        let word = std::str::from_utf8(&slice[word_start..i]).unwrap_or("");

                        // Optional signed numeric parameter
                        let param_start = i;
                        if i < len && slice[i] == b'-' {
                            i += 1;
                        }
                        while i < len && slice[i].is_ascii_digit() {
                            i += 1;
                        }
                        let param: Option<i32> = if i > param_start {
                            std::str::from_utf8(&slice[param_start..i])
                                .ok()
                                .and_then(|s| s.parse::<i32>().ok())
                        } else {
                            None
                        };

                        // Consume a single space delimiter after a control word
                        if i < len && slice[i] == b' ' {
                            i += 1;
                        }

                        if word == "uc" {
                            if let Some(n) = param {
                                current.uc = n.max(0) as usize;
                            }
                            continue;
                        }

                        if word == "bin" {
                            if let Some(n) = param {
                                i = i.saturating_add(n.max(0) as usize).min(len);
                            }
                            continue;
                        }

                        if SKIP_DESTINATIONS.contains(&word) {
                            current.skip = true;
                            continue;
                        }

                        if current.skip {
                            continue;
                        }

                        match word {
                            "u" => {
                                if let Some(raw_n) = param {
                                    let code_unit = if raw_n < 0 {
                                        (raw_n + 65536) as u16
                                    } else {
                                        raw_n as u16
                                    };
                                    if (0xD800..=0xDBFF).contains(&code_unit) {
                                        flush_surrogate(&mut pending_surrogate, &mut output);
                                        pending_surrogate = Some(code_unit);
                                    } else if (0xDC00..=0xDFFF).contains(&code_unit) {
                                        if let Some(high) = pending_surrogate.take() {
                                            let cp = 0x10000
                                                + (((high as u32 - 0xD800) << 10)
                                                    | (code_unit as u32 - 0xDC00));
                                            if let Some(ch) = char::from_u32(cp) {
                                                output.push(ch);
                                            }
                                        }
                                    } else {
                                        flush_surrogate(&mut pending_surrogate, &mut output);
                                        if let Some(ch) = char::from_u32(code_unit as u32) {
                                            output.push(ch);
                                        }
                                    }
                                    skip_fallback_chars = current.uc;
                                }
                            }
                            "par" | "line" => {
                                flush_surrogate(&mut pending_surrogate, &mut output);
                                output.push('\n');
                            }
                            "tab" => {
                                flush_surrogate(&mut pending_surrogate, &mut output);
                                output.push('\t');
                            }
                            "emdash" => output.push('—'),
                            "endash" => output.push('–'),
                            "lquote" => output.push('‘'),
                            "rquote" => output.push('’'),
                            "ldblquote" => output.push('“'),
                            "rdblquote" => output.push('”'),
                            "bullet" => output.push('•'),
                            _ => {}
                        }
                    }
                    _ => {
                        i += 1;
                    }
                }
            }
            other => {
                i += 1;
                if skip_fallback_chars > 0 {
                    skip_fallback_chars -= 1;
                } else if !current.skip {
                    flush_surrogate(&mut pending_surrogate, &mut output);
                    output.push(cp1252_to_char(other));
                }
            }
        }
    }

    flush_surrogate(&mut pending_surrogate, &mut output);
    Some(output)
}

fn flush_surrogate(pending: &mut Option<u16>, output: &mut String) {
    if pending.take().is_some() {
        output.push('\u{FFFD}');
    }
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn cp1252_to_char(byte: u8) -> char {
    match byte {
        0x80 => '€',
        0x82 => '‚',
        0x83 => 'ƒ',
        0x84 => '„',
        0x85 => '…',
        0x86 => '†',
        0x87 => '‡',
        0x88 => 'ˆ',
        0x89 => '‰',
        0x8A => 'Š',
        0x8B => '‹',
        0x8C => 'Œ',
        0x8E => 'Ž',
        0x91 => '‘',
        0x92 => '’',
        0x93 => '“',
        0x94 => '”',
        0x95 => '•',
        0x96 => '–',
        0x97 => '—',
        0x98 => '˜',
        0x99 => '™',
        0x9A => 'š',
        0x9B => '›',
        0x9C => 'œ',
        0x9E => 'ž',
        0x9F => 'Ÿ',
        _ => byte as char,
    }
}
