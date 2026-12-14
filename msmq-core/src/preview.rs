use super::Message;
pub struct Preview {
    pub msg: Message,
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
impl Preview {
    pub fn new(msg: Message) -> Self {
        let body = &msg.body[..msg.body.len().min(65536)];
        let text = String::from_utf8_lossy(body).into_owned();
        let le = utf16(body, false);
        let be = utf16(body, true);
        let decoded = match body {
            [0xff, 0xfe, ..] => &le,
            [0xfe, 0xff, ..] => &be,
            _ => &text,
        };
        let json =
            serde_json::from_str::<serde_json::Value>(decoded.trim_start_matches('\u{feff}'))
                .and_then(|v| serde_json::to_string_pretty(&v))
                .unwrap_or_else(|e| e.to_string());
        let xml = render_xml(decoded);
        let hex = body
            .chunks(16)
            .enumerate()
            .map(|(i, c)| format!("{:08x}  {c:02x?}", i * 16))
            .collect::<Vec<_>>()
            .join("\n");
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
        let ext = format!("{:02x?}", &msg.extension[..msg.extension.len().min(16384)]);
        let views = vec![
            ("Properti", props),
            ("UTF-8", text),
            ("UTF-16 LE", le),
            ("UTF-16 BE", be),
            ("XML", xml),
            ("JSON", json),
            ("Hex", hex),
            ("Extension", ext),
        ];
        Self { msg, views }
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
