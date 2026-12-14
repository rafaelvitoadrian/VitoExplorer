use super::Message;
pub struct Preview {
    pub msg: Message,
    pub binary: bool,
    pub editable: bool,
    pub warning: Option<String>,
    pub extension: Vec<(&'static str, String)>,
    pub views: Vec<(&'static str, String)>,
}
fn utf16(bytes: &[u8], be: bool) -> String {
    if !bytes.len().is_multiple_of(2) {
        return "Ukuran UTF-16 ganjil".into();
    }
    let words = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|p| {
            if be {
                u16::from_be_bytes([p[0], p[1]])
            } else {
                u16::from_le_bytes([p[0], p[1]])
            }
        })
        .collect::<Vec<_>>();
    String::from_utf16(&words)
        .map(|s| s.trim_start_matches('\u{feff}').to_owned())
        .unwrap_or_else(|_| "UTF-16 tidak valid".into())
}
fn render_xml(s: &str) -> String {
    use quick_xml::{Reader, Writer, events::Event};
    let mut reader = Reader::from_str(s);
    let mut writer = Writer::new_with_indent(Vec::new(), b' ', 2);
    let mut depth = 0;
    loop {
        let event = match reader.read_event() {
            Ok(Event::Eof) => break,
            Ok(Event::DocType(_)) => return "DTD dinonaktifkan".into(),
            Ok(e) => e,
            Err(e) => return e.to_string(),
        };
        match event {
            Event::Start(_) => depth += 1,
            Event::End(_) => depth -= 1,
            _ => {}
        }
        if depth > 64 || writer.get_ref().len() > 524288 {
            return "Batas pratinjau XML".into();
        }
        if writer.write_event(event).is_err() {
            return "XML tidak valid".into();
        }
    }
    String::from_utf8_lossy(&writer.into_inner()).into()
}
fn formats(body: &[u8], props: String) -> Vec<(&'static str, String)> {
    let text = String::from_utf8_lossy(body).into_owned();
    let le = utf16(body, false);
    let be = utf16(body, true);
    let decoded = match body {
        [0xff, 0xfe, ..] => &le,
        [0xfe, 0xff, ..] => &be,
        _ => &text,
    };
    let json = serde_json::from_str::<serde_json::Value>(decoded.trim_start_matches('\u{feff}'))
        .and_then(|v| serde_json::to_string_pretty(&v))
        .unwrap_or_else(|e| e.to_string());
    let xml = render_xml(decoded);
    let hex = body
        .chunks(16)
        .enumerate()
        .map(|(i, c)| format!("{:08x}  {c:02x?}", i * 16))
        .collect::<Vec<_>>()
        .join("\n");
    let binary = if crate::likely_nrbf(body) {
        let field = |start| i32::from_le_bytes(body[start..start + 4].try_into().unwrap());
        format!(
            "Possible NRBF SerializedStreamHeader\nRoot ID        {}\nHeader ID      {}\nMajor version  {}\nMinor version  {}\n\nOnly the 17-byte header was read. No .NET types were loaded.",
            field(1),
            field(5),
            field(9),
            field(13)
        )
    } else {
        "No NRBF stream header detected.".into()
    };
    let raw = decoded.clone();
    vec![
        ("Properties", props),
        ("UTF-8", text),
        ("UTF-16 LE", le),
        ("UTF-16 BE", be),
        ("XML", xml),
        ("JSON", json),
        ("Hex", hex),
        (".NET Binary", binary),
        ("Original", raw),
    ]
}
impl Preview {
    pub fn new(msg: Message) -> Self {
        Self::decode(msg, crate::compression::Compression::None)
    }
    pub fn decode(msg: Message, mode: crate::compression::Compression) -> Self {
        let result = mode.decode(&msg.body);
        let mut warning = result
            .as_ref()
            .err()
            .map(|e| format!("{e}. Showing original bytes."));
        let decoded = result.as_deref().unwrap_or(&msg.body);
        let binary = crate::likely_nrbf(decoded) || crate::likely_nrbf(&msg.body);
        let editable = warning.is_none()
            && !binary
            && decoded.len() <= 65536
            && std::str::from_utf8(decoded).is_ok();
        if warning.is_none() && decoded.len() > 65536 {
            warning = Some("Body preview limited to 64 KiB.".into())
        }
        let body = &decoded[..decoded.len().min(65536)];
        let h = &msg.header;
        let hex_id = |bytes: &[u8]| {
            bytes
                .iter()
                .map(|byte| format!("{byte:02X}"))
                .collect::<String>()
        };
        let props = format!(
            "Label             {}\nMessage ID        {}\nLookup ID         {}\nCorrelation ID    {}\nTransaction ID    {}\nSource machine    {}\nDestination       {}\nBody              {} B\nExtension         {} B\nBody type         {:#x}\nClass             {:#x}\nPriority          {}\nDelivery          {}\nSent (Unix)       {}\nArrived (Unix)    {}\nAppSpecific       {}\nAcknowledge       {:#x}\nJournal           {:#x}\nTime to reach     {} s\nTime to receive   {} s",
            h.label,
            hex_id(&h.key.id),
            h.key.lookup,
            hex_id(&h.correlation),
            hex_id(&h.transaction_id),
            h.source_machine,
            h.destination,
            msg.body.len(),
            msg.extension.len(),
            h.body_type,
            h.class,
            h.priority,
            h.delivery,
            h.sent,
            h.arrived,
            h.app_specific,
            h.acknowledge,
            h.journal,
            h.time_to_reach_queue,
            h.time_to_be_received
        );
        let ext = &msg.extension[..msg.extension.len().min(16384)];
        let extension = formats(
            ext,
            format!("Extension       {} bytes", msg.extension.len()),
        );
        let mut views = formats(body, props);
        views.push(("Extension", extension[6].1.clone()));
        views.push((
            "WCF",
            crate::nbfx::preview(body).unwrap_or_else(|err| err.into()),
        ));
        Self {
            msg,
            binary,
            editable,
            warning,
            views,
            extension,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn utf16_json_and_hex() {
        for be in [true, false] {
            let body: Vec<_> = "\u{feff}{\"nama\":\"日本\"}"
                .encode_utf16()
                .flat_map(|x| if be { x.to_be_bytes() } else { x.to_le_bytes() })
                .collect();
            let p = Preview::new(Message {
                body: body.clone(),
                ..Default::default()
            });
            assert!(p.views[5].1.contains("日本"));
            assert!(p.views[6].1.contains(if be { "fe, ff" } else { "ff, fe" }));
            assert_eq!(p.msg.body, body);
        }
    }
    #[test]
    fn refuses_dtd_and_excess_depth() {
        assert!(render_xml("<!DOCTYPE x><x/>").contains("DTD"));
        assert!(render_xml(&"<x>".repeat(65)).contains("Batas"));
        assert!(utf16(&[0], false).contains("ganjil"));
    }
}

#[test]
fn extension_formats_and_safe_nrbf_header() {
    let mut m = Message {
        extension: br#"{"id":123}"#.to_vec(),
        ..Default::default()
    };
    m.body
        .extend([0, 3, 0, 0, 0, 255, 255, 255, 255, 1, 0, 0, 0, 0, 0, 0, 0]);
    let p = Preview::new(m);
    assert!(p.views[7].1.contains("Root ID        3"));
    assert!(p.extension[5].1.contains("123"));
    assert!(p.extension[6].1.contains("7b"));
}
